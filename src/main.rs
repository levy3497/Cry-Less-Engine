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
mod scene;
mod session;
mod simulation;
mod terrain;
use serde_json::json;
use std::{
    env,
    ffi::OsString,
    io::{self, Write},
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

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [flag] if flag=="--import-worker") {
        return import::worker();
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
            Err(error) => {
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
        };
    }
    let logging = match parse(&args) {
        Ok(enabled) => enabled,
        Err(error) => {
            let (code, cause, action) = match error {
                UsageError::Command => (
                    "invalid_command",
                    "Expected info, scene, session or game",
                    "Run cryless info, scene, session or game",
                ),
                UsageError::Config => (
                    "invalid_config",
                    "Expected at most one --log option with off or info",
                    "Run cryless info [--log off|info]",
                ),
            };
            return emit(
                json!({"schema":1,"ok":false,"error":{"code":code,"cause":cause,"action":action}}),
                ExitCode::from(2),
            );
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
