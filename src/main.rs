#![forbid(unsafe_code)]
mod render;
mod runtime;
mod scene;
mod session;
use serde_json::json;
use std::{env, ffi::OsString, process::ExitCode};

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
    if let Some((command, options)) = args.split_first()
        && command == "session"
    {
        return session::run(options);
    }
    if let Some((command, options)) = args.split_first()
        && command == "scene"
    {
        let (output, status) = match scene::run(options) {
            Ok(data) => (json!({"schema":1,"ok":true,"data":data}), ExitCode::SUCCESS),
            Err(error) => {
                let status = if error["code"] == "invalid_config" || error["stage"] == "input" {
                    2
                } else {
                    1
                };
                (
                    json!({"schema":1,"ok":false,"error":error}),
                    ExitCode::from(status),
                )
            }
        };
        println!("{output}");
        return status;
    }
    let logging = match parse(&args) {
        Ok(enabled) => enabled,
        Err(error) => {
            let (code, cause) = match error {
                UsageError::Command => ("invalid_command", "Expected info or scene"),
                UsageError::Config => (
                    "invalid_config",
                    "Expected at most one --log option with off or info",
                ),
            };
            println!(
                "{}",
                json!({
                    "schema": 1, "ok": false,
                    "error": {"code": code, "cause": cause, "action": "Run cryless info [--log off|info]"}
                })
            );
            return ExitCode::from(2);
        }
    };
    if logging {
        eprintln!("{}", json!({"level": "info", "event": "info_requested"}));
    }
    println!(
        "{}",
        json!({
            "schema": 1, "ok": true,
            "data": {
                "version": env!("CARGO_PKG_VERSION"),
                "os": env::consts::OS,
                "arch": env::consts::ARCH,
                "log": if logging { "info" } else { "off" }
            }
        })
    );
    ExitCode::SUCCESS
}
