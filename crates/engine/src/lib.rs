//! The game library. A game declares its types, a setup and tick functions;
//! `Game::run` opens a window, or answers the `cle` tool over stdin with one JSON
//! object per line when `AGENT` is set.

// With a part left out, what only it used stays unused.
#![cfg_attr(
    not(all(
        feature = "ui",
        feature = "models",
        feature = "paths",
        feature = "physics",
        feature = "attach",
        feature = "animation",
        feature = "sound",
        feature = "drawing"
    )),
    allow(dead_code, unused_imports, unused_variables)
)]

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::any::TypeId;
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

#[cfg(feature = "attach")]
mod attach;
#[cfg(feature = "sound")]
mod audio;
mod beam;
mod between;
mod changes;
#[cfg(feature = "models")]
mod cooked;
mod crash;
mod describe;
mod effect;
pub use effect::ScreenPass;
mod events;
mod files;
#[cfg(feature = "gamepad")]
mod gamepad;
mod input;
mod light;
mod lines;
mod live;
mod lod;
mod model;
pub mod modules;
#[cfg(feature = "paths")]
mod navigation;
mod pause;
#[cfg(feature = "physics")]
mod physics;
mod ragdoll;
mod random;
mod region;
mod render;
mod save;
mod surface;
mod task;
mod terrain;
mod testing;
#[cfg(feature = "ui")]
mod text;
mod textures;
mod threads;
mod time;
#[cfg(feature = "ui")]
mod ui;
mod watch;
mod window;

#[cfg(feature = "attach")]
pub use attach::Attach;
#[cfg(feature = "sound")]
pub use audio::{Bus, Sound, Voice};
pub use beam::Beam;
#[cfg(feature = "ui")]
pub use egui;
pub use events::Level;
pub use hecs::Component;
pub use input::Cursor;
pub use light::{Decal, Fog, Light, Material, Pattern, Picture, Probes, Sky, Spot};
#[cfg(feature = "models")]
pub use model::Mesh;
pub use model::{Bend, Fade, Layer, Model, Playback};
pub use modules::Stage;
#[cfg(feature = "paths")]
pub use navigation::Follow;
#[cfg(feature = "physics")]
pub use physics::{
    Body, Carry, Collider, Contact, Fall, Groups, Hit, Hold, Joint, MeshOf, Sensor, Solid, Walker,
};
pub use ragdoll::Limb;
pub use region::Region;
pub use surface::{Surface, Surfaced};
pub use task::{Task, Uses};
pub use terrain::{Map, Terrain};
pub use testing::{Play, play};
#[cfg(feature = "ui")]
pub use text::Text;
pub use time::{Ease, FrameStats, State, Timer, curve};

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
/// a sphere, or an upright capsule or cylinder with its full height. A low
/// cylinder is a disc.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
pub enum Shape {
    Box([f32; 3]),
    Sphere(f32),
    Capsule { radius: f32, height: f32 },
    Cylinder { radius: f32, height: f32 },
}

/// Red, green and blue from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize, Default)]
pub struct Color(pub [f32; 3]);

/// How much a `Shape` or `Model` hides what is behind it, from 0 to 1. Below 1 it
/// is drawn after everything else and casts no shadow. Without one it is solid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct Opacity(pub f32);

/// Small glowing cubes that leave the object's `Pos` without stopping: sparks and
/// dust. With an `image`, flat pictures that face the camera: fire, smoke, snow,
/// leaves. They are only drawn: nothing collides with them or is saved of each.
///
/// With a `Surfaced` whose code defines `fn particle(p: Speck) -> Speck`, the game
/// decides where each one is, how large and of what color.
#[derive(Clone, Copy, Debug, Default, Serialize, serde::Deserialize)]
pub struct Particles {
    /// How many leave each second.
    pub rate: f32,
    /// Seconds that each one lasts.
    pub life: f32,
    /// Metres per second.
    pub velocity: [f32; 3],
    /// How much each one differs from `velocity`, along every axis.
    pub spread: f32,
    /// Metres that each one is pulled down, per second, every second. Below 0 it rises.
    pub fall: f32,
    pub size: f32,
    /// How large each one ends, times `size`: 0 shrinks to nothing, 3 is smoke that
    /// opens up.
    #[serde(default)]
    pub end: f32,
    /// Times that of the `image`. No lamp or sun lights it.
    pub color: [f32; 3],
    /// From `World::load_image`, as see-through as its alpha, or `load_sheet`, which
    /// each one begins when it leaves. Each one comes in and goes out gradually. The
    /// fields below need it.
    #[serde(default)]
    pub image: Option<Picture>,
    /// Degrees per second, to one side or the other, each from an angle of its own.
    #[serde(default)]
    pub spin: f32,
    /// Adds its light to what is behind, as fire and magic do, in place of covering
    /// it, as smoke does.
    #[serde(default)]
    pub add: bool,
    /// So many leave at once, at `start`, and no stream follows: `rate` is not read.
    #[serde(default)]
    pub burst: u32,
    /// The step it began on, `World::tick`. A stream begins empty there; with 0 it
    /// is already whole.
    #[serde(default)]
    pub start: u64,
    /// From this step on no more leave a stream, and those out live their `life`;
    /// 0 never stops.
    #[serde(default)]
    pub stop: u64,
}

/// What the `Particles` of the same object are made of. Without it they shine by
/// themselves and go through everything.
#[derive(Clone, Copy, Debug, Default, Serialize, serde::Deserialize)]
pub struct ParticleBody {
    /// The sun, the sky and the lamps light them, in place of their own glow.
    #[serde(default)]
    pub lit: bool,
    /// They land on the tops of the `Solid` boxes and on the terrain under the
    /// emitter, and bounce once with this share of their speed, from 0 to 1.
    #[serde(default)]
    pub bounce: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize, Default)]
pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub fov_degrees: f32,
    /// Meters from the bottom to the top of a straight view, without
    /// perspective: far things keep their size. Zero uses `fov_degrees`.
    pub span: f32,
    /// How far the camera leans to its right around where it looks, in degrees:
    /// the picture turns the other way. 0 keeps the horizon level.
    pub roll: f32,
    /// What is closer to the eye than this, in meters, is not drawn. 0 is 0.1.
    /// Lower it for what is held before the eye; far surfaces that almost touch
    /// flicker sooner the lower it is.
    pub near: f32,
}

impl Camera {
    /// From above and behind, looking at the origin, with this vertical field of
    /// view in degrees. A new world has no camera and draws nothing but the sky.
    pub fn perspective(fov_degrees: f32) -> Self {
        Self {
            eye: [0.0, 6.0, -8.0],
            target: [0.0; 3],
            fov_degrees,
            span: 0.0,
            roll: 0.0,
            near: 0.0,
        }
    }

    pub(crate) fn near_plane(&self) -> f32 {
        if self.near > 0.0 {
            self.near.min(crate::describe::FAR * 0.5)
        } else {
            crate::describe::NEAR
        }
    }

    /// Like `perspective`, from the same place, but straight: `span` meters fit
    /// from the bottom to the top of the frame.
    pub fn orthographic(span: f32) -> Self {
        Self {
            span,
            ..Self::perspective(0.0)
        }
    }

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
        let up = right.cross(forward);
        let (sin, cos) = self.roll.to_radians().sin_cos();
        [right * cos - up * sin, up * cos + right * sin, forward]
    }
}

/// Everything the game knows. Logic reads time and input only from here.
#[derive(Default)]
pub struct World {
    ecs: hecs::World,
    ids: BTreeMap<Id, hecs::Entity>,
    /// The other way of `ids`, by the place of each entity: what reads whole blocks
    /// of components finds in it whose they are. The global entity has none.
    names: Vec<Option<Id>>,
    next: u64,
    tick: u64,
    input: input::Input,
    parts: modules::State,
    random: random::Random,
    requests: Vec<save::Request>,
    /// The names that have a save.
    saves: std::collections::BTreeSet<String>,
    changes: changes::Changes,
    /// What the systems did, for `profile`: counts, not times. Not for the game.
    work: BTreeMap<&'static str, u64>,
    /// Of the last frame the window drew.
    stats: FrameStats,
    /// Holds the global data; it is not an object.
    global: Option<hecs::Entity>,
    /// For errors that must say which global.
    global_names: BTreeMap<TypeId, &'static str>,
    save_error: Option<String>,
    events: events::Events,
    paused: bool,
    quit: bool,
    /// Time scale below 1.
    slow: Option<f32>,
    /// Changes of state asked for in this step.
    going: Vec<Change>,
    /// Help lines of this step.
    lines: Vec<lines::Line>,
    /// The only object drawn, while `shot` shows one.
    only: Option<Id>,
    pub camera: Camera,
    /// The camera before the last step, for `Sky::motion_blur`.
    before: Option<Camera>,
    pub sky: Sky,
    /// How far from the eye the sun casts shadows, in metres. None at zero.
    pub shadows: f32,
    /// Below this many pixels on screen a model loses triangles, and again at 0.4
    /// and 0.15 of it. Terrain loses them with distance. All are kept at zero.
    pub detail: f32,
    /// Direction and strength, such as `[0.0, -9.8, 0.0]`. Nothing falls at zero.
    pub gravity: [f32; 3],
    /// What is drawn, poses of models, floors for paths, the paths of `Follow` and each
    /// `Game::task` that meets no other are made on every core, and a window
    /// shows one frame while the game takes its next step. The game plays the same.
    /// Off by default and not part of a save.
    pub multithread: bool,
    /// Walkers push each other apart as upright circles instead of sweeping against one
    /// another: a crowd costs far less, and uses every core with `multithread`. None
    /// stands on another, and they may overlap a little when pressed. Off by default and
    /// not part of a save.
    pub light_crowd: bool,
    /// The side of the scene as a part of that of the window, from 0.25 to 1: at
    /// 0.5 a quarter of the pixels are shaded, and text and menus stay sharp. Zero
    /// is the whole window. Needs the `effects` feature, and is not part of a save.
    pub render_scale: f32,
    /// Poses per second of an animated model. Models in the same pose share one
    /// mesh, so a crowd costs far less. Zero poses every time apart. Off by
    /// default and not part of a save.
    pub pose_rate: f32,
    /// Screen passes of the game's own, run in this order over the image and under
    /// text and menus: those `before_tone`, then the others. Need the `effects`
    /// feature. Not part of a save.
    pub passes: Vec<ScreenPass>,
    /// See `add_font`.
    #[cfg(feature = "ui")]
    fonts: Vec<&'static [u8]>,
    /// See `load_surface`.
    surfaces: Vec<std::sync::Arc<surface::Loaded>>,
    /// See `set_panorama`.
    panorama: Option<std::sync::Arc<model::Image>>,
    /// See `load_image`.
    pictures: Vec<std::sync::Arc<model::Image>>,
    /// Of the first picture of each `load_sheet`, how many there are and how many
    /// show per second.
    sheets: std::collections::BTreeMap<usize, (usize, f32)>,
    /// The pictures of `pixelated`.
    pixelated: std::collections::BTreeSet<usize>,
}

impl World {
    /// What the loaded files take in memory, by kind.
    fn bytes(&self) -> BTreeMap<&'static str, usize> {
        let mut bytes = BTreeMap::new();
        let models = self.parts.models.iter().flatten().map(|a| a.bytes()).sum();
        bytes.insert("models", models);
        let pictures = self.pictures.iter().map(|p| p.rgba.len()).sum();
        bytes.insert("pictures", pictures);
        #[cfg(feature = "sound")]
        bytes.insert("sounds", self.parts.audio.bytes());
        bytes
    }

    fn count(&mut self, what: &'static str, n: usize) {
        *self.work.entry(what).or_default() += n as u64;
    }

    pub(crate) fn hides(&self, id: Id) -> bool {
        self.only.is_some_and(|only| only != id)
    }

    pub fn spawn(&mut self, components: impl hecs::DynamicBundle) -> Id {
        self.next += 1;
        let id = Id(self.next);
        let entity = self.ecs.spawn(components);
        self.name(id, entity);
        if let Ok(object) = self.ecs.entity(entity) {
            for kind in object.component_types() {
                self.changes.wrote(kind, id, true);
            }
        }
        id
    }

    /// Makes an entity the object of an id.
    fn name(&mut self, id: Id, entity: hecs::Entity) {
        self.ids.insert(id, entity);
        let place = entity.id() as usize;
        if self.names.len() <= place {
            self.names.resize(place + 1, None);
        }
        self.names[place] = Some(id);
    }

    /// The object that an entity is.
    fn named(&self, entity: hecs::Entity) -> Option<Id> {
        self.names.get(entity.id() as usize).copied().flatten()
    }

    pub fn despawn(&mut self, id: Id) -> bool {
        let Some(entity) = self.ids.remove(&id) else {
            return false;
        };
        self.names[entity.id() as usize] = None;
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
        self.global_names
            .insert(TypeId::of::<T>(), std::any::type_name::<T>());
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
        P::holders(self)
            .into_iter()
            .filter_map(|id| Some((id, P::of(self, id)?)))
            .collect()
    }

    /// The objects with a `T`, in creation order, without copying it.
    fn with<T: Component>(&self) -> Vec<Id> {
        let mut every = self.ecs.query::<hecs::With<hecs::Entity, &T>>();
        let mut found: Vec<Id> = every.iter().filter_map(|e| self.named(e)).collect();
        found.sort_unstable();
        found
    }

    /// Every object with a `T`, in creation order.
    pub fn each<T: Component + Clone>(&self) -> Vec<(Id, T)> {
        every(&self.ecs, &self.names)
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }
}

/// Every object with a `T`, in creation order; `names` is that of the world.
fn every<T: Component + Clone>(ecs: &hecs::World, names: &[Option<Id>]) -> Vec<(Id, T)> {
    let mut every = ecs.query::<(hecs::Entity, &T)>();
    let named = |entity: hecs::Entity| names.get(entity.id() as usize).copied().flatten();
    let one = |(entity, found): (_, &T)| Some((named(entity)?, found.clone()));
    let mut found: Vec<(Id, T)> = every.iter().filter_map(one).collect();
    found.sort_unstable_by_key(|(id, _)| *id);
    found
}

/// A group of components for `World::find`: a tuple of up to four.
pub trait Parts: Sized {
    fn of(world: &World, id: Id) -> Option<Self>;
    /// The objects worth asking: those with the first of the parts.
    #[doc(hidden)]
    fn holders(world: &World) -> Vec<Id>;
}

macro_rules! parts {
    ($first:ident, $($part:ident),+) => {
        impl<$first: Component + Clone, $($part: Component + Clone),+> Parts for ($first, $($part,)+) {
            fn of(world: &World, id: Id) -> Option<Self> {
                Some((world.get::<$first>(id)?, $(world.get::<$part>(id)?,)+))
            }

            fn holders(world: &World) -> Vec<Id> {
                world.with::<$first>()
            }
        }
    };
}
parts!(A, B);
parts!(A, B, C);
parts!(A, B, C, D);

type Reader = Box<dyn Fn(&hecs::World, hecs::Entity) -> Option<Value>>;
type System = Box<dyn FnMut(&mut World)>;

/// What runs at one turn of a step.
enum Turn {
    System(Option<Condition>, System),
    /// Not while paused. Those next to each other may run together.
    Task(task::Work),
}

type Change = Box<dyn FnOnce(&mut World)>;
type Condition = Box<dyn Fn(&World) -> bool>;
type Op = Box<dyn FnMut(&mut World, &Value) -> Value>;

type Late = Box<dyn FnOnce(&mut World)>;

#[derive(Default)]
pub struct Game {
    world: World,
    types: Vec<(String, Reader, save::Codec)>,
    store: save::Store,
    /// Of `save_version`.
    upgrade: Option<(u32, save::Upgrade)>,
    /// Sorted by stage.
    systems: Vec<(Stage, Turn)>,
    ops: Vec<(&'static str, Op)>,
    queries: Vec<fn(&World, &mut Value)>,
    loaded: Vec<fn(&mut World)>,
    /// The names of the regions.
    regions: Vec<&'static str>,
    /// What `late_setup` asked for and has not run yet.
    late: Vec<Late>,
    title: Option<String>,
    size: Option<(u32, u32)>,
    /// What the tool set in the world and the game has not written over, by field.
    live: BTreeMap<String, Value>,
    /// What the game wrote over since the last answer.
    overwritten: Vec<Value>,
}

impl Game {
    /// Only the world: nothing moves, falls, sounds or draws. See `modules`.
    pub fn empty() -> Self {
        crash::watch();
        Self::default()
    }

    /// Adds a part: a function that registers components, systems and requests.
    pub fn with(self, module: impl FnOnce(Self) -> Self) -> Self {
        module(self)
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
        self.world.parts.known.push(codec.id);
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

    /// Like `setup`, for what takes long to load: it runs before the first step,
    /// and in a window only once the window is on screen.
    pub fn late_setup(mut self, f: impl FnOnce(&mut World) + 'static) -> Self {
        self.late.push(Box::new(f));
        self
    }

    pub fn setup(mut self, f: impl FnOnce(&mut World)) -> Self {
        f(&mut self.world);
        self
    }

    /// Runs once per fixed step, in the order added.
    pub fn tick(self, f: impl FnMut(&mut World) + 'static) -> Self {
        self.system(Stage::Game, f)
    }

    /// Runs once per fixed step, in its stage.
    pub fn system(self, stage: Stage, f: impl FnMut(&mut World) + 'static) -> Self {
        self.add(stage, None, Box::new(f))
    }

    /// A `system` that runs only when `when` says so, asked at its turn.
    pub fn system_if(
        self,
        stage: Stage,
        when: impl Fn(&World) -> bool + 'static,
        f: impl FnMut(&mut World) + 'static,
    ) -> Self {
        self.add(stage, Some(Box::new(when)), Box::new(f))
    }

    fn add(self, stage: Stage, when: Option<Condition>, f: System) -> Self {
        self.turn(stage, Turn::System(when, f))
    }

    fn turn(mut self, stage: Stage, turn: Turn) -> Self {
        let at = self.systems.partition_point(|s| s.0 <= stage);
        self.systems.insert(at, (stage, turn));
        self
    }

    /// A new request of the tool.
    pub fn op(
        mut self,
        name: &'static str,
        f: impl FnMut(&mut World, &Value) -> Value + 'static,
    ) -> Self {
        self.ops.push((name, Box::new(f)));
        self
    }

    /// Adds to the reply of `query`.
    pub fn on_query(mut self, f: fn(&World, &mut Value)) -> Self {
        self.queries.push(f);
        self
    }

    /// What a part finds wrong, for the `warnings` of `describe`. Each is an
    /// object with a `code`.
    pub fn on_warn(mut self, f: fn(&World, &mut Vec<Value>)) -> Self {
        self.world.parts.checks.push(f);
        self
    }

    /// Runs after a saved game was loaded.
    pub fn on_load(mut self, f: fn(&mut World)) -> Self {
        self.loaded.push(f);
        self
    }

    pub fn handle(&mut self, request: &Value) -> Value {
        match request["op"].as_str() {
            Some("step") => match request["n"].as_u64() {
                Some(n) if (1..=MAX_STEPS).contains(&n) => self
                    .step_watching(n, request)
                    .unwrap_or_else(|error| json!({"error": error})),
                _ => json!({"error": format!("`n` must be 1..={MAX_STEPS}")}),
            },
            Some("profile") => match request["n"].as_u64() {
                Some(n) if (1..=MAX_STEPS).contains(&n) => self.profile(n, request),
                _ => json!({"error": format!("`n` must be 1..={MAX_STEPS}")}),
            },
            #[cfg(feature = "models")]
            Some("cook") => match (request["from"].as_str(), request["to"].as_str()) {
                (Some(from), Some(to)) => model::cook_file(from.as_ref(), to.as_ref())
                    .unwrap_or_else(|error| json!({"error": error})),
                _ => json!({"error": "`from` and `to` are required"}),
            },
            Some("click") => match request["label"].as_str() {
                Some(label) => match testing::click(self, |g| g, Game::step, label) {
                    Ok(()) => self.stepped(),
                    Err(error) => json!({"error": error}),
                },
                None => json!({"error": "`label` is required"}),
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
                        Some(object)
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
                    "cursor_shape": self.world.input.shape,
                    "frame_limit": self.world.frame_limit(),
                    "rumble": self.world.input.rumble(),
                });
                let mut reply = json!({
                    "tick": self.world.tick,
                    "objects": objects,
                    "globals": globals,
                    "window": window,
                    "paused": self.world.paused,
                    "quit": self.world.quit,
                });
                if let Some(scale) = self.world.slow {
                    reply["time_scale"] = json!(scale);
                }
                for add in &self.queries {
                    add(&self.world, &mut reply);
                }
                reply
            }
            Some("files") => {
                #[allow(unused_mut)]
                let (mut reloaded, mut failed) = self.world.reload_files();
                // The engine's own, for who works on it. Not in a release build,
                // which would keep the path of this computer.
                #[cfg(all(feature = "drawing", debug_assertions))]
                render::shaders::reload(
                    concat!(env!("CARGO_MANIFEST_DIR"), "/src").as_ref(),
                    &mut reloaded,
                    &mut failed,
                );
                json!({"tick": self.world.tick, "reloaded": reloaded, "failed": failed})
            }
            Some("set") => self
                .change(request)
                .unwrap_or_else(|error| json!({"error": error})),
            Some("shot") if request["set"].is_array() => self
                .shot_with(request)
                .unwrap_or_else(|error| json!({"error": error})),
            Some("spawn") => self
                .spawn_live(request)
                .unwrap_or_else(|error| json!({"error": error})),
            Some("despawn") => self
                .despawn_live(request)
                .unwrap_or_else(|error| json!({"error": error})),
            op => match self.ops.iter_mut().find(|(name, _)| Some(*name) == op) {
                Some((_, run)) => run(&mut self.world, request),
                None => {
                    let mut names = vec![
                        "step", "profile", "click", "input", "query", "set", "spawn", "despawn",
                        "files",
                    ];
                    names.extend(self.ops.iter().map(|o| o.0));
                    let last = names.pop().unwrap_or_default();
                    let names = names.join(", ");
                    json!({"error": format!("`op` must be {names} or {last}")})
                }
            },
        }
    }

    /// Steps like `step` and tells where the time went, in milliseconds: the
    /// mean and worst step, the mean of each stage and, where the game draws,
    /// one frame. The times are of this computer; `work` and `draw.work` count what
    /// the steps and the frame did, which are not. Nothing in the game sees either.
    fn profile(&mut self, n: u64, request: &Value) -> Value {
        let mut stages: BTreeMap<Stage, Duration> = BTreeMap::new();
        let mut times = Vec::with_capacity(n as usize);
        self.world.work.clear();
        for _ in 0..n {
            let start = Instant::now();
            self.step_timed(|stage, time| *stages.entry(stage).or_default() += time);
            times.push(start.elapsed());
        }
        let total: Duration = times.iter().sum();
        times.sort_unstable();
        let (median, worst) = (times[times.len() / 2], times[times.len() - 1]);
        // Steps that cost over twice the usual one: what a player feels as a hitch.
        let spikes = times.iter().filter(|&&time| time > median * 2).count();
        let ms = |time: Duration| (time.as_secs_f64() * 1e6).round() / 1e3;
        let per_step = |time: Duration| ms(time.div_f64(n as f64));
        let stages: serde_json::Map<String, Value> = stages
            .into_iter()
            .map(|(stage, time)| (format!("{stage:?}"), json!(per_step(time))))
            .collect();
        let mut reply = self.stepped();
        if let Some(reply) = reply.as_object_mut() {
            reply.retain(|key, _| key != "events" && key != "events_dropped");
        }
        reply["step_ms"] = json!({"mean": per_step(total), "median": ms(median), "max": ms(worst)});
        reply["spikes"] = json!(spikes);
        reply["stages_ms"] = Value::Object(stages);
        // Over all the steps, but for the objects there are at the end.
        let objects = self.world.ids.len();
        self.world.count("objects", objects);
        reply["work"] = json!(self.world.work);
        reply["bytes"] = json!(self.world.bytes());
        reply["build"] = json!(if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        });
        if let Some((_, run)) = self.ops.iter_mut().find(|(name, _)| *name == "draw_time") {
            reply["draw"] = run(&mut self.world, request);
        }
        reply
    }

    /// What `step` and `click` answer.
    fn stepped(&mut self) -> Value {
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
        if !self.overwritten.is_empty() {
            reply["overwritten"] = json!(std::mem::take(&mut self.overwritten));
        }
        reply
    }

    /// The `set` of the tool: one field of one component, in every object asked for,
    /// or of the world when none is.
    fn change(&mut self, request: &Value) -> Result<Value, String> {
        let field = request["field"].as_str().ok_or("`field` is required")?;
        let (wanted, id) = (request["name"].as_str(), request["id"].as_u64());
        if wanted.is_none() && id.is_none() {
            return self.change_world(field, &request["value"]);
        }
        let mut path = field.split('.');
        let kind = path.next().unwrap_or_default();
        let inside: String = path.map(|part| format!("/{part}")).collect();
        let found = self.types.iter().find(|(name, ..)| name == kind);
        let (_, read, codec) = found.ok_or_else(|| format!("no registered component `{kind}`"))?;
        let w = &mut self.world;
        let mut changes = vec![];
        for (&object, &entity) in &w.ids {
            let name = w.ecs.get::<&Name>(entity).ok();
            if id.is_some_and(|id| id != object.0)
                || wanted.is_some_and(|n| name.is_none_or(|name| name.0 != n))
            {
                continue;
            }
            let old = read(&w.ecs, entity);
            let new = old.is_none();
            let value = if inside.is_empty() {
                request["value"].clone()
            } else {
                let mut value =
                    old.ok_or_else(|| format!("object {} has no `{kind}`", object.0))?;
                let slot = value.pointer_mut(&inside);
                *slot.ok_or_else(|| format!("`{field}` does not exist"))? =
                    request["value"].clone();
                value
            };
            changes.push((object, entity, new, value));
        }
        if changes.is_empty() {
            return Err("no such object".into());
        }
        let mut objects = vec![];
        for (object, entity, new, value) in changes {
            (codec.set)(&mut w.ecs, entity, value).map_err(|e| format!("`{field}`: {e}"))?;
            w.changes.wrote(codec.id, object, new);
            let mut now = json!({"id": object});
            now[kind] = read(&w.ecs, entity).unwrap_or_default();
            objects.push(now);
        }
        let mut reply = json!({"tick": w.tick, "objects": objects});
        let idle = describe::idle(w);
        if !idle.is_empty() {
            reply["warnings"] = json!(idle);
        }
        Ok(reply)
    }

    fn step(&mut self) {
        self.step_timed(|_, _| {});
    }

    /// `timed` receives how long each system, or group of tasks, took, with its stage.
    fn step_timed(&mut self, mut timed: impl FnMut(Stage, Duration)) {
        for late in std::mem::take(&mut self.late) {
            late(&mut self.world);
        }
        self.world.tick += 1;
        self.world.before = Some(self.world.camera);
        self.world.lines.clear();
        self.world.changes.turn();
        let mut at = 0;
        while let Some((stage, turn)) = self.systems.get_mut(at) {
            let stage = *stage;
            if let Turn::System(when, run) = turn {
                at += 1;
                if when.as_ref().is_none_or(|when| when(&self.world)) {
                    let start = Instant::now();
                    run(&mut self.world);
                    timed(stage, start.elapsed());
                }
                continue;
            }
            let tasks = self.systems[at..]
                .iter()
                .map_while(|(of, turn)| match turn {
                    Turn::Task(work) if *of == stage => Some(work),
                    _ => None,
                });
            let count = task::together(tasks.clone());
            at += count;
            if !self.world.paused {
                let start = Instant::now();
                task::run(&mut self.world, &tasks.take(count).collect::<Vec<_>>());
                timed(stage, start.elapsed());
            }
        }
        self.world.input.end_step();
        for go in std::mem::take(&mut self.world.going) {
            go(&mut self.world);
        }
        save::serve(self);
        self.notice_overwritten();
    }

    /// Plays in a window, or serves the tool until stdin closes.
    pub fn run(mut self) {
        if std::env::var_os(AGENT).is_some() {
            return self.serve();
        }
        self.store.use_data_folder();
        self.world.saves = self.store.names();
        save::load_options(&mut self);
        if let Err(error) = window::play(self) {
            eprintln!("{error}");
            // A panic already told why; this keeps the errors that are returned.
            if !cfg!(debug_assertions) {
                crash::report(&error);
            }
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

/// What a test needs to see a world: a new one draws nothing.
#[cfg(test)]
pub(crate) fn lit(w: &mut World) {
    w.camera = Camera::perspective(50.0);
    w.sky = Sky::day();
    (w.shadows, w.detail) = (160.0, 200.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_without_near_keeps_the_usual_one() {
        let mut camera = Camera::perspective(60.0);
        assert_eq!(camera.near_plane(), describe::NEAR);
        camera.near = 0.01;
        assert_eq!(camera.near_plane(), 0.01);
    }

    #[test]
    fn profile_steps_the_game_and_times_each_stage() {
        let mut g = Game::empty().tick(|_| {});
        let reply = g.handle(&json!({"op": "profile", "n": 3}));
        assert_eq!(reply["work"], json!({"objects": 0}), "{reply}");
        assert_eq!(reply["tick"], 3);
        assert!(reply["stages_ms"]["Game"].is_number(), "{reply}");
        assert!(reply["step_ms"]["median"].is_number(), "{reply}");
        assert!(reply["spikes"].as_u64().is_some_and(|n| n <= 3), "{reply}");
        assert!(g.handle(&json!({"op": "profile"}))["error"].is_string());
    }

    /// The proof scene of the counters: much that stands still, some that walks,
    /// uneven ground and lamps. What stands still must cost the steps nothing.
    #[cfg(feature = "paths")]
    #[test]
    fn the_proof_scene_reads_only_what_moves() {
        let mut g = Game::new().setup(|w| {
            let ground = Terrain {
                size: 60.0,
                cells: 60,
                height: 1.0,
                ..Terrain::default()
            };
            w.spawn((Pos::default(), ground));
            let block = Shape::Box([0.5; 3]);
            for i in 0..300 {
                let at = [(i % 20) as f32 - 10.0, 3.0, (i / 20) as f32 - 7.0];
                w.spawn((Pos(at), block, Collider::from(block), Solid));
            }
            for i in 0..8 {
                let lamp = Light {
                    color: [1.0; 3],
                    range: 6.0,
                    shadow: true,
                };
                w.spawn((Pos([i as f32 * 4.0 - 14.0, 5.0, 0.0]), lamp));
            }
            let body = Shape::Box([0.6, 1.8, 0.6]);
            for i in 0..20 {
                let at = Pos([i as f32 - 10.0, 2.0, 12.0]);
                let follow = Follow::new([10.0 - i as f32, 0.0, 20.0], 3.0);
                w.spawn((at, body, Collider::from(body), Walker::new(70.0), follow));
            }
        });
        g.handle(&json!({"op": "profile", "n": 5}));
        let reply = g.handle(&json!({"op": "profile", "n": 30}));
        println!("{} {}", reply["work"], reply["bytes"]);
        // 20 walkers over 30 steps, not the 300 that stand.
        let read = reply["work"]["physics_read"].as_u64().unwrap();
        assert!(read <= 20 * 30, "{reply}");
        assert_eq!(reply["bytes"]["models"], 0, "{reply}");
    }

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
    fn late_setup_runs_once_before_the_first_step() {
        let mut g = Game::new().late_setup(|w| {
            w.spawn((Name("late".into()), Pos::default()));
        });
        let count = |g: &mut Game| {
            g.handle(&json!({"op":"query"}))["objects"]
                .as_array()
                .map(Vec::len)
        };
        assert_eq!(count(&mut g), Some(0));
        g.handle(&json!({"op":"step","n":2}));
        assert_eq!(count(&mut g), Some(1));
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
