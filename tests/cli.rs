use serde_json::{Value, json};
use std::process::{Command, Output};

fn run(args: &[&str], code: i32) -> (Value, Output) {
    let out = Command::new(env!("CARGO_BIN_EXE_cryless"))
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert_eq!(out.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    let response: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(response["schema"], 1);
    assert_eq!(response["ok"], code == 0);
    (response, out)
}

#[test]
fn info_reports_target_without_logs_by_default() {
    let (value, out) = run(&["info"], 0);
    assert!(out.stderr.is_empty());
    assert_eq!(
        value["data"],
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "log": "off"
        })
    );
}

#[test]
fn logs_are_separate_from_results() {
    let (value, out) = run(&["info", "--log", "info"], 0);
    assert_eq!(value["data"]["log"], "info");
    let event: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(event, json!({"level":"info", "event":"info_requested"}));
    let (_, quiet) = run(&["info", "--log", "off"], 0);
    assert!(quiet.stderr.is_empty());
}

#[test]
fn invalid_requests_are_actionable() {
    for (args, code) in [
        (&[][..], "invalid_command"),
        (&["play"], "invalid_command"),
        (&["info", "--log"], "invalid_config"),
        (&["info", "--log", "debug"], "invalid_config"),
        (&["info", "--other"], "invalid_config"),
        (&["info", "--log", "info", "--log", "off"], "invalid_config"),
    ] {
        let (value, out) = run(args, 2);
        assert!(out.stderr.is_empty());
        assert_eq!(value["error"]["code"], code);
        for field in ["cause", "action"] {
            assert!(!value["error"][field].as_str().unwrap().is_empty());
        }
    }
}
