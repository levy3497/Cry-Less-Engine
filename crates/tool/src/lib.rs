//! Builds a game, runs it as a child process and keeps it reachable across
//! rebuilds: after `reload` the recorded input and steps are replayed.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod check;
mod pack;
mod project;

pub use check::test;
pub use pack::pack;
pub use project::create;

/// How to use this tool, and then the engine's API.
pub const GUIDE: &str = concat!(
    include_str!("../README.md"),
    "\n",
    include_str!("../guide.md")
);

/// A page of the guide. Without a name, the guide itself, which lists the pages,
/// and, when this computer has Blender, where it is: it is seldom in `PATH`.
pub fn guide(page: Option<&str>) -> Result<String, String> {
    let Some(name) = page else {
        return Ok(match blender() {
            Some(path) => format!("{GUIDE}\nBlender: `{}`\n", path.display()),
            None => GUIDE.into(),
        });
    };
    let found = PAGES.iter().find(|(page, _)| *page == name);
    let names: Vec<&str> = PAGES.iter().map(|(page, _)| *page).collect();
    let missing = || format!("no page `{name}`; there is {}", names.join(", "));
    found.map(|(_, text)| (*text).into()).ok_or_else(missing)
}

fn blender() -> Option<PathBuf> {
    let name = format!("blender{}", std::env::consts::EXE_SUFFIX);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let listed = std::env::split_paths(&path).map(|folder| folder.join(&name));
    // Where the installers put it: the newest version first.
    let installed = std::env::var_os("ProgramFiles").and_then(|programs| {
        let folder = Path::new(&programs).join("Blender Foundation");
        let found = std::fs::read_dir(folder).ok()?;
        found
            .filter_map(|entry| Some(entry.ok()?.path().join(&name)))
            .filter(|path| path.is_file())
            .max_by_key(|path| version(path))
    });
    let mac = PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender");
    listed
        .chain(installed)
        .chain([mac])
        .find(|path| path.is_file())
}

/// The numbers in the name of the folder, so that 10.0 comes after 4.5.
fn version(path: &Path) -> Vec<u32> {
    let folder = path.parent().and_then(Path::file_name);
    let folder = folder.unwrap_or_default().to_string_lossy();
    let parts = folder.split(|c: char| !c.is_ascii_digit());
    parts.filter_map(|part| part.parse().ok()).collect()
}

/// The `set` request of a word such as `hero.Pos=[1,0,2]`; a number is an `id`.
/// Without a component it is of the world: `sky.bloom=1`. What is not JSON is text.
fn change(word: &str) -> Option<Value> {
    let (target, value) = word.split_once('=')?;
    let value = serde_json::from_str(value).unwrap_or_else(|_| json!(value));
    let mut request = json!({"op": "set", "field": target, "value": value});
    // Components are Rust types, and the fields of the world are not.
    let component = |(_, field): &(&str, &str)| field.starts_with(char::is_uppercase);
    let Some((object, field)) = target.split_once('.').filter(component) else {
        return Some(request);
    };
    request["field"] = field.into();
    match object.parse::<u64>() {
        Ok(id) => request["id"] = id.into(),
        Err(_) => request["name"] = object.into(),
    }
    Some(request)
}

/// The pages, served one at a time, and the examples of all the guide, compiled.
macro_rules! pages {
    ($($name:literal),*) => {
        const PAGES: &[(&str, &str)] =
            &[$(($name, include_str!(concat!("../guide/", $name, ".md")))),*];

        #[cfg(doctest)]
        #[doc = include_str!("../README.md")]
        #[doc = include_str!("../guide.md")]
        $(#[doc = include_str!(concat!("../guide/", $name, ".md"))])*
        struct Examples;
    };
}
pages!(
    "components",
    "input",
    "physics",
    "models",
    "visual",
    "menus",
    "sound",
    "saving",
    "recipes",
    "warnings"
);

const REPLY: &str = "@cle ";
const ANSWER_LIMIT: Duration = Duration::from_secs(30);
/// Measuring runs many steps in one request.
const PROFILE_LIMIT: Duration = Duration::from_secs(600);
const MAX_ERRORS: usize = 10;

/// How long an answer may take: a `step` of many steps gets longer.
fn limit(request: &Value) -> Duration {
    if request["op"] == "profile" {
        return PROFILE_LIMIT;
    }
    let steps = request["n"].as_u64().unwrap_or(0).min(36_000);
    let more = Duration::from_millis(steps * 100);
    (ANSWER_LIMIT + more).min(PROFILE_LIMIT)
}
const MAX_LOG: usize = 40;
/// Images in one answer.
const MAX_VARIATIONS: usize = 8;

type Log = Arc<Mutex<Vec<String>>>;

/// Spawns, waiting a moment if the program is still open for writing: on Linux a
/// process another thread is starting holds our fresh copy until it execs.
fn start(command: &mut Command) -> std::io::Result<Child> {
    for _ in 0..100 {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
    command.spawn()
}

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
        let mut command = Command::new(&exe);
        command
            // Where the game finds its `resources/`.
            .current_dir(project)
            .env("CLE_AGENT", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = start(&mut command).map_err(|e| format!("cannot start the game: {e}"))?;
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
        let limit = limit(request);
        let reply = sent
            .map_err(|_| RecvTimeoutError::Disconnected)
            .and_then(|()| self.replies.recv_timeout(limit));
        let slow = reply == Err(RecvTimeoutError::Timeout);
        let Ok(reply) = reply else {
            let _ = self.child.kill();
            let _ = self.child.wait();
            // The reader threads finish once the process is gone.
            std::thread::sleep(Duration::from_millis(100));
            let log = self.log.lock().unwrap_or_else(|e| e.into_inner());
            let what = if slow {
                format!(
                    "the game did not answer in {} s; ask for fewer steps (`n`), then reload",
                    limit.as_secs()
                )
            } else {
                "the game crashed; fix it and call reload".into()
            };
            return Err(format!("{what}\n{}", log.join("\n")));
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
    let output = watched(&mut cargo, BUILD_EVERY, BUILD_LIMIT)?;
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

/// How often a long build says it goes on, and when it is given up. A first build
/// compiles every dependency, so the limit is generous.
const BUILD_EVERY: Duration = Duration::from_secs(30);
const BUILD_LIMIT: Duration = Duration::from_secs(45 * 60);

/// Like `Command::output`, telling on stderr that it still runs, and no longer
/// than `limit`.
fn watched(command: &mut Command, every: Duration, limit: Duration) -> Result<Output, String> {
    let failed = |e| format!("cannot run cargo: {e}");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = command.spawn().map_err(failed)?;
    let id = child.id();
    let (sent, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || sent.send(child.wait_with_output()));
    let start = std::time::Instant::now();
    loop {
        match done.recv_timeout(every) {
            Ok(output) => return output.map_err(failed),
            Err(RecvTimeoutError::Disconnected) => return Err("cannot wait for cargo".into()),
            Err(RecvTimeoutError::Timeout) if start.elapsed() < limit => {
                eprintln!("still building, {} s", start.elapsed().as_secs());
            }
            Err(RecvTimeoutError::Timeout) => {
                stop(id);
                return Err(format!(
                    "the build did not end in {} min and was stopped",
                    limit.as_secs() / 60
                ));
            }
        }
    }
}

/// Ends a process and, on Windows, what it started.
fn stop(id: u32) {
    let mut kill = if cfg!(windows) {
        let mut kill = Command::new("taskkill");
        kill.args(["/T", "/F", "/PID"]);
        kill
    } else {
        Command::new("kill")
    };
    let _ = kill.arg(id.to_string()).stdout(Stdio::null()).status();
}

/// What `look` asks of the game at the end.
pub enum Look<'a> {
    Describe,
    Shot(&'a Path),
    /// Built for release, so that the times are the ones of a player.
    Profile,
}

/// The command line `describe`, `shot` and `profile`: runs the game, does the
/// `step=N`, `click=LABEL` and `held=KEYS` in order, then looks with the other words.
pub fn look(project: &Path, what: Look, words: &[&str]) -> Result<String, String> {
    let (mut actions, mut last, mut stepped) = (vec![], json!({}), false);
    let image = match what {
        Look::Shot(path) => Some(path),
        _ => None,
    };
    let describe = matches!(what, Look::Describe);
    let profile = matches!(what, Look::Profile);
    for word in words {
        let (key, value) = word
            .split_once('=')
            .ok_or_else(|| format!("`{word}` must be key=value"))?;
        let bad = || format!("`{word}`: bad value");
        let number = |v: &str| serde_json::from_str::<Value>(v).map_err(|_| bad());
        match key {
            "step" => actions.push(json!({"op": "step", "n": number(value)?})),
            "click" => actions.push(json!({"op": "click", "label": value})),
            "set" => actions.push(change(value).ok_or_else(bad)?),
            "held" => {
                let held: Vec<&str> = value.split(',').filter(|k| !k.is_empty()).collect();
                actions.push(json!({"op": "input", "held": held}));
            }
            "eye" | "target" if image.is_some() => {
                last[key] = value
                    .split(',')
                    .map(number)
                    .collect::<Result<Vec<_>, _>>()?
                    .into();
            }
            "name" if image.is_some() => last[key] = value.into(),
            "id" | "lines" if image.is_some() => last[key] = number(value)?,
            "width" | "height" if image.is_some() || profile => last[key] = number(value)?,
            "map" | "visible" | "offset" | "limit" if describe => last[key] = number(value)?,
            "n" if profile => last[key] = number(value)?,
            _ => return Err(format!("`{key}` is not a word of this command")),
        }
        stepped |= matches!(key, "step" | "click");
    }
    // Menus and what `setup` asked for are there after a step.
    if !stepped {
        actions.push(json!({"op": "step", "n": 1}));
    }
    let mut session = Session {
        release: profile,
        ..Session::default()
    };
    session.start(project)?;
    for action in actions {
        session.call(action)?;
    }
    match image {
        Some(path) => {
            let png = session.shot(last)?;
            std::fs::write(path, png)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            Ok(path.display().to_string())
        }
        None => {
            last["op"] = json!(if profile { "profile" } else { "describe" });
            if profile && last["n"].is_null() {
                last["n"] = json!(120);
            }
            Ok(session.call(last)?.to_string())
        }
    }
}

/// The command line `cook`: the game of `project` writes a model with its textures
/// compressed, so that it is cooked by the engine that will load it.
pub fn cook(project: &Path, from: &str, to: &str) -> Result<String, String> {
    let mut session = Session::default();
    session.start(project)?;
    Ok(session
        .call(json!({"op": "cook", "from": from, "to": to}))?
        .to_string())
}

#[derive(Default)]
pub struct Session {
    /// Builds the game for release: slower to build, and times that count.
    pub release: bool,
    project: Option<PathBuf>,
    game: Option<Game>,
    history: Vec<Value>,
    /// What runs now, to run it again without building.
    built: Option<PathBuf>,
}

impl Session {
    /// The executable and the seconds it took to build: the slow part of the cycle.
    fn build(&self, project: &Path) -> Result<(PathBuf, f64), String> {
        let start = std::time::Instant::now();
        let built = build(project, |cargo| {
            if self.release {
                cargo.arg("--release");
            }
        })?;
        Ok((built, (start.elapsed().as_secs_f64() * 10.0).round() / 10.0))
    }

    /// Builds and runs a game from its first step.
    pub fn start(&mut self, project: &Path) -> Result<Value, String> {
        let (built, seconds) = self.build(project)?;
        self.game = None;
        self.game = Some(Game::spawn(&built, project)?);
        self.project = Some(project.to_owned());
        self.built = Some(built);
        self.history.clear();
        Ok(json!({"tick": 0, "build_s": seconds}))
    }

    /// Rebuilds and returns to the same point. A build error keeps the old game.
    pub fn reload(&mut self) -> Result<Value, String> {
        let project = self.project.as_deref().ok_or("call start first")?;
        let (built, seconds) = self.build(project)?;
        let mut reply = self.replay(&built, self.history.clone(), None)?;
        reply["build_s"] = json!(seconds);
        self.built = Some(built);
        Ok(reply)
    }

    /// Saves the way to this point under a name, in `states/` of the game.
    pub fn keep(&mut self, name: &str) -> Result<Value, String> {
        let path = self.state(name)?;
        let text = json!({"history": self.history}).to_string();
        std::fs::create_dir_all(path.parent().ok_or("no folder")?)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| format!("cannot keep the state: {e}"))?;
        Ok(json!({"kept": name, "requests": self.history.len()}))
    }

    /// Returns to a kept state, or to an earlier tick of this run or of that
    /// state, by playing the same input again. What came after is dropped:
    /// `keep` it first to have both.
    pub fn back(&mut self, name: Option<&str>, tick: Option<u64>) -> Result<Value, String> {
        if name.is_none() && tick.is_none() {
            return Err("`name` or `tick` is required".into());
        }
        let history = match name {
            None => self.history.clone(),
            Some(name) => {
                let text = std::fs::read_to_string(self.state(name)?)
                    .map_err(|e| format!("no kept state `{name}`: {e}"))?;
                let mut state: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                serde_json::from_value(state["history"].take()).map_err(|e| e.to_string())?
            }
        };
        let built = self.built.clone().ok_or("call start first")?;
        self.replay(&built, history, tick)
    }

    fn state(&self, name: &str) -> Result<PathBuf, String> {
        let project = self.project.as_deref().ok_or("call start first")?;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        if name.is_empty() || !name.chars().all(plain) {
            return Err("`name` must be letters, numbers, `-` or `_`".into());
        }
        Ok(project.join("states").join(format!("{name}.json")))
    }

    /// Runs a new game through `history`, up to the tick `goal` if there is one.
    fn replay(
        &mut self,
        built: &Path,
        history: Vec<Value>,
        goal: Option<u64>,
    ) -> Result<Value, String> {
        let project = self.project.as_deref().ok_or("call start first")?;
        let mut game = Game::spawn(built, project)?;
        let mut now = 0;
        let mut kept = vec![];
        let mut tick = json!(0);
        let (mut live, mut lost, mut overwritten) = (vec![], vec![], vec![]);
        for mut request in history {
            if let Some(goal) = goal {
                if now >= goal {
                    break;
                }
                // shortcut: a `click` or a game that loads a save may pass the goal.
                if let Some(n) = request["n"].as_u64() {
                    request["n"] = json!(n.min(goal - now));
                }
            }
            let set = ["set", "spawn", "despawn"]
                .iter()
                .any(|op| request["op"] == *op);
            kept.push(request.clone());
            let request = &request;
            match game.call(request) {
                Ok(mut reply) => {
                    tick = reply["tick"].take();
                    now = tick.as_u64().unwrap_or(now);
                    if let Value::Array(rows) = reply["overwritten"].take() {
                        overwritten.extend(rows);
                    }
                    if set {
                        live.push(request.clone());
                    }
                }
                // The new code may not have the component any more.
                Err(error) if set || request["op"] == "click" => {
                    lost.push(json!({"change": request, "error": error}));
                }
                Err(error) => return Err(error),
            }
        }
        self.game = Some(game);
        let mut reply = json!({"tick": tick, "replayed": kept.len()});
        self.history = kept;
        if !live.is_empty() {
            reply["live_changes"] = json!(live);
            reply["note"] = json!("live changes are not in the code; `start` drops them");
        }
        if !overwritten.is_empty() {
            reply["overwritten"] = json!(overwritten);
        }
        if !lost.is_empty() {
            reply["lost"] = json!(lost);
        }
        Ok(reply)
    }

    /// The current frame as PNG bytes. `request` may ask for `lines`, for one
    /// object, by `name` or `id`, and for another `eye` and `target`.
    pub fn shot(&mut self, request: Value) -> Result<Vec<u8>, String> {
        self.picture(request).map(|(_, png)| png)
    }

    /// One image, as `shot` takes it, of each variation: a list of `set` requests that
    /// hold for that image only. One that fails does not stop the others.
    #[allow(clippy::type_complexity)]
    pub fn compare(
        &mut self,
        variations: Vec<Value>,
        shot: Value,
    ) -> Result<Vec<Result<(Value, Vec<u8>), String>>, String> {
        if !(1..=MAX_VARIATIONS).contains(&variations.len()) {
            return Err(format!("`variations` must have 1 to {MAX_VARIATIONS}"));
        }
        let mut one = |set| {
            let mut request = shot.clone();
            request["set"] = set;
            self.picture(request)
        };
        Ok(variations.into_iter().map(&mut one).collect())
    }

    fn picture(&mut self, mut request: Value) -> Result<(Value, Vec<u8>), String> {
        let path = std::env::temp_dir().join(format!("cle-shot-{}.png", std::process::id()));
        request["op"] = json!("shot");
        request["path"] = json!(path.display().to_string());
        let reply = self.call(request);
        let png = std::fs::read(&path).map_err(|e| format!("cannot read the image: {e}"));
        let _ = std::fs::remove_file(&path);
        Ok((reply?, png?))
    }

    pub fn call(&mut self, mut request: Value) -> Result<Value, String> {
        let game = self.game.as_mut().ok_or("call start first")?;
        let reply = game.call(&request);
        // A click that found nothing has still advanced the game.
        let click = request["op"] == "click";
        if click
            || reply.is_ok()
                && [
                    "step", "profile", "input", "set", "spawn", "despawn", "files",
                ]
                .iter()
                .any(|op| request["op"] == *op)
        {
            // A `step` that stopped early is repeated by its count alone.
            if let Some(ran) = reply.as_ref().ok().and_then(|r| r["ran"].as_u64()) {
                request = json!({"op": "step", "n": ran});
            }
            self.history.push(request);
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_becomes_a_change_of_one_object_or_of_a_name() {
        let named = json!({"op": "set", "name": "red", "field": "Pos", "value": [1, 0, 2]});
        assert_eq!(change("red.Pos=[1,0,2]"), Some(named));
        let one = json!({"op": "set", "id": 7, "field": "Walker.speed", "value": "fast"});
        assert_eq!(change("7.Walker.speed=fast"), Some(one));
        let world = json!({"op": "set", "field": "sky.bloom", "value": 1});
        assert_eq!(change("sky.bloom=1"), Some(world));
        assert_eq!(change("red.Pos"), None);
        assert!(version(Path::new("Blender 10.0/x")) > version(Path::new("Blender 4.5/x")));
    }

    #[test]
    fn a_long_step_may_take_longer_than_a_short_question() {
        assert_eq!(limit(&json!({"op": "query"})), ANSWER_LIMIT);
        assert!(limit(&json!({"op": "step", "n": 2520})) > Duration::from_secs(200));
        assert_eq!(limit(&json!({"op": "step", "n": u64::MAX})), PROFILE_LIMIT);
    }

    #[test]
    fn the_guide_lists_every_page_and_each_fits_one_reading() {
        for (name, text) in PAGES {
            assert!(GUIDE.contains(&format!("| `{name}` |")), "{name}");
            assert!(text.len() < 32_000, "{name}");
        }
        assert!(guide(Some("no such page")).unwrap_err().contains("menus"));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod busy {
    use super::*;

    #[test]
    fn starting_waits_for_a_program_still_open_for_writing() {
        let exe = std::env::temp_dir().join(format!("cle-busy-{}", std::process::id()));
        std::fs::copy("/bin/true", &exe).unwrap();
        let writer = std::fs::File::options().append(true).open(&exe).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(writer);
        });
        let status = start(&mut Command::new(&exe)).unwrap().wait().unwrap();
        release.join().unwrap();
        std::fs::remove_file(&exe).unwrap();
        assert!(status.success());
    }
}

#[cfg(test)]
mod build_limit {
    use super::*;

    #[test]
    fn a_command_that_goes_on_is_stopped() {
        let mut slow = if cfg!(windows) {
            let mut c = Command::new("ping");
            c.args(["-n", "30", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        };
        let tenth = Duration::from_millis(100);
        let told = watched(&mut slow, tenth, tenth * 3).unwrap_err();
        assert!(told.contains("was stopped"), "{told}");
    }
}
