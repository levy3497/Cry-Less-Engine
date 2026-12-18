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

#[test]
fn invalid_scene_options_fail_before_opening_a_window() {
    for args in [
        &["scene", "--frames", "0"][..],
        &["scene", "--frames", "1000001"],
        &["scene", "--frames", "1", "--frames", "2"],
        &["scene", "--capture", "image.png"],
        &["scene", "--backend", "unknown"],
        &["scene", "--frames"],
    ] {
        let (response, out) = run(args, 2);
        assert_eq!(response["error"]["code"], "invalid_config");
        assert!(out.stderr.is_empty());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn no_display_is_a_structured_error() {
    let out = Command::new(env!("CARGO_BIN_EXE_cryless"))
        .args(["scene", "--frames", "1"])
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["error"]["code"], "display");
}

fn inspect(input: &[u8], code: i32) -> Value {
    use std::{io::Write, process::Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_cryless"))
        .args(["scene", "--stdin", "--inspect"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stderr.is_empty());
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["ok"], code == 0);
    assert_eq!(value["schema"], 1);
    value
}

const PAIR: &[u8] = include_bytes!("../examples/scenes/pair.json");

#[test]
fn edit_camera_and_objects_then_replay_state() {
    let initial = inspect(PAIR, 0);
    let state = &initial["data"]["state"];
    assert_eq!(state["objects"].as_array().unwrap().len(), 2);
    let transform = json!({"position":[0,1,2],"rotation_degrees":[12,23,34],"scale":[1,2,3]});
    let camera = json!({"position":[0,3,6],"target":[0,1,0],"fov_y_degrees":52});
    let request = json!({"schema":1,"state":state,"ops":[
        {"op":"remove","id":"left"},
        {"op":"transform","id":"right","transform":transform},
        {"op":"camera","camera":camera}
    ]});
    let result = inspect(request.to_string().as_bytes(), 0);
    let edited = &result["data"]["state"];
    assert_eq!(edited["objects"].as_array().unwrap().len(), 1);
    assert_eq!(edited["objects"][0]["id"], "right");
    assert_eq!(edited["objects"][0]["transform"]["position"][1], 1.0);
    assert_eq!(
        edited["objects"][0]["transform"]["rotation_degrees"][2],
        34.0
    );
    assert_eq!(edited["objects"][0]["transform"]["scale"][2], 3.0);
    assert_eq!(edited["camera"]["fov_y_degrees"], 52.0);
    let replay = json!({"schema":1,"state":edited});
    assert_eq!(inspect(replay.to_string().as_bytes(), 0), result);
}

#[test]
fn rejected_batch_does_not_return_partial_state() {
    let mut req: Value = serde_json::from_slice(PAIR).unwrap();
    req["ops"]
        .as_array_mut()
        .unwrap()
        .push(json!({"op":"remove","id":"missing"}));
    let failure = inspect(req.to_string().as_bytes(), 2);
    assert_eq!(failure["error"]["code"], "not_found");
    assert_eq!(failure["error"]["operation_index"], 1);
    assert!(failure.get("data").is_none());
}

#[test]
fn reject_invalid_scene_inputs() {
    let base: Value = serde_json::from_slice(PAIR).unwrap();
    for (path, bad, code) in [
        ("/schema", json!(2), "schema"),
        ("/state/camera/position", json!([0, 1, 0]), "invalid_camera"),
        ("/state/camera/fov_y_degrees", json!(180), "invalid_camera"),
        ("/ops/0/object/id", json!("left"), "invalid_id"),
        (
            "/ops/0/object/transform/scale",
            json!([1, 0, 1]),
            "invalid_transform",
        ),
        ("/ops/0/op", json!("unknown"), "invalid_json"),
        ("/state/id", json!("../scene"), "invalid_scene"),
        (
            "/ops",
            Value::Array(vec![base["ops"][0].clone(); 129]),
            "input_limit",
        ),
        (
            "/state/objects",
            Value::Array(vec![base["state"]["objects"][0].clone(); 33]),
            "invalid_scene",
        ),
    ] {
        let mut req = base.clone();
        *req.pointer_mut(path).unwrap() = bad;
        assert_eq!(
            inspect(req.to_string().as_bytes(), 2)["error"]["code"],
            code,
            "{path}"
        );
    }
    let mut extra = base;
    extra["state"]["path"] = json!("not-an-asset");
    assert_eq!(
        inspect(extra.to_string().as_bytes(), 2)["error"]["code"],
        "invalid_json"
    );
    assert_eq!(
        inspect(&vec![b' '; 65537], 2)["error"]["code"],
        "input_limit"
    );
}
