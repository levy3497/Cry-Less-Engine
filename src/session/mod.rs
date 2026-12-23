mod autonomous;
mod batches;
mod describe;
mod live;
mod player;
use crate::{
    game::{Direction, MAX_BATCH},
    render::Resolution,
    runtime::{Operation, State, explain_encoding, named, records, valid_id},
    scene::{Result, Snapshot, error, success},
    simulation::{Config, Simulation as Game},
};
pub use autonomous::run as autonomous;
pub use player::run as play;
use serde::{Deserialize, Deserializer, de::IntoDeserializer};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    ffi::OsString,
    fs,
    io::{self, BufRead, Read, Write},
    path::PathBuf,
    process::ExitCode,
    sync::mpsc,
};
use winit::event_loop::EventLoop;
const LIMIT: u64 = 65536;
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Control {
    Commanded,
    Hybrid,
}

fn text_enum<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> std::result::Result<T, D::Error> {
    T::deserialize(String::deserialize(deserializer)?.into_deserializer())
}

fn explicit_control<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Control>, D::Error> {
    text_enum(deserializer).map(Some)
}

fn explicit_dimension<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<u32>, D::Error> {
    u32::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventCursor {
    generation: u64,
    seq: u64,
    #[serde(default, deserialize_with = "explicit_run_id")]
    run_id: Option<String>,
}

fn explicit_run_id<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}

fn explicit_cursor<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<EventCursor>, D::Error> {
    named(d).map(Some)
}

#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
enum Op {
    #[serde(rename = "project.open")]
    Open {},
    #[serde(rename = "scene.import")]
    Import {
        project_id: String,
        asset_id: String,
    },
    #[serde(rename = "asset.inspect")]
    InspectAsset {
        project_id: String,
        asset_id: String,
    },
    #[serde(rename = "asset.list")]
    Assets { project_id: String },
    #[serde(rename = "scene.batch")]
    Batch(batches::Batch),
    #[serde(rename = "scene.page")]
    Page(batches::Page),
    #[serde(rename = "scene.state")]
    Inspect { project_id: String },
    #[serde(rename = "scene.load")]
    Load {
        project_id: String,
        snapshot: String,
    },
    #[serde(rename = "scene.save")]
    Save {
        project_id: String,
        scene_id: String,
        expected_revision: String,
    },
    #[serde(rename = "scene.release")]
    Release {
        expected_revision: Option<String>,
        project_id: String,
        scene_id: String,
    },
    #[serde(rename = "scene.edit")]
    Edit {
        project_id: String,
        scene_id: String,
        expected_revision: String,
        #[serde(deserialize_with = "records")]
        ops: Vec<Operation>,
    },
    #[serde(rename = "scene.create")]
    Create {
        project_id: String,
        #[serde(deserialize_with = "named")]
        state: Box<State>,
    },
    #[serde(rename = "diagnostics.list")]
    Diagnostics {
        #[serde(default)]
        project_id: Option<String>,
    },
    #[serde(rename = "run.start")]
    Start {
        project_id: String,
        scene_id: String,
        #[serde(default, deserialize_with = "explicit_control")]
        control: Option<Control>,
        walk: Option<Config>,
        #[serde(default)]
        headless: bool,
        #[serde(default, deserialize_with = "explicit_dimension")]
        width: Option<u32>,
        #[serde(default, deserialize_with = "explicit_dimension")]
        height: Option<u32>,
        #[serde(default)]
        fullscreen: bool,
    },
    #[serde(rename = "project.capabilities")]
    Capabilities { project_id: String },
    #[serde(rename = "game.action")]
    Action {
        run_id: String,
        round_id: u64,
        expected_step: u64,
        action: String,
        steps: u32,
    },
    #[serde(rename = "game.state")]
    GameState { run_id: String },
    #[serde(rename = "game.events")]
    GameEvents {
        run_id: String,
        #[serde(default, deserialize_with = "explicit_cursor")]
        cursor: Option<EventCursor>,
        limit: u32,
    },
    #[serde(rename = "game.ray")]
    Ray {
        run_id: String,
        from: [f32; 3],
        to: [f32; 3],
        #[serde(default)]
        radius_m: Option<f32>,
        #[serde(default)]
        ignore: Option<String>,
    },
    #[serde(rename = "game.step")]
    GameStep {
        run_id: String,
        round_id: u64,
        expected_step: u64,
        #[serde(deserialize_with = "text_enum")]
        direction: Direction,
        #[serde(default)]
        jump: bool,
        steps: u32,
    },
    #[serde(rename = "game.reset")]
    GameReset {
        run_id: String,
        round_id: u64,
        expected_step: u64,
    },
    #[serde(rename = "run.state")]
    State {
        run_id: String,
        #[serde(default)]
        summary: bool,
    },
    #[serde(rename = "run.describe")]
    Describe {
        run_id: String,
        #[serde(default)]
        offset: u32,
        #[serde(default)]
        limit: Option<u32>,
        #[serde(default)]
        changes: bool,
    },
    #[serde(rename = "run.capture")]
    Capture { run_id: String },
    #[serde(rename = "run.stop")]
    Stop { run_id: String },
}

// Deserialize from the original line. A Value map would silently keep the
// last duplicate key, including a second operation or scene ID.
#[derive(Deserialize)]
struct Request {
    schema: u32,
    request_id: String,
    #[serde(flatten)]
    command: Op,
}

#[derive(Deserialize)]
struct Tag {
    op: String,
}

#[derive(Deserialize)]
struct EditTags {
    #[serde(rename = "ops")]
    _ops: Vec<Tag>,
}
#[derive(Deserialize)]
struct Correlation {
    request_id: String,
}

struct Incoming {
    id: Value,
    op: Value,
    command: Result<Op>,
}

impl Incoming {
    fn parse(input: Result<Vec<u8>>) -> Self {
        let mut id = Value::Null;
        let mut op = Value::Null;
        let command = input.and_then(|line| {
            let malformed = || error("invalid_json", "Malformed JSON", "Send one object per line");
            if line.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
                serde_json::from_slice::<Value>(&line).map_err(|_| malformed())?;
                return Err(invalid());
            }
            let request = serde_json::from_slice::<Request>(&line);
            // A type error can occur before the parser has seen the rest.
            if let Err(e) = &request
                && (!e.is_data() || serde_json::from_slice::<Value>(&line).is_err())
            {
                return Err(malformed());
            }
            if let Ok(tag) = serde_json::from_slice::<Tag>(&line)
                && tag.op.len() <= 64
                && tag
                    .op
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                op = Value::String(tag.op);
            }
            let request = request.map_err(|_| {
                if let Ok(c) = serde_json::from_slice::<Correlation>(&line)
                    && valid_id(&c.request_id)
                {
                    id = Value::String(c.request_id);
                }
                let mut e = invalid();
                if op == "scene.create" {
                    explain_encoding(&line, &mut e);
                }
                e
            })?;
            if !valid_id(&request.request_id) {
                return Err(invalid());
            }
            id = Value::String(request.request_id);
            if request.schema != 1 || op.is_null() {
                return Err(invalid());
            }
            // The flattened envelope buffers values before decoding Op. In
            // this path Serde also accepts numeric variant tags inside edit
            // operations. Check those tags on the original JSON as strings.
            if matches!(request.command, Op::Edit { .. })
                && serde_json::from_slice::<EditTags>(&line).is_err()
            {
                return Err(invalid());
            }
            Ok(request.command)
        });
        Self { id, op, command }
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Role {
    #[default]
    Author,
    Player,
    Evaluator,
}

impl Role {
    fn allows(self, op: &Op) -> bool {
        match self {
            Self::Author => true,
            Self::Player | Self::Evaluator => match op {
                Op::Open {}
                | Op::Page(_)
                | Op::Inspect { .. }
                | Op::Start { walk: None, .. }
                | Op::State { .. }
                | Op::Describe { .. }
                | Op::Capabilities { .. }
                | Op::Action { .. }
                | Op::GameState { .. }
                | Op::GameEvents { .. }
                | Op::Ray { .. }
                | Op::GameStep { .. }
                | Op::GameReset { .. }
                | Op::Stop { .. } => true,
                Op::Capture { .. } | Op::Diagnostics { .. } => self == Self::Evaluator,
                _ => false,
            },
        }
    }
}

#[derive(Default)]
struct Session {
    role: Role,
    source: Option<crate::project::Source>,
    root: PathBuf,
    captures: PathBuf,
    project: Option<String>,
    catalog: Option<crate::project::Catalog>,
    live: live::Live,
    index: Option<crate::runtime::budget::Index>,
    events: Option<EventLoop<()>>,
    serial: u64,
    instance: String,
    generation: u64,
    revision: String,
    history: VecDeque<Value>,
    dropped: u64,
    seen: Option<describe::Seen>,
}
fn invalid() -> Value {
    error(
        "invalid_request",
        "Invalid schema, fields or operation",
        "Check session schema 1",
    )
}
fn reference(mut e: Value, field: &str, id: &str) -> Value {
    if valid_id(id) {
        e[field] = json!(id);
    }
    e
}
impl Session {
    fn check_stopped(&self, project: &str, scene: &str) -> Result<()> {
        self.check(project)?;
        if !self.live.state.as_ref().is_some_and(|s| s.id == scene) {
            return Err(reference(
                error(
                    "scene_not_found",
                    "Unknown scene ID",
                    "Check scene.state for the current scene",
                ),
                "scene_id",
                scene,
            ));
        }
        if self.live.renderer.is_some() || self.live.game.is_some() {
            return Err(error("already_running", "Run active", "Stop it first"));
        }
        Ok(())
    }
    fn scene_info(&self) -> Value {
        let Some(state) = &self.live.state else {
            return json!({"project_id":self.project,"status":"empty"});
        };
        let running = self.live.renderer.is_some() || self.live.game.is_some();
        let mut data = json!({"project_id":self.project,"scene_id":state.id,"revision":self.revision,
            "status":if running {"running"} else {"stopped"},"assets":state.assets(self.live.renderer.is_some())});
        if state.large() {
            data["paged"] = json!(true);
            data["object_count"] = json!(state.objects.len());
            data["mesh_count"] = json!(state.meshes.len());
        }
        if running {
            data["run_id"] = json!(self.id());
        }
        data
    }

    fn check_revision(&self, scene_id: &str, expected: &str) -> Result<()> {
        if expected != self.revision {
            return Err(reference(
                error(
                    "revision_conflict",
                    "Scene has changed",
                    "Read scene.state and verify the current revision",
                ),
                "scene_id",
                scene_id,
            ));
        }
        Ok(())
    }

    fn install(&mut self, state: State) -> Value {
        self.generation += 1;
        self.revision = format!("{}-{:x}", self.instance, self.generation);
        self.index = None;
        self.live.state = Some(state);
        self.scene_info()
    }

    fn open(&mut self) -> Result<Value> {
        if let Some(project) = &self.project {
            return Err(reference(
                error(
                    "already_open",
                    "Project already open",
                    "Reuse the project ID",
                ),
                "project_id",
                project,
            ));
        }
        let (id, catalog, mut source) = crate::project::open(&self.root)?;
        let initial = source.startup(&id, catalog.as_ref())?;
        self.live.cue_bank = source.audio.clone();
        self.source = Some(source);
        self.project = Some(id);
        self.catalog = catalog;
        if let Some(state) = initial {
            let name = state.id.clone();
            self.install(state);
            return Ok(json!({"project_id":self.project,"scenes":[name]}));
        }
        Ok(json!({"project_id":self.project,"scenes":[]}))
    }
    fn check(&self, id: &str) -> Result<()> {
        if self.project.as_deref() != Some(id) {
            return Err(reference(
                error(
                    "project_not_found",
                    "Unknown project",
                    "Use project.open first",
                ),
                "project_id",
                id,
            ));
        }
        Ok(())
    }
    fn id(&self) -> String {
        format!("run-{}-{:x}", self.instance, self.serial)
    }
    fn check_run(&self, run_id: &str) -> Result<()> {
        if (self.live.renderer.is_none() && self.live.game.is_none()) || run_id != self.id() {
            return Err(reference(
                error("run_not_found", "Unknown run", "Use the current run ID"),
                "requested_run_id",
                run_id,
            ));
        }
        Ok(())
    }

    fn game(&mut self, run_id: &str) -> Result<&mut Game> {
        self.check_run(run_id)?;
        self.live.game.as_mut().ok_or_else(|| {
            error(
                "game_not_active",
                "Run has no commanded game",
                "Use run.start with control commanded",
            )
        })
    }

    /// Starts the scene the running game asked for, when it asked for one.
    fn follow_scene(&mut self) -> Result<bool> {
        let Some(game) = &self.live.game else {
            return Ok(false);
        };
        let Some(scene) = game.next_scene().map(str::to_owned) else {
            return Ok(false);
        };
        let (Some(source), Some(project)) = (&self.source, &self.project) else {
            return Ok(false);
        };
        let loaded = source
            .load(project, &scene, self.catalog.as_ref())
            .and_then(|state| {
                let mut next = Game::new(&state, None)?;
                next.follow(game, &scene);
                Ok((state, next))
            });
        let entered = loaded.and_then(|(state, next)| self.live.enter(state, next));
        // A destination that fails to load leaves the match where it was.
        if entered.is_err()
            && let Some(game) = &mut self.live.game
        {
            game.stay();
        }
        entered.map(|()| true)
    }

    fn game_report(&mut self, run_id: &str) -> Result<Value> {
        let mode = self.live.control();
        let mut data = self.game(run_id)?.report(mode);
        data["event_cursor"] = json!(self.game(run_id)?.history().cursor());
        data["event_cursor"]["run_id"] = json!(run_id);
        data["run_id"] = json!(run_id);
        // Every game reply agrees with a later game.state, texts included.
        let state = self.live.rendered_state().unwrap();
        data["game_id"] = json!(state.id);
        data["texts"] = describe::texts(state, self.frame_size());
        Ok(data)
    }

    /// Size of the drawn frame. A headless run reports the default window.
    fn frame_size(&self) -> (u32, u32) {
        self.live.renderer.as_ref().map_or_else(
            || {
                let size = Resolution::default().physical();
                (size.width, size.height)
            },
            |r| r.dimensions(),
        )
    }

    fn describe(&mut self, run_id: &str, offset: u32, limit: u32, changes: bool) -> Result<Value> {
        self.check_run(run_id)?;
        if !(1..=describe::MAX_PAGE).contains(&limit) {
            return Err(error(
                "invalid_limit",
                "Expected a limit from 1 to 128",
                "Page with offset and next_offset",
            ));
        }
        let frame = self.frame_size();
        let game = self.live.game.as_ref();
        let request = describe::Request {
            state: self.live.rendered_state().unwrap(),
            actor: game.and_then(Game::actor),
            frame,
            offset,
            limit,
            changes,
        };
        let mut data = describe::describe(request, run_id, &mut self.seen);
        if let Some(game) = game {
            data["step"] = json!(game.tick());
            // The state of play, so a description needs no second request.
            let report = game.report(self.live.control());
            for key in ["counters", "outcome"] {
                if !report[key].is_null() {
                    data[key] = report[key].clone();
                }
            }
        }
        Ok(data)
    }

    fn report(&self) -> Value {
        let state = self.live.rendered_state().unwrap();
        let mut data = self.live.renderer.as_ref().map_or_else(
            || json!({"headless":true,"frame":0}),
            |r| r.report(state, self.live.frame, None),
        );
        data["status"] = json!("running");
        data["project_id"] = json!(self.project);
        data["run_id"] = json!(self.id());
        data["scene_id"] = json!(state.id);
        if let Some(game) = &self.live.game {
            data["game"] = game.report(self.live.control());
        }
        data
    }
    fn dispatch(&mut self, op: Op) -> Result<Value> {
        if !self.role.allows(&op) {
            return Err(error(
                "permission_denied",
                "Operation unavailable for this session role",
                "Use an operation allowed by the operator",
            ));
        }
        match op {
            Op::Open {} => self.open(),
            Op::Diagnostics { project_id } => {
                if let Some(p) = project_id {
                    self.check(&p)?
                }
                Ok(json!({"events":self.history,"dropped":self.dropped}))
            }
            Op::Import {
                project_id,
                asset_id,
            } => {
                self.check(&project_id)?;
                if self.live.state.is_some() {
                    return Err(error(
                        "scene_exists",
                        "Scene already installed",
                        "Release the previous scene",
                    ));
                }
                let asset = self
                    .catalog
                    .as_ref()
                    .and_then(|c| c.get(&asset_id))
                    .ok_or_else(|| error("asset_not_found", "Unknown asset", "Check asset.list"))?;
                let (state, summary) =
                    crate::model::build(&asset_id, crate::import::inspect(&asset.bytes)?)?;
                let mut data = self.install(state);
                data["model"] = summary;
                Ok(data)
            }
            Op::InspectAsset {
                project_id,
                asset_id,
            } => {
                self.check(&project_id)?;
                let asset = self
                    .catalog
                    .as_ref()
                    .and_then(|c| c.get(&asset_id))
                    .ok_or_else(|| {
                        error(
                            "asset_not_found",
                            "Unknown asset",
                            "Use an ID from asset.list",
                        )
                    })?;
                let decoded = crate::import::inspect(&asset.bytes)?;
                let output = &decoded.output;
                if output["format"] == "wav" {
                    let samples = output["samples"].as_array().map_or(0, Vec::len);
                    return Ok(json!({"format":"wav","sample_rate":output["rate"],
                        "frames":samples,"channels":1,"version":asset.version}));
                }
                if output["format"] == "glb" {
                    return crate::model::build(&asset_id, decoded).map(|(_, mut summary)| {
                        use sha2::{Digest, Sha256};
                        summary["sha256"] = json!(format!("{:x}", Sha256::digest(&asset.bytes)));
                        summary["version"] = json!(asset.version);
                        summary
                    });
                }
                Ok(decoded.output)
            }
            Op::Assets { project_id } => {
                self.check(&project_id)?;
                let assets = self
                    .live
                    .state
                    .as_ref()
                    .map(|s| s.assets(self.live.renderer.is_some()))
                    .unwrap_or_default();
                let mut data = json!({"project_id":project_id,"assets":assets});
                if let Some(s) = &self.live.state
                    && s.meshes.len() > 512
                {
                    data["mesh_count"] = json!(s.meshes.len());
                    data["paged"] = json!(true);
                }
                if let Some(catalog) = &self.catalog {
                    data["catalog"] = json!(crate::project::summary(catalog));
                }
                Ok(data)
            }
            Op::Batch(batch) => self.batch(batch),
            Op::Page(page) => self.page(page),
            Op::Inspect { project_id } => {
                self.check(&project_id)?;
                Ok(self.scene_info())
            }
            Op::Load {
                project_id,
                snapshot,
            } => {
                self.check(&project_id)?;
                if self.live.state.is_some() {
                    return Err(error(
                        "scene_exists",
                        "Scene already installed",
                        "Release the previous scene",
                    ));
                }
                let state = self.source.as_ref().unwrap().load(
                    &project_id,
                    &snapshot,
                    self.catalog.as_ref(),
                )?;
                Ok(self.install(state))
            }
            Op::Save {
                project_id,
                scene_id,
                expected_revision,
            } => {
                self.check_stopped(&project_id, &scene_id)?;
                self.check_revision(&scene_id, &expected_revision)?;
                self.source.as_ref().unwrap().save(
                    &project_id,
                    self.live.state.as_ref().unwrap(),
                    &self.revision,
                    self.catalog.as_ref(),
                )
            }
            Op::Release {
                project_id,
                scene_id,
                expected_revision,
            } => {
                self.check_stopped(&project_id, &scene_id)?;
                let expected = expected_revision.ok_or_else(|| {
                    error(
                        "revision_required",
                        "Missing expected_revision",
                        "Read scene.state and verify the scene before release",
                    )
                })?;
                self.check_revision(&scene_id, &expected)?;
                self.index = None;
                self.live.state = None;
                Ok(json!({"scene_id":scene_id,"status":"released","revision":self.revision}))
            }
            Op::Create {
                project_id,
                mut state,
            } => {
                self.check(&project_id)?;
                if self.live.state.is_some() {
                    return Err(error(
                        "scene_exists",
                        "Scene already created",
                        "Reuse the scene or call scene.release",
                    ));
                }
                let source = self.source.as_ref().unwrap();
                source.resolve(&mut state, self.catalog.as_ref())?;
                state.expand()?;
                state.validate()?;
                source.validate_cues(&state)?;
                Ok(self.install(*state))
            }
            Op::Edit {
                project_id,
                scene_id,
                expected_revision,
                ops,
            } => {
                self.check_stopped(&project_id, &scene_id)?;
                self.check_revision(&scene_id, &expected_revision)?;
                Ok(self.edit(ops)?)
            }
            Op::Start {
                project_id,
                scene_id,
                control,
                walk,
                headless,
                width,
                height,
                fullscreen,
            } => {
                self.check_stopped(&project_id, &scene_id)?;
                let resolution = Resolution::request(width, height)?;
                let hybrid = matches!(control, Some(Control::Hybrid));
                if hybrid
                    && (headless || self.live.state.as_ref().is_none_or(|s| s.program.is_none()))
                    || control.is_none() && (walk.is_some() || headless)
                    || headless && (width.is_some() || fullscreen)
                {
                    return Err(error(
                        "invalid_controller",
                        "Incompatible run options",
                        "Use commanded control and omit display options for headless",
                    ));
                }
                if let Some(source) = &self.source {
                    source.validate_cues(self.live.state.as_ref().unwrap())?;
                }
                let game = if control.is_some() {
                    let config = walk.or_else(|| self.source.as_ref()?.controller(&scene_id));
                    if let Some(cue) = config.as_ref().and_then(|c| c.step_cue()) {
                        match &self.source {
                            Some(source) => source.validate_walk(config.as_ref().unwrap())?,
                            None => return Err(crate::project::undeclared_cue(cue)),
                        }
                    }
                    Some(Game::new(self.live.state.as_ref().unwrap(), config)?)
                } else {
                    None
                };
                self.live.hybrid = hybrid;
                if headless {
                    self.live.frame = 0;
                    self.live.game = game;
                    self.live.presentation = self.live.state.clone();
                    self.live.present_start();
                    self.serial += 1;
                    return Ok(self.report());
                }
                if self.events.is_none() {
                    self.events = Some(EventLoop::new().map_err(|_| {
                        error(
                            "display",
                            "Could not open display",
                            "Check the desktop session",
                        )
                    })?)
                }
                self.live.frame = 0;
                self.live.resolution = resolution;
                self.live.fullscreen = fullscreen;
                if control.is_some() {
                    self.live.game = game;
                    self.live.presentation = self.live.state.clone();
                    self.live.present_start();
                }
                if let Err(e) = self.live.next(self.events.as_mut().unwrap(), None) {
                    self.live.stop();
                    return Err(e);
                }
                self.serial += 1;
                Ok(self.report())
            }
            Op::Capabilities { project_id } => {
                self.check(&project_id)?;
                // A run may have moved on to another scene of the project.
                let state = self.live.rendered_state();
                let actions = state
                    .and_then(|s| s.program.as_ref())
                    .map(|p| p.actions.keys().collect::<Vec<_>>())
                    .unwrap_or_default();
                let program = state.and_then(|s| s.program.as_ref());
                let input = if program.is_some() {
                    Some("game.action")
                } else if state.is_some_and(|s| {
                    s.physics.is_some()
                        || self
                            .source
                            .as_ref()
                            .and_then(|p| p.controller(&s.id))
                            .is_some()
                }) {
                    Some("game.step")
                } else {
                    None
                };
                let audio_cues = self
                    .live
                    .cue_bank
                    .as_ref()
                    .map(|bank| bank.names().collect::<Vec<_>>());
                let mut data = json!({"schema":1,"audio_cues":audio_cues,"bindings":program.map(|p| &p.bindings),"hybrid":program.is_some(),"ticks_per_second":60,"max_steps":MAX_BATCH,"actions":actions,"author":self.role==Role::Author,"capture":self.role!=Role::Player,"scene_id":state.map(|s|&s.id),"operations":["run.start","run.describe","game.state","game.events","game.reset","run.stop"],"input":input,"inputs":if state.is_some_and(|s|s.physics.is_some()) && program.is_some() {vec!["game.action","game.step"]} else {input.into_iter().collect::<Vec<_>>()},"physics":{"schema":1,"active":state.is_some_and(|s|s.physics.is_some()),"backend":"rapier","motion":"kinematic","world_unit":"metre","max_colliders":crate::physics::MAX_COLLIDERS,"max_dynamic_bodies":crate::physics::MAX_DYNAMIC,"shapes":["box","sphere","capsule"],"non_uniform_scale":false},"events":{"operation":"game.events","capacity":crate::events::CAPACITY,"max_page":crate::events::MAX_PAGE,"non_destructive":true,"cursor":"generation+seq","scope":"run_id"},"limits":{"max_request_bytes":LIMIT,"max_scene_bytes":crate::runtime::budget::limits().bytes,"max_scene_triangles":crate::runtime::budget::limits().triangles,"max_posed_vertices":crate::runtime::budget::MAX_POSED_VERTICES}});
                // Movement options of the scene, under their own field names and
                // only when declared. Text keeps 9.8 from widening as an f32 would.
                if let Some(p) = state.and_then(|s| s.physics.as_ref()) {
                    let number = |v: f32| serde_json::from_str::<Value>(&v.to_string()).ok();
                    if let Some(v) = p.gravity_m_s2.and_then(number) {
                        data["physics"]["gravity_m_s2"] = v;
                    }
                    if let Some(v) = p.jump_m_s.and_then(number) {
                        data["physics"]["jump_m_s"] = v;
                    }
                    if p.diagonal {
                        data["physics"]["diagonal"] = json!(true);
                    }
                }
                Ok(data)
            }
            Op::Action {
                run_id,
                round_id,
                expected_step,
                action,
                steps,
            } => {
                let game = self.game(&run_id)?;
                game.check_progress(round_id, expected_step)?;
                if !(1..=MAX_BATCH).contains(&steps) {
                    return Err(error(
                        "invalid_steps",
                        "Invalid batch",
                        "Use 1 to 120 steps",
                    ));
                }
                if game.finished() {
                    return Err(error("game_finished", "Terminal state", "Reset the round"));
                }
                let n = game.action(&action, steps)?;
                self.live.present_game();
                self.follow_scene()?;
                let mut report = self.game_report(&run_id)?;
                report["applied_steps"] = json!(n);
                Ok(report)
            }
            Op::GameState { run_id } => self.game_report(&run_id),
            Op::Describe {
                run_id,
                offset,
                limit,
                changes,
            } => self.describe(
                &run_id,
                offset,
                limit.unwrap_or(describe::DEFAULT_PAGE),
                changes,
            ),
            Op::Ray {
                run_id,
                from,
                to,
                radius_m,
                ignore,
            } => {
                let inside = |v: &[f32; 3]| v.iter().all(|x| x.abs() <= 1000.);
                if !inside(&from)
                    || !inside(&to)
                    || from == to
                    || radius_m.is_some_and(|r| !(0.01..=10.).contains(&r))
                {
                    return Err(error(
                        "invalid_ray",
                        "Expected two different points within 1000 m",
                        "Give from and to in metres, and radius_m from 0.01 to 10",
                    ));
                }
                let game = self.game(&run_id)?;
                let physics = game.physics().ok_or_else(|| {
                    error(
                        "no_physics",
                        "The scene declares no physics",
                        "Query a scene with state.physics",
                    )
                })?;
                Ok(json!({
                    "run_id": run_id,
                    "step": physics.tick(),
                    "hit": physics.ray(from, to, radius_m, ignore.as_deref()),
                }))
            }
            Op::GameEvents {
                run_id,
                cursor,
                limit,
            } => {
                let history = self.game(&run_id)?.history();
                if cursor
                    .as_ref()
                    .and_then(|cursor| cursor.run_id.as_deref())
                    .is_some_and(|scope| scope != run_id)
                {
                    return Err(error(
                        "event_run",
                        "Cursor belongs to another run",
                        "Omit cursor to read the current run",
                    ));
                }
                let cursor = cursor.map(|cursor| crate::events::Cursor {
                    generation: cursor.generation,
                    seq: cursor.seq,
                });
                let mut page = history.read(cursor, limit).map_err(|mut failure| {
                    if let Some(earliest) = failure.get_mut("earliest") {
                        earliest["run_id"] = json!(&run_id);
                    }
                    failure
                })?;
                for field in ["previous", "next", "earliest"] {
                    page[field]["run_id"] = json!(&run_id);
                }
                page["run_id"] = json!(run_id);
                Ok(page)
            }
            Op::GameStep {
                run_id,
                round_id,
                expected_step,
                direction,
                steps,
                jump,
            } => {
                let game = self.game(&run_id)?;
                game.check_progress(round_id, expected_step)?;
                if !(1..=MAX_BATCH).contains(&steps) {
                    return Err(error(
                        "invalid_steps",
                        "Expected 1 to 120 steps",
                        "Check the game.step batch size",
                    ));
                }
                if game.finished() {
                    return Err(error(
                        "game_finished",
                        "Round already won",
                        "Read game.state and reset the round",
                    ));
                }
                if jump && !game.jump() {
                    return Err(error(
                        "jump_unavailable",
                        "This scene has no jump",
                        "Declare physics.gravity_m_s2 and physics.jump_m_s",
                    ));
                }
                let applied = game.advance(direction, steps)?;
                self.live.present_game();
                self.follow_scene()?;
                let mut data = self.game_report(&run_id)?;
                data["applied_steps"] = json!(applied);
                Ok(data)
            }
            Op::GameReset {
                run_id,
                round_id,
                expected_step,
            } => {
                let game = self.game(&run_id)?;
                game.check_progress(round_id, expected_step)?;
                game.reset();
                self.live.present_game();
                self.game_report(&run_id)
            }
            Op::Stop { ref run_id } | Op::State { ref run_id, .. } | Op::Capture { ref run_id } => {
                self.check_run(run_id)?;
                match op {
                    Op::Stop { .. } => {
                        self.live.stop_normally();
                        Ok(json!({"run_id":run_id,"frame":self.live.frame,"status":"stopped"}))
                    }
                    Op::Capture { .. } => {
                        if self.live.renderer.is_none() {
                            return Err(error("headless", "No display", "Start a windowed run"));
                        }
                        let name = format!(
                            "{}-{run_id}-{}.ppm",
                            std::process::id(),
                            self.live.frame + 1
                        );
                        let bad = || {
                            let mut e = error(
                                "capture",
                                "Cannot save capture",
                                "Check destination permissions and file collisions",
                            );
                            e["stage"] = json!("file");
                            e
                        };
                        fs::create_dir_all(&self.captures).map_err(|_| bad())?;
                        let path = self
                            .captures
                            .join(&name)
                            .into_os_string()
                            .into_string()
                            .map_err(|_| bad())?;
                        self.live.next(self.events.as_mut().unwrap(), Some(path))?;
                        let (width, height) = self.live.renderer.as_ref().unwrap().dimensions();
                        Ok(
                            json!({"run_id":run_id,"scene_id":self.live.rendered_state().unwrap().id,"frame":self.live.frame,"format":"ppm","width":width,"height":height,"path":name}),
                        )
                    }
                    Op::State { summary: true, .. } => {
                        let state = self.live.state.as_ref().unwrap();
                        if state.large() {
                            return Ok(
                                json!({"run_id":run_id,"project_id":self.project,"scene_id":state.id,"frame":self.live.frame,"status":"running","object_count":state.objects.len(),"mesh_count":state.meshes.len(),"paged":true,"revision":self.revision}),
                            );
                        }
                        let objects: Vec<_> = state
                            .objects
                            .iter()
                            .map(|o| json!({"id":o.id,"mesh":o.mesh}))
                            .collect();
                        Ok(
                            json!({"run_id":run_id,"project_id":self.project,"scene_id":state.id,
                            "frame":self.live.frame,"status":"running","objects":objects,"assets":state.assets(self.live.renderer.is_some())}),
                        )
                    }
                    _ => Ok(self.report()),
                }
            }
        }
    }
    fn record(&mut self, id: &Value, op: &Value, e: &Value, run_id: Option<String>) {
        if self.history.len() == 128 {
            self.history.pop_front();
            self.dropped += 1
        }
        // Only retain controlled fields. Driver and platform strings can
        // contain private paths or large compiler diagnostics.
        let message = match e["code"].as_str() {
            Some(
                "display" | "surface" | "adapter" | "device" | "shader" | "pipeline" | "gpu"
                | "window",
            ) => json!("Graphics operation failed"),
            _ => e["cause"].clone(),
        };
        let mut event = json!({"severity":"error","request_id":id,"op":op,"code":e["code"],"message":message,"action":e["action"],"run_id":run_id});
        for key in [
            "stage",
            "reason",
            "mesh_index",
            "asset_id",
            "triangle_index",
            "operation_index",
            "project_id",
            "scene_id",
            "requested_run_id",
        ] {
            if let Some(value) = e.get(key) {
                event[key] = value.clone();
            }
        }
        self.history.push_back(event);
    }
    fn handle(&mut self, incoming: Incoming) -> String {
        let active = (self.live.renderer.is_some() || self.live.game.is_some()).then(|| self.id());
        let Incoming { id, op, command } = incoming;
        let result = command.and_then(|command| {
            let snapshot = match command {
                Op::Create { .. } | Op::Inspect { .. } => Snapshot::Scene,
                Op::Start { .. } | Op::State { summary: false, .. } => Snapshot::Rendered,
                _ => Snapshot::Omit,
            };
            let mut fields = self.dispatch(command)?;
            let snapshot = if !matches!(snapshot, Snapshot::Omit)
                && let Some(state) = &self.live.state
                && state.large()
            {
                fields["paged"] = json!(true);
                fields["revision"] = json!(self.revision);
                fields["object_count"] = json!(state.objects.len());
                fields["mesh_count"] = json!(state.meshes.len());
                Snapshot::Omit
            } else {
                snapshot
            };
            let envelope = json!({"schema":1,"request_id":id,"op":op,"ok":true});
            Ok(success(
                envelope,
                fields,
                match snapshot {
                    Snapshot::Rendered => self.live.rendered_state(),
                    _ => self.live.state.as_ref(),
                },
                snapshot,
            ))
        });
        match result {
            Ok(reply) => reply,
            Err(e) => {
                self.record(&id, &op, &e, active);
                json!({"schema":1,"request_id":id,"op":op,"ok":false,"error":e}).to_string()
            }
        }
    }
}
fn read(input: &mut impl BufRead) -> io::Result<Option<Result<Vec<u8>>>> {
    let mut line = Vec::new();
    if input.take(LIMIT + 3).read_until(b'\n', &mut line)? == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    } else if line.len() as u64 > LIMIT {
        input.skip_until(b'\n')?;
    }
    Ok(Some(if line.len() as u64 > LIMIT {
        Err(error(
            "input_limit",
            "Line too long",
            "Send at most 65536 bytes. For large meshes use f32le: (docs/referencia/cenas.md)",
        ))
    } else {
        Ok(line)
    }))
}
pub fn run(args: &[OsString]) -> ExitCode {
    let usage = || {
        crate::emit(
            json!({"schema":1,"ok":false,"error":error("invalid_config","Expected project and capture directories","Run cryless session --project ROOT --captures DIR [--backend vulkan|dx12] [--role author|player|evaluator]")}),
            ExitCode::from(2),
        )
    };
    let (args, role) = match args {
        [rest @ .., flag, value] if flag == "--role" => (
            rest,
            match value.to_str() {
                Some("player") => Role::Player,
                Some("evaluator") => Role::Evaluator,
                Some("author") => Role::Author,
                _ => return usage(),
            },
        ),
        _ => (args, Role::Author),
    };
    let (args, backend) = match args {
        [_, _, _, _, flag, value] if flag == "--backend" => {
            let api = match value.to_str() {
                Some("vulkan") => "vulkan",
                Some("dx12") if cfg!(windows) => "dx12",
                _ => return usage(),
            };
            (&args[..4], Some(api))
        }
        _ => (args, None),
    };
    let [a, root, b, captures] = args else {
        return usage();
    };
    if a != "--project" || b != "--captures" || root.is_empty() || captures.is_empty() {
        return usage();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let mut session = Session {
        role,
        instance: format!("{:x}-{:x}", std::process::id(), now.as_nanos()),
        root: root.into(),
        captures: captures.into(),
        ..Default::default()
    };
    session.live.backend = backend;
    let (tx, rx) = mpsc::sync_channel(1);
    let (reply, answers) = mpsc::sync_channel::<String>(1);
    let stream = std::thread::spawn(move || -> io::Result<()> {
        let mut input = io::stdin().lock();
        let mut out = io::stdout().lock();
        while let Some(v) = read(&mut input)? {
            if tx.send(Incoming::parse(v)).is_err() {
                break;
            }
            let Ok(answer) = answers.recv() else { break };
            writeln!(out, "{answer}")?;
            out.flush()?;
        }
        Ok(())
    });
    loop {
        let request = if session.live.renderer.is_some() {
            // A key in a hybrid window can also change the scene.
            let pumped = session.live.pump(session.events.as_mut().unwrap());
            if let Err(e) = pumped.and_then(|()| session.follow_scene().map(drop)) {
                session.record(&Value::Null, &json!("run"), &e, Some(session.id()));
            }
            match rx.try_recv() {
                Ok(v) => v,
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => break,
            }
        } else {
            let Ok(v) = rx.recv() else { break };
            v
        };
        if reply.send(session.handle(request)).is_err() {
            break;
        }
    }
    drop(reply);
    match stream.join() {
        Ok(Ok(())) => ExitCode::SUCCESS,
        _ => {
            let _ = writeln!(io::stderr().lock(), "Session I/O failed");
            ExitCode::FAILURE
        }
    }
}
