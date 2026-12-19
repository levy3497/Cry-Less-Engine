mod live;
use crate::{
    runtime::{State, explain_encoding, named, valid_id},
    scene::{HEIGHT, Result, Snapshot, WIDTH, error, success},
};
use serde::Deserialize;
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
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    id: String,
}
#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
enum Op {
    #[serde(rename = "project.open")]
    Open {},
    #[serde(rename = "asset.list")]
    Assets { project_id: String },
    #[serde(rename = "scene.state")]
    Inspect { project_id: String },
    #[serde(rename = "scene.release")]
    Release {
        expected_revision: Option<String>,
        project_id: String,
        scene_id: String,
    },
    #[serde(rename = "scene.create")]
    Create {
        project_id: String,
        #[serde(deserialize_with = "named")]
        state: State,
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
    },
    #[serde(rename = "run.state")]
    State {
        run_id: String,
        #[serde(default)]
        summary: bool,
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
            Ok(request.command)
        });
        Self { id, op, command }
    }
}

#[derive(Default)]
struct Session {
    root: PathBuf,
    captures: PathBuf,
    project: Option<String>,
    live: live::Live,
    events: Option<EventLoop<()>>,
    serial: u64,
    instance: String,
    generation: u64,
    revision: String,
    history: VecDeque<Value>,
    dropped: u64,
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
        if self.live.renderer.is_some() {
            return Err(error("already_running", "Run active", "Stop it first"));
        }
        Ok(())
    }
    fn scene_info(&self) -> Value {
        let Some(state) = &self.live.state else {
            return json!({"project_id":self.project,"status":"empty"});
        };
        let running = self.live.renderer.is_some();
        let mut data = json!({"project_id":self.project,"scene_id":state.id,"revision":self.revision,
            "status":if running {"running"} else {"stopped"},"assets":state.assets(running)});
        if running {
            data["run_id"] = json!(self.id());
        }
        data
    }

    fn open(&mut self) -> Result<Value> {
        if self.project.is_some() {
            return Err(error(
                "already_open",
                "Project already open",
                "Reuse the project ID",
            ));
        }
        let bad = || {
            error(
                "invalid_project",
                "Missing or invalid cryless.json",
                "Check the project manifest and schema 1",
            )
        };
        let path = self.root.join("cryless.json");
        let meta = fs::symlink_metadata(&path).map_err(|_| bad())?;
        if !meta.is_file() || meta.len() > LIMIT {
            return Err(bad());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
            .map_err(|_| bad())?;
        if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
            return Err(bad());
        }
        let m: Manifest = serde_json::from_slice(&bytes).map_err(|_| bad())?;
        if bytes.len() as u64 > LIMIT || m.schema != 1 || !valid_id(&m.id) {
            return Err(bad());
        }
        self.project = Some(m.id);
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
    fn report(&self) -> Value {
        let state = self.live.state.as_ref().unwrap();
        let mut data = self
            .live
            .renderer
            .as_ref()
            .unwrap()
            .report(state, self.live.frame, None);
        data["status"] = json!("running");
        data["project_id"] = json!(self.project);
        data["run_id"] = json!(self.id());
        data["scene_id"] = json!(state.id);
        data
    }
    fn dispatch(&mut self, op: Op) -> Result<Value> {
        match op {
            Op::Open {} => self.open(),
            Op::Diagnostics { project_id } => {
                if let Some(p) = project_id {
                    self.check(&p)?
                }
                Ok(json!({"events":self.history,"dropped":self.dropped}))
            }
            Op::Assets { project_id } => {
                self.check(&project_id)?;
                let assets = self
                    .live
                    .state
                    .as_ref()
                    .map(|s| s.assets(self.live.renderer.is_some()))
                    .unwrap_or_default();
                Ok(json!({"project_id":project_id,"assets":assets}))
            }
            Op::Inspect { project_id } => {
                self.check(&project_id)?;
                Ok(self.scene_info())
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
                if expected != self.revision {
                    return Err(reference(
                        error(
                            "revision_conflict",
                            "Scene has changed",
                            "Read scene.state and review the replacement before release",
                        ),
                        "scene_id",
                        &scene_id,
                    ));
                }
                self.live.state = None;
                Ok(json!({"scene_id":scene_id,"status":"released","revision":self.revision}))
            }
            Op::Create { project_id, state } => {
                self.check(&project_id)?;
                if self.live.state.is_some() {
                    return Err(error(
                        "scene_exists",
                        "Scene already created",
                        "Reuse the scene or call scene.release",
                    ));
                }
                state.validate()?;
                // A revision is an optimistic concurrency check, not a credential.
                self.generation += 1;
                self.revision = format!("{}-{:x}", self.instance, self.generation);
                self.live.state = Some(state);
                Ok(self.scene_info())
            }
            Op::Start {
                project_id,
                scene_id,
            } => {
                self.check_stopped(&project_id, &scene_id)?;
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
                self.live.next(self.events.as_mut().unwrap(), None)?;
                self.serial += 1;
                Ok(self.report())
            }
            Op::Stop { ref run_id } | Op::State { ref run_id, .. } | Op::Capture { ref run_id } => {
                if self.live.renderer.is_none() || *run_id != self.id() {
                    return Err(reference(
                        error("run_not_found", "Unknown run", "Use the current run ID"),
                        "requested_run_id",
                        run_id,
                    ));
                }
                match op {
                    Op::Stop { .. } => {
                        self.live.renderer = None;
                        Ok(json!({"run_id":run_id,"frame":self.live.frame,"status":"stopped"}))
                    }
                    Op::Capture { .. } => {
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
                        Ok(
                            json!({"run_id":run_id,"scene_id":self.live.state.as_ref().unwrap().id,"frame":self.live.frame,"format":"ppm","width":WIDTH,"height":HEIGHT,"path":name}),
                        )
                    }
                    Op::State { summary: true, .. } => {
                        let state = self.live.state.as_ref().unwrap();
                        let objects: Vec<_> = state
                            .objects
                            .iter()
                            .map(|o| json!({"id":o.id,"mesh":o.mesh}))
                            .collect();
                        Ok(
                            json!({"run_id":run_id,"project_id":self.project,"scene_id":state.id,
                            "frame":self.live.frame,"status":"running","objects":objects,"assets":state.assets(true)}),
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
        let active = self.live.renderer.as_ref().map(|_| self.id());
        let Incoming { id, op, command } = incoming;
        let result = command.and_then(|command| {
            let snapshot = match command {
                Op::Create { .. } | Op::Inspect { .. } => Snapshot::Scene,
                Op::Start { .. } | Op::State { summary: false, .. } => Snapshot::Rendered,
                _ => Snapshot::Omit,
            };
            let fields = self.dispatch(command)?;
            let envelope = json!({"schema":1,"request_id":id,"op":op,"ok":true});
            Ok(success(
                envelope,
                fields,
                self.live.state.as_ref(),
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
            "Send at most 65536 bytes. For large meshes use f32le: (docs/SCENES.md)",
        ))
    } else {
        Ok(line)
    }))
}
pub fn run(args: &[OsString]) -> ExitCode {
    let usage = || {
        crate::emit(
            json!({"schema":1,"ok":false,"error":error("invalid_config","Expected project and capture directories","Run cryless session --project ROOT --captures DIR [--backend vulkan|dx12]")}),
            ExitCode::from(2),
        )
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
            if let Err(e) = session.live.pump(session.events.as_mut().unwrap()) {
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
