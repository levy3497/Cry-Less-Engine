//! Builds a game, runs it as a child process and keeps it reachable across
//! rebuilds: after `reload` the recorded input and steps are replayed.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod cases;
mod pack;
mod project;

pub use cases::test;
pub use pack::pack;
pub use project::create;

/// How to use this tool, and then the engine's API.
pub const GUIDE: &str = concat!(
    include_str!("../README.md"),
    "\n",
    include_str!("../guide.md")
);

/// Compiles every example of the guide.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
#[doc = include_str!("../guide.md")]
struct Examples;

const REPLY: &str = "@cle ";
const ANSWER_LIMIT: Duration = Duration::from_secs(30);
const MAX_ERRORS: usize = 10;
const MAX_LOG: usize = 40;

type Log = Arc<Mutex<Vec<String>>>;

struct Game {
    child: Child,
    input: ChildStdin,
    replies: Receiver<String>,
    log: Log,
    exe: PathBuf,
}

fn keep(log: &Log, line: String) {
    let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
    if log.len() == MAX_LOG {
        log.remove(0);
    }
    log.push(line);
}

impl Game {
    /// Runs a copy, so that the next build can overwrite the original on Windows.
    fn spawn(built: &Path, project: &Path) -> Result<Self, String> {
        static COPIES: AtomicU64 = AtomicU64::new(0);
        let number = COPIES.fetch_add(1, Ordering::Relaxed);
        let exe = built.with_extension(format!("run-{}-{number}.exe", std::process::id()));
        std::fs::copy(built, &exe).map_err(|e| format!("cannot copy the game: {e}"))?;
        let mut child = Command::new(&exe)
            // Where the game finds its `resources/`.
            .current_dir(project)
            .env("CLE_AGENT", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start the game: {e}"))?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let output = child.stdout.take().ok_or("no stdout")?;
        let errors = child.stderr.take().ok_or("no stderr")?;
        let log = Log::default();
        let (send, replies) = channel();
        let printed = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                match line.strip_prefix(REPLY) {
                    Some(reply) => {
                        if send.send(reply.to_owned()).is_err() {
                            break;
                        }
                    }
                    None => keep(&printed, line),
                }
            }
        });
        let failed = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                keep(&failed, line);
            }
        });
        Ok(Self {
            child,
            input,
            replies,
            log,
            exe,
        })
    }

    fn call(&mut self, request: &Value) -> Result<Value, String> {
        let sent = writeln!(self.input, "{request}").and_then(|()| self.input.flush());
        let reply = sent
            .ok()
            .and_then(|()| self.replies.recv_timeout(ANSWER_LIMIT).ok());
        let Some(reply) = reply else {
            let _ = self.child.kill();
            let _ = self.child.wait();
            // The reader threads finish once the process is gone.
            std::thread::sleep(Duration::from_millis(100));
            let log = self.log.lock().unwrap_or_else(|e| e.into_inner());
            return Err(format!(
                "the game crashed or did not answer; fix it and call reload\n{}",
                log.join("\n")
            ));
        };
        let reply: Value =
            serde_json::from_str(&reply).map_err(|e| format!("bad reply from the game: {e}"))?;
        match reply["error"].as_str() {
            Some(error) => Err(error.to_owned()),
            None => Ok(reply),
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.exe);
    }
}

/// One line per compiler error: where, what and the suggested fix.
fn explain(message: &Value) -> String {
    let span = message["spans"]
        .as_array()
        .and_then(|s| s.iter().find(|s| s["is_primary"] == true));
    let mut text = match span {
        Some(s) => format!(
            "{}:{}:{}: ",
            s["file_name"].as_str().unwrap_or("?"),
            s["line_start"],
            s["column_start"]
        ),
        None => String::new(),
    };
    text += message["message"].as_str().unwrap_or("compile error");
    if let Some(label) = span.and_then(|s| s["label"].as_str()) {
        text += &format!(" ({label})");
    }
    for child in message["children"].as_array().into_iter().flatten() {
        if child["level"] == "help" {
            text += &format!("; help: {}", child["message"].as_str().unwrap_or(""));
        }
    }
    text
}

/// Builds the package at `project` and returns its executable. `setup` adds to
/// the Cargo command.
fn build(project: &Path, setup: impl FnOnce(&mut Command)) -> Result<PathBuf, String> {
    let mut cargo = Command::new("cargo");
    cargo
        .args(["build", "--message-format=json", "--manifest-path"])
        .arg("Cargo.toml")
        // A relative CARGO_TARGET_DIR then lands inside the game, and `exe` resolves.
        .current_dir(project)
        .stdin(Stdio::null());
    setup(&mut cargo);
    let output = cargo
        .output()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    let mut errors = vec![];
    let mut exe = None;
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if line["message"]["level"] == "error" && errors.len() < MAX_ERRORS {
            errors.push(explain(&line["message"]));
        }
        if let Some(path) = line["executable"].as_str() {
            exe = Some(PathBuf::from(path));
        }
    }
    if !output.status.success() {
        if errors.is_empty() {
            errors.push(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        return Err(errors.join("\n"));
    }
    exe.ok_or_else(|| "the project builds no executable; add src/main.rs".to_owned())
}

#[derive(Default)]
pub struct Session {
    project: Option<PathBuf>,
    game: Option<Game>,
    history: Vec<Value>,
}

impl Session {
    /// Builds and runs a game from its first step.
    pub fn start(&mut self, project: &Path) -> Result<Value, String> {
        let built = build(project, |_| {})?;
        self.game = None;
        self.game = Some(Game::spawn(&built, project)?);
        self.project = Some(project.to_owned());
        self.history.clear();
        Ok(json!({"tick": 0}))
    }

    /// Rebuilds and returns to the same point. A build error keeps the old game.
    pub fn reload(&mut self) -> Result<Value, String> {
        let project = self.project.as_deref().ok_or("call start first")?;
        let built = build(project, |_| {})?;
        let mut game = Game::spawn(&built, project)?;
        let mut tick = json!(0);
        let (mut live, mut lost) = (vec![], vec![]);
        for request in &self.history {
            let set = request["op"] == "set";
            match game.call(request) {
                Ok(mut reply) => {
                    tick = reply["tick"].take();
                    if set {
                        live.push(request.clone());
                    }
                }
                // The new code may not have the component any more.
                Err(error) if set => lost.push(json!({"change": request, "error": error})),
                Err(error) => return Err(error),
            }
        }
        self.game = Some(game);
        let mut reply = json!({"tick": tick, "replayed": self.history.len()});
        if !live.is_empty() {
            reply["live_changes"] = json!(live);
            reply["note"] = json!("live changes are not in the code; `start` drops them");
        }
        if !lost.is_empty() {
            reply["lost"] = json!(lost);
        }
        Ok(reply)
    }

    /// The current frame as PNG bytes. `request` may ask for `lines` and for one
    /// object, by `name` or `id`.
    pub fn shot(&mut self, mut request: Value) -> Result<Vec<u8>, String> {
        let path = std::env::temp_dir().join(format!("cle-shot-{}.png", std::process::id()));
        request["op"] = json!("shot");
        request["path"] = json!(path.display().to_string());
        self.call(request)?;
        let png = std::fs::read(&path).map_err(|e| format!("cannot read the image: {e}"));
        let _ = std::fs::remove_file(&path);
        png
    }

    pub fn call(&mut self, request: Value) -> Result<Value, String> {
        let game = self.game.as_mut().ok_or("call start first")?;
        let reply = game.call(&request)?;
        if ["step", "input", "set", "files"]
            .iter()
            .any(|op| request["op"] == *op)
        {
            self.history.push(request);
        }
        Ok(reply)
    }
}
