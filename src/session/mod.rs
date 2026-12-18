mod live;
use crate::{
    runtime::{State, valid_id},
    scene::{HEIGHT, Result, WIDTH, error},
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
    #[serde(rename = "scene.create")]
    Create { project_id: String, state: State },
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
    State { run_id: String },
    #[serde(rename = "run.capture")]
    Capture { run_id: String },
    #[serde(rename = "run.stop")]
    Stop { run_id: String },
}

#[derive(Default)]
struct Session {
    root: PathBuf,
    captures: PathBuf,
    project: Option<String>,
    live: live::Live,
    events: Option<EventLoop<()>>,
    serial: u64,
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
impl Session {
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
            return Err(error(
                "project_not_found",
                "Unknown project",
                "Use project.open first",
            ));
        }
        Ok(())
    }
    fn id(&self) -> String {
        format!("run-{}", self.serial)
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
            Op::Create { project_id, state } => {
                self.check(&project_id)?;
                if self.live.state.is_some() {
                    return Err(error(
                        "scene_exists",
                        "Scene already created",
                        "Use the existing scene or a new session",
                    ));
                }
                state.validate()?;
                let data = json!({"project_id":project_id,"scene_id":state.id,"state":state});
                self.live.state = Some(state);
                Ok(data)
            }
            Op::Start {
                project_id,
                scene_id,
            } => {
                self.check(&project_id)?;
                if !self.live.state.as_ref().is_some_and(|s| s.id == scene_id) {
                    return Err(error(
                        "scene_not_found",
                        "Unknown scene ID",
                        "Use the scene ID returned by scene.create",
                    ));
                }
                if self.live.renderer.is_some() {
                    return Err(error("already_running", "Run active", "Stop it first"));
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
                self.live.next(self.events.as_mut().unwrap(), None)?;
                self.serial += 1;
                Ok(self.report())
            }
            Op::Stop { ref run_id } | Op::State { ref run_id } | Op::Capture { ref run_id } => {
                if self.live.renderer.is_none() || *run_id != self.id() {
                    return Err(error(
                        "run_not_found",
                        "Unknown run",
                        "Use the current run ID",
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
                            error(
                                "capture",
                                "Cannot save capture",
                                "Check destination permissions and file collisions",
                            )
                        };
                        fs::create_dir_all(&self.captures).map_err(|_| bad())?;
                        let path = self
                            .captures
                            .join(&name)
                            .into_os_string()
                            .into_string()
                            .map_err(|_| bad())?;
                        self.live
                            .next(self.events.as_mut().unwrap(), Some(path))
                            .map_err(|e| if e["code"] == "capture" { bad() } else { e })?;
                        Ok(
                            json!({"run_id":run_id,"scene_id":self.live.state.as_ref().unwrap().id,"frame":self.live.frame,"format":"ppm","width":WIDTH,"height":HEIGHT,"path":name}),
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
        self.history.push_back(json!({"severity":"error","request_id":id,"op":op,"code":e["code"],"message":e["cause"],"run_id":run_id}));
    }
    fn handle(&mut self, input: Result<Value>) -> Value {
        let active = self.live.renderer.as_ref().map(|_| self.id());
        let mut id = Value::Null;
        let mut op = Value::Null;
        let result = input.and_then(|mut v| {
            let obj = v.as_object_mut().ok_or_else(invalid)?;
            id = obj
                .remove("request_id")
                .filter(|x| x.as_str().is_some_and(valid_id))
                .unwrap_or_default();
            op = obj
                .get("op")
                .filter(|x| x.as_str().is_some_and(|s| s.len() <= 64))
                .cloned()
                .unwrap_or_default();
            if id.is_null() || obj.remove("schema") != Some(json!(1)) {
                return Err(invalid());
            }
            self.dispatch(serde_json::from_value(v).map_err(|_| invalid())?)
        });
        match result {
            Ok(data) => json!({"schema":1,"request_id":id,"op":op,"ok":true,"data":data}),
            Err(e) => {
                self.record(&id, &op, &e, active);
                json!({"schema":1,"request_id":id,"op":op,"ok":false,"error":e})
            }
        }
    }
}
fn read(input: &mut impl BufRead) -> io::Result<Option<Result<Value>>> {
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
            "Send at most 65536 bytes",
        ))
    } else {
        serde_json::from_slice(&line)
            .map_err(|_| error("invalid_json", "Malformed JSON", "Send one object per line"))
    }))
}
pub fn run(args: &[OsString]) -> ExitCode {
    let [a, root, b, captures] = args else {
        return ExitCode::from(2);
    };
    if a != "--project" || b != "--captures" {
        return ExitCode::from(2);
    }
    let mut session = Session {
        root: root.into(),
        captures: captures.into(),
        ..Default::default()
    };
    let (tx, rx) = mpsc::sync_channel(1);
    let (reply, answers) = mpsc::sync_channel::<Value>(1);
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        let mut out = io::stdout().lock();
        while let Ok(Some(v)) = read(&mut input) {
            if tx.send(v).is_err() {
                break;
            }
            let Ok(answer) = answers.recv() else { break };
            if writeln!(out, "{answer}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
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
    ExitCode::SUCCESS
}
