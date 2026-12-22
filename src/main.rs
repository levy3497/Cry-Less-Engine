#![forbid(unsafe_code)]
mod actions;
mod animation;
mod audio;
mod diagnostic;
mod events;
mod game;
mod import;
mod model;
mod physics;
mod project;
mod render;
mod runtime;
mod scaffold;
mod scene;
mod session;
mod simulation;
mod terrain;
mod text;
use serde_json::json;
use std::{
    env,
    ffi::OsString,
    io::{self, IsTerminal, Write},
    process::ExitCode,
};

fn emit(output: impl std::fmt::Display, status: ExitCode) -> ExitCode {
    let mut out = io::stdout().lock();
    match writeln!(out, "{output}").and_then(|_| out.flush()) {
        Ok(()) => status,
        Err(_) => ExitCode::FAILURE,
    }
}

enum UsageError {
    Command,
    Config,
}

fn parse(args: &[OsString]) -> Result<bool, UsageError> {
    let Some((command, options)) = args.split_first() else {
        return Err(UsageError::Command);
    };
    if command != "info" {
        return Err(UsageError::Command);
    }
    match options {
        [] => Ok(false),
        [flag, level] if flag == "--log" && level == "off" => Ok(false),
        [flag, level] if flag == "--log" && level == "info" => Ok(true),
        _ => Err(UsageError::Config),
    }
}

/// A double-clicked console closes with the process: keep the reason readable.
fn hold(error: &serde_json::Value) {
    if !io::stdin().is_terminal() {
        return;
    }
    let text = |key: &str| error[key].as_str().unwrap_or_default().to_owned();
    let file = error["file"]
        .as_str()
        .map(|f| format!(" ({f})"))
        .unwrap_or_default();
    let _ = writeln!(
        io::stderr().lock(),
        "\nCould not start: {}{file}\n{}\nPress Enter to close.",
        text("cause"),
        text("action")
    );
    let _ = io::stdin().read_line(&mut String::new());
}

fn failure(error: serde_json::Value) -> ExitCode {
    let status = if error["code"] == "invalid_config" {
        2
    } else {
        1
    };
    emit(
        json!({"schema":1,"ok":false,"error":error}),
        ExitCode::from(status),
    )
}

/// A packaged game is this executable next to a `project` directory. It never
/// looks at the current directory.
fn packaged_project() -> Option<std::path::PathBuf> {
    let project = env::current_exe().ok()?.parent()?.join("project");
    project.is_dir().then_some(project)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [flag] if flag=="--import-worker") {
        return import::worker();
    }
    if args.is_empty()
        && let Some(project) = packaged_project()
    {
        return match session::play(&["--project".into(), project.into_os_string()]) {
            Ok(output) => emit(output, ExitCode::SUCCESS),
            Err(error) => {
                let status = failure(error.clone());
                hold(&error);
                status
            }
        };
    }
    if let Some((command, options)) = args.split_first()
        && command == "project"
    {
        return match scaffold::run(options) {
            Ok(data) => emit(json!({"schema":1,"ok":true,"data":data}), ExitCode::SUCCESS),
            Err(error) => failure(error),
        };
    }
    if let Some((command, options)) = args.split_first()
        && command == "session"
    {
        return session::run(options);
    }
    if let Some((command, options)) = args.split_first()
        && command == "scene"
    {
        let (output, status) = match scene::run(options) {
            Ok(output) => (output, ExitCode::SUCCESS),
            Err(error) => {
                let status = if error["code"] == "invalid_config" || error["stage"] == "input" {
                    2
                } else {
                    1
                };
                (
                    json!({"schema":1,"ok":false,"error":error}).to_string(),
                    ExitCode::from(status),
                )
            }
        };
        return emit(output, status);
    }
    if let Some((command, options)) = args.split_first()
        && command == "game"
    {
        let result = match options {
            [verb, options @ ..] if verb == "auto" => session::autonomous(options),
            [verb] if verb == "replay" => {
                game::replay().map(|data| json!({"schema":1,"ok":true,"data":data}).to_string())
            }
            [verb, options @ ..] if verb == "play" && options.iter().any(|o| o == "--project") => {
                session::play(options)
            }
            [verb, options @ ..] if verb == "play" => scene::play(options),
            _ => Err(scene::error(
                "invalid_config",
                "Expected play, replay or auto",
                "Run cryless game play, replay or auto",
            )),
        };
        return match result {
            Ok(output) => emit(output, ExitCode::SUCCESS),
            Err(error) => failure(error),
        };
    }
    let logging = match parse(&args) {
        Ok(enabled) => enabled,
        Err(error) => {
            let (code, cause, action) = match error {
                UsageError::Command => (
                    "invalid_command",
                    "Expected info, scene, session, game or project",
                    "Run cryless info, scene, session, game or project",
                ),
                UsageError::Config => (
                    "invalid_config",
                    "Expected at most one --log option with off or info",
                    "Run cryless info [--log off|info]",
                ),
            };
            let error = json!({"code":code,"cause":cause,"action":action});
            let status = emit(
                json!({"schema":1,"ok":false,"error":error}),
                ExitCode::from(2),
            );
            if args.is_empty() {
                // A package that lost its `project` directory ends up here.
                hold(&error);
            }
            return status;
        }
    };
    if logging
        && writeln!(
            io::stderr().lock(),
            "{}",
            json!({"level":"info","event":"info_requested"})
        )
        .is_err()
    {
        return emit(
            json!({"schema":1,"ok":false,"error":{"code":"log_io","cause":"Cannot write diagnostic log","action":"Check stderr or use --log off"}}),
            ExitCode::FAILURE,
        );
    }
    emit(
        json!({
            "schema": 1, "ok": true,
            "data": {
                "version": env!("CARGO_PKG_VERSION"),
                "os": env::consts::OS,
                "arch": env::consts::ARCH,
                "log": if logging { "info" } else { "off" }
            }
        }),
        ExitCode::SUCCESS,
    )
}
