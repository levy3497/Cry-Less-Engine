//! The parts of the engine. Each one enters a `Game` through the same public
//! door that a game's own module uses: `Game::with`.

use crate::*;
use serde_json::{Value, json};

/// The state that the parts keep in the world.
#[derive(Default)]
pub(crate) struct State {
    #[cfg(feature = "physics")]
    pub(crate) physics: physics::Physics,
    #[cfg(feature = "paths")]
    pub(crate) navigation: navigation::Navigation,
    /// None while its file is loading, or after it was unloaded.
    pub(crate) models: Vec<Option<std::sync::Arc<model::Asset>>>,
    pub(crate) files: files::Files,
    /// The models that only regions asked for.
    pub(crate) regional: std::collections::BTreeSet<usize>,
    #[cfg(feature = "sound")]
    pub(crate) audio: audio::Audio,
    #[cfg(feature = "ui")]
    pub(crate) ui: ui::Ui,
    /// What each part says is wrong, asked by `describe`.
    pub(crate) checks: Vec<fn(&World, &mut Vec<Value>)>,
    /// The registered components.
    pub(crate) known: Vec<std::any::TypeId>,
}

/// When a system runs within a step. Inside a stage, in the order added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Input,
    /// Where `Game::tick` runs.
    Game,
    Paths,
    Physics,
    After,
    Animation,
    Sound,
}

impl Game {
    /// A game with every part of the engine that the Cargo features keep.
    pub fn new() -> Self {
        let game = Self::empty()
            .register::<Name>()
            .register::<Pos>()
            .register::<Shape>()
            .register::<Color>()
            .register::<Rotation>()
            .register::<crate::Surfaced>()
            .register::<crate::ParticleBody>();
        #[cfg(feature = "ui")]
        let game = game.with(ui);
        #[cfg(feature = "paths")]
        let game = game.with(paths);
        #[cfg(feature = "physics")]
        let game = game.with(physics);
        #[cfg(feature = "attach")]
        let game = game.with(attach);
        #[cfg(feature = "animation")]
        let game = game.with(animation);
        #[cfg(feature = "sound")]
        let game = game.with(sound);
        #[cfg(feature = "drawing")]
        let game = game.with(drawing);
        game
    }
}

/// The frame of the menus: open while the `Game` stage runs.
#[cfg(feature = "ui")]
pub fn ui(game: Game) -> Game {
    game.register::<Text>()
        .system(Stage::Input, |w| {
            let frame = w.input.frame();
            w.parts.ui.begin(frame, w.input.ui.take());
        })
        .system(Stage::Paths, |w| w.parts.ui.end())
}

/// `Follow`: walkers find their way.
#[cfg(feature = "paths")]
pub fn paths(game: Game) -> Game {
    game.register::<Follow>()
        .system_if(Stage::Paths, running, navigation::step)
        .on_warn(navigation::check)
}

/// Collisions, gravity and sensors.
#[cfg(feature = "physics")]
pub fn physics(game: Game) -> Game {
    game.register::<Solid>()
        .register::<Body>()
        .register::<Walker>()
        .register::<Sensor>()
        .register::<Groups>()
        .register::<Collider>()
        .register::<Carry>()
        .register::<Fall>()
        .register::<Joint>()
        .register::<Limb>()
        .system_if(Stage::Physics, running, ragdoll::step)
        .system_if(Stage::Physics, running, physics::step)
        .system_if(Stage::Physics, World::paused, |w| w.parts.physics.wait())
        .on_warn(physics::check)
}

/// `Attach`: objects that follow another, after physics.
#[cfg(feature = "attach")]
pub fn attach(game: Game) -> Game {
    game.register::<Attach>()
        .system_if(Stage::After, running, attach::step)
        .on_warn(attach::check)
}

/// Advances the clips of the models.
#[cfg(feature = "animation")]
pub fn animation(game: Game) -> Game {
    game.system_if(Stage::Animation, running, World::animate)
        .on_warn(animation_check)
}

#[cfg(feature = "sound")]
pub fn sound(game: Game) -> Game {
    game.system_if(Stage::Sound, running, |w| w.parts.audio.step(w.tick))
        .system_if(Stage::Sound, World::paused, |w| w.parts.audio.wait(w.tick))
        .on_query(|w, reply| reply["volume"] = json!(w.master_volume()))
}

/// Models, lights and text: what `describe` and `shot` see.
#[cfg(feature = "drawing")]
pub fn drawing(game: Game) -> Game {
    let mut seen = None;
    // One renderer for both: egui sends each texture once, to whoever draws first.
    let image = std::rc::Rc::new(std::cell::RefCell::new(None));
    let timed = image.clone();
    game.register::<Model>()
        .register::<Light>()
        .register::<crate::Spot>()
        .register::<Material>()
        .register::<Decal>()
        .register::<Probes>()
        .register::<crate::Beam>()
        .register::<Opacity>()
        .register::<Particles>()
        .register::<Terrain>()
        .on_query(model_query)
        .on_warn(drawing_check)
        .op("describe", move |w, request| {
            describe::describe(w, request, FRAME, &mut seen)
                .unwrap_or_else(|error| json!({"error": error}))
        })
        .op("draw_time", move |w, request| {
            draw_time(w, request, &mut timed.borrow_mut())
                .unwrap_or_else(|error| json!({"error": error}))
        })
        .op("shot", move |w, request| {
            match shot(w, request, &mut image.borrow_mut()) {
                Ok(()) => json!({"tick": w.tick}),
                Err(error) => json!({"error": error}),
            }
        })
}

/// The time of one frame, drawn and waited for, after one that loads what it needs:
/// that first one, its parts on the GPU and the video memory in use.
#[cfg(feature = "drawing")]
fn draw_time(
    w: &World,
    request: &Value,
    image: &mut Option<render::Camera2Image>,
) -> Result<Value, String> {
    let (width, height) = frame_size(request)?;
    let image = render::Camera2Image::of(image)?;
    let ms = |time: std::time::Duration| (time.as_secs_f64() * 1e6).round() / 1e3;
    let first = image.time(w, width, height)?;
    let before = image.draws();
    let time = image.time(w, width, height)?;
    let mut reply = json!({"frame_ms": ms(time), "first_frame_ms": ms(first)});
    reply["size"] = json!([width, height]);
    reply["work"] = image.work(w, (width, height), before);
    let parts = image.parts(w, width, height)?;
    if !parts.is_empty() {
        let parts = parts.into_iter();
        reply["gpu_ms"] = parts
            .map(|(name, time)| (name.to_string(), json!((time * 1e3).round() / 1e3)))
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    if let Some(bytes) = image.memory() {
        reply["gpu_mb"] = json!(bytes >> 20);
    }
    Ok(reply)
}

/// The `width` and `height` asked of an image or a measure.
#[cfg(feature = "drawing")]
fn frame_size(request: &Value) -> Result<(u32, u32), String> {
    let edge = |key: &str, default| match request[key].as_u64() {
        None if request[key].is_null() => Ok(default),
        Some(v) if (1..=MAX_EDGE).contains(&v) => Ok(v as u32),
        _ => Err(format!("`{key}` must be 1..={MAX_EDGE}")),
    };
    Ok((edge("width", FRAME.0)?, edge("height", FRAME.1)?))
}

/// The object that `shot` is asked to show alone, by `id` or `name`.
fn subject(w: &World, request: &Value) -> Result<Option<Id>, String> {
    let found = match (request["id"].as_u64(), request["name"].as_str()) {
        (Some(id), _) => Some(Id(id)).filter(|id| w.ids.contains_key(id)),
        (None, Some(name)) => w
            .each::<Name>()
            .into_iter()
            .find(|(_, n)| n.0 == name)
            .map(|(id, _)| id),
        (None, None) => return Ok(None),
    };
    found.map(Some).ok_or_else(|| "no such object".into())
}

/// Turns the camera to one object, from the side it looks at the scene now.
fn frame_one(w: &mut World, id: Id) -> Result<(), String> {
    let triangles = describe::triangles(w, id).ok_or("that object draws nothing")?;
    let points = triangles.iter().flatten();
    let (low, high) = points.fold(
        (glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY),
        |(low, high), &p| (low.min(p), high.max(p)),
    );
    let center = (low + high) * 0.5;
    let radius = ((high - low).length() * 0.5).max(0.05);
    let fov = w.camera.fov_degrees;
    let mut camera = Camera::perspective(if fov > 0.0 { fov } else { 50.0 });
    let from = glam::Vec3::from(w.camera.eye) - glam::Vec3::from(w.camera.target);
    let from = from
        .try_normalize()
        .unwrap_or(glam::Vec3::new(0.0, 0.6, -0.8));
    let distance = radius / (camera.fov_degrees.to_radians() * 0.5).sin();
    camera.eye = (center + from * distance * 1.1).to_array();
    camera.target = center.to_array();
    if w.camera.span != 0.0 {
        camera.span = radius * 2.2;
        // Any distance serves a straight view, as long as nothing is cut.
        camera.eye = (center + from * radius * 3.0).to_array();
    }
    (w.camera, w.only) = (camera, Some(id));
    Ok(())
}

fn running(w: &World) -> bool {
    !w.paused()
}

fn animation_check(w: &World, out: &mut Vec<Value>) {
    for (id, model) in w.each::<Model>() {
        let Some(asset) = w.asset(&model) else {
            continue;
        };
        for name in model
            .clip
            .iter()
            .chain(model.layers.iter().map(|l| &l.clip))
        {
            if asset.clip(name).is_none() {
                let has: Vec<_> = asset.clips.iter().map(|c| c.name.as_str()).collect();
                out.push(json!({"code": "no_clip", "id": id, "clip": name, "has": has}));
            }
        }
        let layered = model.layers.iter().map(|l| &l.bone);
        for bone in layered.chain(model.bends.iter().map(|b| &b.bone)) {
            if !asset.names.contains(bone) {
                let has = &asset.names[..asset.names.len().min(64)];
                out.push(json!({"code": "no_bone", "id": id, "bone": bone, "has": has}));
            }
        }
    }
}

/// Lights, texts, the camera, and components that no part knows.
fn drawing_check(w: &World, out: &mut Vec<Value>) {
    let (fov, span) = (w.camera.fov_degrees, w.camera.span);
    let good = if span == 0.0 {
        fov > 0.0 && fov < 180.0
    } else {
        span > 0.0 && span.is_finite()
    };
    if !good {
        out.push(json!({"code": "bad_camera", "fov_degrees": fov, "span": span}));
    }
    let mut seen = false;
    for (&id, &entity) in &w.ids {
        let Ok(object) = w.ecs.entity(entity) else {
            continue;
        };
        if object
            .component_types()
            .any(|t| !w.parts.known.contains(&t))
        {
            out.push(json!({"code": "not_registered", "id": id}));
        }
        let model = w.get::<Model>(id);
        let shown = model.is_some() || w.has::<Shape>(id) || w.has::<Terrain>(id);
        seen |= shown;
        // Physics tells it for its own objects.
        if (shown || w.has::<Light>(id)) && !w.has::<Pos>(id) && !solid(w, id) {
            out.push(json!({"code": "no_position", "id": id}));
        }
        if let Some(model) = model
            && w.asset(&model).is_none()
        {
            let known = model.asset < w.parts.models.len();
            let code = if known {
                "model_not_loaded"
            } else {
                "no_model"
            };
            out.push(json!({"code": code, "id": id}));
        }
        if w.get::<Light>(id)
            .is_some_and(|l| l.range <= 0.0 || l.range.is_nan())
        {
            out.push(json!({"code": "light_off", "id": id}));
        }
    }
    let black = |c: [f32; 3]| c.iter().all(|v| *v <= 0.0);
    if seen && black(w.sky.sun_color) && black(w.sky.ambient) && describe::lamps(w).is_empty() {
        out.push(json!({"code": "no_light"}));
    }
    #[cfg(feature = "ui")]
    for (id, text) in w.each::<Text>() {
        if !text.position.iter().all(|v| (0.0..=1.0).contains(v)) {
            out.push(json!({"code": "text_off_screen", "id": id}));
        }
    }
}

/// Whether physics looks after this object.
fn solid(_w: &World, _id: Id) -> bool {
    #[cfg(feature = "physics")]
    return physics::kind(_w, _id).is_some();
    #[cfg(not(feature = "physics"))]
    false
}

fn model_query(w: &World, reply: &mut Value) {
    for object in reply["objects"].as_array_mut().into_iter().flatten() {
        let Some(id) = object["id"].as_u64().map(Id) else {
            continue;
        };
        if let Some(bounds) = w.bounds(id).or_else(|| w.terrain_bounds(id)) {
            object["bounds"] = json!(bounds);
        }
    }
    let models: Vec<Value> = w
        .parts
        .models
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let mut entry = match m {
                Some(_) => json!({}),
                None => json!({"loaded": false}),
            };
            if let Some(name) = w.model_name(i) {
                entry["file"] = json!(name);
            }
            let Some(m) = m else { return entry };
            let clips: Vec<Value> = m
                .clips
                .iter()
                .map(|c| json!({"name": c.name, "seconds": c.duration}))
                .collect();
            entry["clips"] = json!(clips);
            entry
        })
        .collect();
    reply["models"] = json!(models);
}

/// Writes the current frame as a PNG file at `path`.
fn shot(
    world: &mut World,
    request: &Value,
    image: &mut Option<render::Camera2Image>,
) -> Result<(), String> {
    let (width, height) = frame_size(request)?;
    let path = request["path"].as_str().ok_or("`path` is required")?;
    let image = render::Camera2Image::of(image)?;
    use serde::Deserialize as _;
    let free = |key: &str| match &request[key] {
        Value::Null => Ok(None),
        value => <[f32; 3]>::deserialize(value)
            .ok()
            .filter(|at| at.iter().all(|v| v.is_finite()))
            .map(Some)
            .ok_or_else(|| format!("`{key}` must be three numbers")),
    };
    let (eye, target) = (free("eye")?, free("target")?);
    let kept = world.camera;
    if let Some(id) = subject(world, request)? {
        frame_one(world, id)?;
    }
    // A free camera, for this image only.
    world.camera.eye = eye.unwrap_or(world.camera.eye);
    world.camera.target = target.unwrap_or(world.camera.target);
    let camera = describe::View::new(world, (width, height));
    let mut drawn = vec![];
    if request["lines"] == true {
        for (ends, color) in lines::help(world) {
            drawn.extend(camera.segment(ends).map(|ends| (ends, color)));
        }
    }
    let png = image.png(world, width, height, &drawn);
    (world.camera, world.only) = (kept, None);
    let png = png?;
    std::fs::write(path, png).map_err(|e| format!("cannot write {path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A walker on a floor, going toward a wall; a box dropped into a sensor.
    fn yard(wall: bool) -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(move |w| {
                let still = |at, size| {
                    (
                        Pos(at),
                        Shape::Box(size),
                        Collider::from(Shape::Box(size)),
                        Solid,
                    )
                };
                w.spawn(still([0.0, -0.5, 0.0], [20.0, 1.0, 20.0]));
                if wall {
                    w.spawn(still([0.0, 1.0, 3.0], [4.0, 2.0, 0.2]));
                }
                let walker = Walker {
                    velocity: [0.0, 0.0, 3.0],
                    step: 0.3,
                    slope: 45.0,
                    ..Walker::new(80.0)
                };
                w.spawn((
                    Name("walker".into()),
                    Pos([0.0, 0.4, 0.0]),
                    Shape::Sphere(0.4),
                    Collider::from(Shape::Sphere(0.4)),
                    walker,
                ));
                let size = Shape::Box([1.0; 3]);
                w.spawn((
                    Name("crate".into()),
                    Pos([5.0, 3.0, 0.0]),
                    size,
                    Collider::from(size),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                ));
                w.spawn((
                    Pos([5.0, 0.5, 0.0]),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Sensor,
                ));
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
        // The floor, then the crate that fell in.
        assert_eq!(g.world.touching(sensor), [Id(1), Id(4)]);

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
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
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

    /// Takes the place of the engine's physics: everything with a `Body` sinks.
    fn sink(game: Game) -> Game {
        game.register::<Body>().system(Stage::Physics, |w| {
            for (id, (pos, _)) in w.find::<(Pos, Body)>() {
                w.set(id, Pos([pos.0[0], pos.0[1] - 1.0, 0.0]));
            }
        })
    }

    #[test]
    fn a_game_can_trade_the_physics_for_its_own() {
        let mut g = Game::empty()
            .register::<Name>()
            .register::<Pos>()
            .with(sink)
            .setup(|w| {
                w.spawn((
                    Name("a".into()),
                    Pos::default(),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                ));
            });
        g.handle(&json!({"op":"step","n":3}));
        assert_eq!(at(&mut g, "a"), [0.0, -3.0, 0.0]);
    }

    #[test]
    fn stages_order_systems_and_conditions_skip_them() {
        let mut g = Game::empty()
            .system(Stage::Sound, |w| w.tell("sound"))
            .system_if(Stage::Input, |w| w.tick() > 1, |w| w.tell("input"))
            .tick(|w| w.tell("game"));
        let reply = g.handle(&json!({"op":"step","n":2}));
        let told: Vec<&str> = reply["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["tell"].as_str())
            .collect();
        assert_eq!(told, ["game", "sound", "input", "game", "sound"]);
    }
}
