//! The game library. A game declares its types, a setup and tick functions;
//! `Game::run` opens a window, or answers the `cle` tool over stdin with one JSON
//! object per line when `AGENT` is set.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::any::TypeId;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};

mod audio;
mod changes;
mod describe;
mod events;
mod input;
mod light;
mod lod;
mod model;
mod navigation;
mod overlay;
mod pause;
mod physics;
mod random;
mod render;
mod save;
mod terrain;
mod text;
mod textures;
mod ui;
mod window;

pub use audio::{Sound, Voice};
pub use egui;
pub use hecs::Component;
pub use light::{Light, Material, Pattern, Sky};
pub use model::{Fade, Model, Playback};
pub use navigation::Follow;
pub use physics::{Body, Contact, Groups, Hit, Sensor, Solid, Walker};
pub use terrain::Terrain;
pub use text::Text;

/// Prefix of a reply line, so that a game's own `println!` cannot break the protocol.
pub const REPLY: &str = "@cle ";
const MAX_STEPS: u64 = 36_000;
/// Set by the tool: serve requests instead of opening a window.
pub const AGENT: &str = "CLE_AGENT";
const MAX_EDGE: u64 = 2048;
/// Size in pixels of the frame that `describe` and `shot` use.
const FRAME: (u32, u32) = (960, 540);

/// Stable identity: numbered in creation order, so a replay gets the same ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
pub struct Id(pub u64);

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Name(pub String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct Pos(pub [f32; 3]);

/// Degrees around X, then Y, then Z. `Rotation([0.0, 90.0, 0.0])` turns +Z to +X.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct Rotation(pub [f32; 3]);

impl Rotation {
    pub(crate) fn quat(self) -> glam::Quat {
        let [x, y, z] = self.0.map(f32::to_radians);
        glam::Quat::from_rotation_z(z)
            * glam::Quat::from_rotation_y(y)
            * glam::Quat::from_rotation_x(x)
    }

    pub(crate) fn from_quat(q: glam::Quat) -> Self {
        let (z, y, x) = q.to_euler(glam::EulerRot::ZYX);
        Self([x, y, z].map(f32::to_degrees))
    }
}

/// What an object looks like and collides as: full sizes of a box, the radius of
/// a sphere, or an upright capsule with its full height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
pub enum Shape {
    Box([f32; 3]),
    Sphere(f32),
    Capsule { radius: f32, height: f32 },
}

/// Red, green and blue from 0 to 1.
#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize)]
pub struct Color(pub [f32; 3]);

#[derive(Clone, Copy, Debug, Serialize, serde::Deserialize)]
pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub fov_degrees: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            eye: [0.0, 6.0, -8.0],
            target: [0.0, 0.0, 0.0],
            fov_degrees: 50.0,
        }
    }
}

impl Camera {
    /// Right, up and forward on screen. Straight down or up there is no level
    /// direction, so +Z is at the top; with nowhere to look, it looks along -Z.
    pub(crate) fn basis(&self) -> [glam::Vec3; 3] {
        use glam::Vec3;
        let toward = Vec3::from(self.target) - Vec3::from(self.eye);
        let forward = toward.normalize_or(Vec3::NEG_Z);
        let mut right = forward.cross(Vec3::Y);
        if right.length_squared() < 1e-8 {
            right = forward.cross(Vec3::Z);
        }
        let right = right.normalize();
        [right, right.cross(forward), forward]
    }
}

/// Everything the game knows. Logic reads time and input only from here.
#[derive(Default)]
pub struct World {
    ecs: hecs::World,
    ids: BTreeMap<Id, hecs::Entity>,
    next: u64,
    tick: u64,
    input: input::Input,
    physics: physics::Physics,
    navigation: navigation::Navigation,
    models: Vec<std::sync::Arc<model::Asset>>,
    random: random::Random,
    requests: Vec<save::Request>,
    changes: changes::Changes,
    /// Holds the global data; it is not an object.
    global: Option<hecs::Entity>,
    save_error: Option<String>,
    audio: audio::Audio,
    events: events::Events,
    ui: ui::Ui,
    paused: bool,
    quit: bool,
    pub camera: Camera,
    pub sky: Sky,
}

impl World {
    pub fn spawn(&mut self, components: impl hecs::DynamicBundle) -> Id {
        self.next += 1;
        let id = Id(self.next);
        let entity = self.ecs.spawn(components);
        self.ids.insert(id, entity);
        if !self.changes.watched.is_empty()
            && let Ok(object) = self.ecs.entity(entity)
        {
            for kind in object.component_types() {
                self.changes.wrote(kind, id, true);
            }
        }
        id
    }

    pub fn despawn(&mut self, id: Id) -> bool {
        let Some(entity) = self.ids.remove(&id) else {
            return false;
        };
        if let Ok(object) = self.ecs.entity(entity) {
            for kind in object.component_types() {
                self.changes.removed(kind, id);
            }
        }
        self.changes.now.despawned.insert(id);
        self.ecs.despawn(entity).is_ok()
    }

    pub fn has<T: Component>(&self, id: Id) -> bool {
        let entity = self.ids.get(&id);
        entity.is_some_and(|e| self.ecs.satisfies::<&T>(*e))
    }

    /// Takes a component off an object. False when it had none.
    pub fn remove<T: Component>(&mut self, id: Id) -> bool {
        let entity = self.ids.get(&id);
        let removed = entity.is_some_and(|e| self.ecs.remove_one::<T>(*e).is_ok());
        if removed {
            self.changes.removed(TypeId::of::<T>(), id);
        }
        removed
    }

    pub fn get<T: Component + Clone>(&self, id: Id) -> Option<T> {
        let entity = *self.ids.get(&id)?;
        self.ecs.get::<&T>(entity).ok().map(|c| (*c).clone())
    }

    /// Replaces or adds a component. False when the object no longer exists.
    pub fn set<T: Component>(&mut self, id: Id, value: T) -> bool {
        let Some(&entity) = self.ids.get(&id) else {
            return false;
        };
        let new = !self.ecs.satisfies::<&T>(entity);
        let done = self.ecs.insert_one(entity, value).is_ok();
        if done {
            self.changes.wrote(TypeId::of::<T>(), id, new);
        }
        done
    }

    /// `set` for the engine: an equal value is not a change.
    pub(crate) fn update<T: Component + Clone + PartialEq>(&mut self, id: Id, value: T) {
        if self.get::<T>(id).as_ref() != Some(&value) {
            self.set(id, value);
        }
    }

    /// Data of the whole game, one value of each type, such as a score. A
    /// registered type shows in `query` and is saved.
    pub fn set_global<T: Component>(&mut self, value: T) {
        let ecs = &mut self.ecs;
        let entity = *self.global.get_or_insert_with(|| ecs.spawn(()));
        let _ = ecs.insert_one(entity, value);
    }

    pub fn global<T: Component + Clone>(&self) -> Option<T> {
        self.ecs.get::<&T>(self.global?).ok().map(|c| (*c).clone())
    }

    pub fn remove_global<T: Component>(&mut self) -> bool {
        let entity = self.global;
        entity.is_some_and(|e| self.ecs.remove_one::<T>(e).is_ok())
    }

    /// Every object that has all the components, in creation order:
    /// `for (id, (pos, walker)) in w.find::<(Pos, Walker)>()`.
    pub fn find<P: Parts>(&self) -> Vec<(Id, P)> {
        self.ids
            .keys()
            .filter_map(|id| Some((*id, P::of(self, *id)?)))
            .collect()
    }

    /// Every object with a `T`, in creation order.
    pub fn each<T: Component + Clone>(&self) -> Vec<(Id, T)> {
        self.ids
            .keys()
            .filter_map(|id| Some((*id, self.get::<T>(*id)?)))
            .collect()
    }

    /// Loads a binary glTF, normally `include_bytes!("../assets/hero.glb")`.
    #[track_caller]
    pub fn load_model(&mut self, glb: &[u8]) -> Model {
        match model::load(glb) {
            Ok(asset) => self.models.push(asset),
            Err(error) => panic!("cannot load the model: {error}"),
        }
        Model::new(self.models.len() - 1)
    }

    /// Advances clips by one step.
    fn animate(&mut self) {
        for (id, mut model) in self.each::<Model>() {
            let elapsed = |m: &Model| (m.time, m.fade.as_ref().map(|f| f.elapsed));
            let was = elapsed(&model);
            let Some(name) = &model.clip else { continue };
            let asset = &self.models[model.asset];
            if asset.clip(name).is_none() {
                let has: Vec<_> = asset.clips.iter().map(|c| c.name.as_str()).collect();
                panic!("the model has no clip `{name}`; it has: {}", has.join(", "));
            }
            model.advance();
            if was != elapsed(&model) {
                self.set(id, model);
            }
        }
    }

    /// Where an object's model is drawn.
    fn place(&self, id: Id, model: &Model) -> glam::Mat4 {
        let Pos(at) = self.get(id).unwrap_or_default();
        let turn = self.get::<Rotation>(id).unwrap_or_default().quat();
        glam::Mat4::from_scale_rotation_translation(
            glam::Vec3::splat(model.scale),
            turn,
            glam::Vec3::from(at) + turn * glam::Vec3::from(model.offset),
        )
    }

    /// The box around an object's model as it is posed now.
    fn bounds(&self, id: Id) -> Option<[[f32; 3]; 2]> {
        let model = self.get::<Model>(id)?;
        let place = self.place(id, &model);
        let mut min = glam::Vec3::MAX;
        let mut max = glam::Vec3::MIN;
        let posed = self.models[model.asset].pose(&model);
        for v in posed.iter().flatten() {
            let p = place.transform_point3(v.position);
            (min, max) = (min.min(p), max.max(p));
        }
        Some([min.to_array(), max.to_array()])
    }

    /// Who is inside a `Sensor` after the last step, in creation order.
    pub fn touching(&self, sensor: Id) -> Vec<Id> {
        let mut inside = self
            .physics
            .touching
            .get(&sensor)
            .cloned()
            .unwrap_or_default();
        inside.retain(|id| self.ids.contains_key(id));
        inside
    }

    /// What started to touch this object in the last step, in creation order: for
    /// damage and hit sounds. A `Walker` touches what is up to 5 cm away. Sensors have
    /// `touching` instead. After a load, what was already touching starts again.
    pub fn contacts(&self, id: Id) -> Vec<Contact> {
        let mut contacts = self.physics.contacts(id);
        contacts.retain(|c| self.ids.contains_key(&id) && self.ids.contains_key(&c.id));
        contacts
    }

    /// Pushes a `Body` through its center, in kilogram metres per second. False
    /// for anything else, and before the body's first step.
    pub fn impulse(&mut self, id: Id, push: [f32; 3]) -> bool {
        self.physics.impulse(id, push)
    }

    /// The first object on the way, as of the last step. Sensors do not block. The
    /// ray also passes what the `Groups` of `ignore` do not collide with; an object
    /// with only `Groups` serves, for a shot with groups of its own. With `None` it
    /// sees every group.
    pub fn ray(&self, from: [f32; 3], to: [f32; 3], ignore: Option<Id>) -> Option<Hit> {
        self.physics.ray(self, from, to, 0.0, ignore)
    }

    /// Like `ray` with a ball; the hit is where its center stops.
    pub fn sweep(
        &self,
        from: [f32; 3],
        to: [f32; 3],
        radius: f32,
        ignore: Option<Id>,
    ) -> Option<Hit> {
        self.physics.ray(self, from, to, radius, ignore)
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }
}

/// A group of components for `World::find`: a tuple of up to four.
pub trait Parts: Sized {
    fn of(world: &World, id: Id) -> Option<Self>;
}

macro_rules! parts {
    ($($part:ident),+) => {
        impl<$($part: Component + Clone),+> Parts for ($($part,)+) {
            fn of(world: &World, id: Id) -> Option<Self> {
                Some(($(world.get::<$part>(id)?,)+))
            }
        }
    };
}
parts!(A, B);
parts!(A, B, C);
parts!(A, B, C, D);

type Reader = Box<dyn Fn(&hecs::World, hecs::Entity) -> Option<Value>>;
type System = Box<dyn FnMut(&mut World)>;

#[derive(Default)]
pub struct Game {
    world: World,
    types: Vec<(String, Reader, save::Codec)>,
    store: save::Store,
    ticks: Vec<System>,
    image: Option<render::Camera2Image>,
    seen: Option<describe::Seen>,
    title: Option<String>,
    size: Option<(u32, u32)>,
}

impl Game {
    pub fn new() -> Self {
        Self::default()
            .register::<Name>()
            .register::<Pos>()
            .register::<Shape>()
            .register::<Color>()
            .register::<Solid>()
            .register::<Body>()
            .register::<Walker>()
            .register::<Follow>()
            .register::<Sensor>()
            .register::<Groups>()
            .register::<Model>()
            .register::<Rotation>()
            .register::<Text>()
            .register::<Light>()
            .register::<Material>()
            .register::<Terrain>()
    }

    /// Makes a component visible to `query` and part of a save, under its type name.
    #[track_caller]
    pub fn register<T: Component + Clone + Serialize + DeserializeOwned>(mut self) -> Self {
        let full = std::any::type_name::<T>();
        let name = full.rsplit("::").next().unwrap_or(full).to_owned();
        let read = |ecs: &hecs::World, entity| {
            let value = ecs.get::<&T>(entity).ok()?;
            serde_json::to_value(&*value).ok()
        };
        let codec = save::Codec::of::<T>();
        if self.types.iter().any(|t| t.2.id == codec.id) {
            return self;
        }
        let taken = |t: &(String, Reader, save::Codec)| t.0 == name;
        assert!(
            !self.types.iter().any(taken),
            "two components are called `{name}`; rename one"
        );
        self.types.push((name, Box::new(read), codec));
        self
    }

    /// The name on the window.
    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_owned());
        self
    }

    /// How large the window opens; the player may resize it.
    pub fn window_size(mut self, width: u32, height: u32) -> Self {
        self.size = Some((width, height));
        self
    }

    pub fn setup(mut self, f: impl FnOnce(&mut World)) -> Self {
        f(&mut self.world);
        self
    }

    /// Runs once per fixed step, in the order added.
    pub fn tick(mut self, f: impl FnMut(&mut World) + 'static) -> Self {
        self.ticks.push(Box::new(f));
        self
    }

    pub fn handle(&mut self, request: &Value) -> Value {
        match request["op"].as_str() {
            Some("step") => match request["n"].as_u64() {
                Some(n) if (1..=MAX_STEPS).contains(&n) => {
                    for _ in 0..n {
                        self.step();
                    }
                    let mut reply = json!({"tick": self.world.tick});
                    if let Some(error) = self.world.save_error() {
                        reply["save_error"] = json!(error);
                    }
                    let (events, dropped) = self.world.events.take();
                    if !events.is_empty() {
                        reply["events"] = json!(events);
                    }
                    if dropped > 0 {
                        reply["events_dropped"] = json!(dropped);
                    }
                    reply
                }
                _ => json!({"error": format!("`n` must be 1..={MAX_STEPS}")}),
            },
            Some("input") => match self.world.input.request(request) {
                Ok(()) => json!({"tick": self.world.tick}),
                Err(error) => json!({"error": error}),
            },
            Some("query") => {
                let wanted = request["name"].as_str();
                let objects: Vec<Value> = self
                    .world
                    .ids
                    .keys()
                    .filter_map(|&id| {
                        let name = self.world.get::<Name>(id);
                        if wanted.is_some() && name.as_ref().map(|n| n.0.as_str()) != wanted {
                            return None;
                        }
                        let mut object = json!({"id": id});
                        let entity = self.world.ids[&id];
                        for (key, read, _) in &self.types {
                            if let Some(value) = read(&self.world.ecs, entity) {
                                object[key] = value;
                            }
                        }
                        let bounds = self.world.bounds(id);
                        if let Some(bounds) = bounds.or_else(|| self.world.terrain_bounds(id)) {
                            object["bounds"] = json!(bounds);
                        }
                        Some(object)
                    })
                    .collect();
                let models: Vec<Value> = self
                    .world
                    .models
                    .iter()
                    .map(|m| {
                        let clips: Vec<Value> = m
                            .clips
                            .iter()
                            .map(|c| json!({"name": c.name, "seconds": c.duration}))
                            .collect();
                        json!({"clips": clips})
                    })
                    .collect();
                let mut globals = json!({});
                if let Some(entity) = self.world.global {
                    for (key, read, _) in &self.types {
                        if let Some(value) = read(&self.world.ecs, entity) {
                            globals[key] = value;
                        }
                    }
                }
                let window = json!({
                    "captured": self.world.cursor_captured(),
                    "fullscreen": self.world.fullscreen(),
                });
                json!({
                    "tick": self.world.tick,
                    "objects": objects,
                    "globals": globals,
                    "models": models,
                    "window": window,
                    "paused": self.world.paused,
                    "quit": self.world.quit,
                    "volume": self.world.master_volume(),
                })
            }
            Some("describe") => describe::describe(&self.world, request, FRAME, &mut self.seen)
                .unwrap_or_else(|error| json!({"error": error})),
            Some("shot") => match self.shot(request) {
                Ok(()) => json!({"tick": self.world.tick}),
                Err(error) => json!({"error": error}),
            },
            _ => json!({"error": "`op` must be step, input, query, describe or shot"}),
        }
    }

    fn step(&mut self) {
        self.world.tick += 1;
        self.world.changes.turn();
        let world = &mut self.world;
        world.ui.begin(world.input.frame(), world.input.ui.take());
        for system in &mut self.ticks {
            system(&mut self.world);
        }
        self.world.ui.end();
        if self.world.paused {
            self.world.audio.wait();
            self.world.physics.wait();
        } else {
            navigation::step(&mut self.world);
            physics::step(&mut self.world);
            self.world.animate();
            self.world.audio.step(self.world.tick);
        }
        self.world.input.end_step();
        save::serve(self);
    }

    /// Writes the current frame as a PNG file at `path`.
    fn shot(&mut self, request: &Value) -> Result<(), String> {
        let edge = |key: &str, default| match request[key].as_u64() {
            None => Ok(default),
            Some(v) if (1..=MAX_EDGE).contains(&v) => Ok(v as u32),
            Some(_) => Err(format!("`{key}` must be 1..={MAX_EDGE}")),
        };
        let (width, height) = (edge("width", FRAME.0)?, edge("height", FRAME.1)?);
        let path = request["path"].as_str().ok_or("`path` is required")?;
        let image = match &mut self.image {
            Some(image) => image,
            empty => empty.insert(render::Camera2Image::new()?),
        };
        let png = image.png(&self.world, width, height)?;
        std::fs::write(path, png).map_err(|e| format!("cannot write {path}: {e}"))
    }

    /// Plays in a window, or serves the tool until stdin closes.
    pub fn run(mut self) {
        if std::env::var_os(AGENT).is_some() {
            return self.serve();
        }
        self.store.use_data_folder();
        if let Err(error) = window::play(self) {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }

    /// For `examples/window.rs`: plays in a window and counts the frames shown.
    #[doc(hidden)]
    pub fn play_in_window(self) -> Result<u64, String> {
        window::play(self)
    }

    fn serve(mut self) {
        let mut out = std::io::stdout();
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let reply = match serde_json::from_str(&line) {
                Ok(request) => self.handle(&request),
                Err(e) => json!({"error": format!("not JSON: {e}")}),
            };
            if writeln!(out, "{REPLY}{reply}")
                .and_then(|()| out.flush())
                .is_err()
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::new()
            .setup(|w| {
                w.spawn((Name("a".into()), Pos::default()));
            })
            .tick(|w| {
                for (id, p) in w.each::<Pos>() {
                    if w.pressed("d") {
                        w.set(id, Pos([p.0[0] + 1.0, 0.0, 0.0]));
                    }
                }
            })
    }

    #[test]
    fn input_and_steps_repeat_exactly() {
        let script = [
            json!({"op":"input","held":["d"]}),
            json!({"op":"step","n":3}),
            json!({"op":"query"}),
        ];
        let play = |mut g: Game| script.iter().map(|r| g.handle(r)).collect::<Vec<_>>();
        let first = play(game());
        assert_eq!(first, play(game()));
        assert_eq!(first[2]["objects"][0]["Pos"], json!([3.0, 0.0, 0.0]));
    }

    /// A walker on a floor, going toward a wall; a box dropped into a sensor.
    fn yard(wall: bool) -> Game {
        Game::new().setup(move |w| {
            let still = |at, size| (Pos(at), Shape::Box(size), Solid);
            w.spawn(still([0.0, -0.5, 0.0], [20.0, 1.0, 20.0]));
            if wall {
                w.spawn(still([0.0, 1.0, 3.0], [4.0, 2.0, 0.2]));
            }
            let walker = Walker {
                velocity: [0.0, 0.0, 3.0],
                ..Walker::default()
            };
            w.spawn((
                Name("walker".into()),
                Pos([0.0, 0.4, 0.0]),
                Shape::Sphere(0.4),
                walker,
            ));
            let size = Shape::Box([1.0; 3]);
            w.spawn((
                Name("crate".into()),
                Pos([5.0, 3.0, 0.0]),
                size,
                Body::default(),
            ));
            w.spawn((Pos([5.0, 0.5, 0.0]), Shape::Box([1.0; 3]), Sensor));
        })
    }

    fn at(g: &mut Game, name: &str) -> Vec<f64> {
        let reply = g.handle(&json!({"op":"query","name":name}));
        let pos = reply["objects"][0]["Pos"].as_array().unwrap();
        pos.iter().map(|v| v.as_f64().unwrap()).collect()
    }

    #[test]
    fn walls_stop_bodies_fall_and_sensors_notice() {
        let mut g = yard(true);
        g.handle(&json!({"op":"step","n":120}));
        let walker = at(&mut g, "walker");
        assert!((2.3..2.55).contains(&walker[2]), "{walker:?}");
        assert!((0.39..0.45).contains(&walker[1]), "{walker:?}");
        let fallen = at(&mut g, "crate");
        assert!((0.45..0.55).contains(&fallen[1]), "{fallen:?}");
        let sensor = Id(5);
        assert_eq!(g.world.touching(sensor), [Id(4)]);

        let mut open = yard(false);
        open.handle(&json!({"op":"step","n":120}));
        assert!(at(&mut open, "walker")[2] > 5.0);
    }

    #[test]
    fn physics_replays_exactly() {
        let play = || {
            let mut g = yard(true);
            g.handle(&json!({"op":"step","n":90}));
            g.handle(&json!({"op":"query"}))
        };
        assert_eq!(play(), play());
    }

    #[test]
    fn a_skinned_model_moves_with_its_clip() {
        let mut g = Game::new().setup(|w| {
            let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
            w.spawn((Name("m".into()), Pos([2.0, 0.0, 0.0]), model.play("reach")));
        });
        let start = g.handle(&json!({"op":"query"}));
        assert_eq!(start["models"][0]["clips"][1]["name"], "reach");
        g.handle(&json!({"op":"step","n":20}));
        let later = g.handle(&json!({"op":"query"}));
        assert!(later["objects"][0]["Model"]["time"].as_f64().unwrap() > 0.3);
        assert_ne!(start["objects"][0]["bounds"], later["objects"][0]["bounds"]);
    }

    #[test]
    fn bad_requests_change_nothing() {
        let mut g = game();
        for bad in [
            json!({"op":"step","n":0}),
            json!({"op":"step","n":MAX_STEPS + 1}),
            json!({"op":"input","held":"d"}),
            json!({"op":"fly"}),
        ] {
            assert!(g.handle(&bad)["error"].is_string(), "{bad}");
        }
        assert_eq!(g.handle(&json!({"op":"query"}))["tick"], 0);
    }
}
