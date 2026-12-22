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
        &["scene", "--inspect", "--fullscreen"],
        &["scene", "--fullscreen", "--fullscreen"],
        &["game", "replay", "--fullscreen"],
    ] {
        let (response, out) = run(args, 2);
        assert_eq!(response["error"]["code"], "invalid_config");
        assert!(out.stderr.is_empty());
    }
}

#[test]
fn invalid_resolution_is_rejected_before_display_setup() {
    for command in [&["scene"][..], &["game", "play"]] {
        for options in [
            &["--width", "641"][..],
            &["--width", "0", "--height", "480"],
            &["--width", "-1", "--height", "480"],
            &["--width", "1.5", "--height", "480"],
            &["--width", "4294967296", "--height", "480"],
            &["--width", "4097", "--height", "1"],
            &["--width", "1920", "--height", "1081"],
            &["--width", "641", "--height", "480", "--width", "642"],
        ] {
            let args = [command, options].concat();
            assert_eq!(
                run(&args, 2).0["error"]["code"],
                "invalid_config",
                "{args:?}"
            );
        }
    }
    for command in [&["scene", "--inspect"][..], &["game", "replay"]] {
        let args = [command, &["--width", "641", "--height", "480"]].concat();
        assert_eq!(run(&args, 2).0["error"]["code"], "invalid_config");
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
    if let Err(e) = child.stdin.take().unwrap().write_all(input) {
        // The bounded reader may close before an oversized write finishes.
        assert!(
            input.len() > 65536 && code == 2 && e.kind() == std::io::ErrorKind::BrokenPipe,
            "{e}"
        );
    }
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
fn sunlight_roundtrip_and_validation() {
    let input = include_bytes!("../examples/scenes/solar.json");
    let mut request: Value = serde_json::from_slice(input).unwrap();
    assert_eq!(inspect(input, 0)["data"]["state"]["sun"]["intensity"], 1.0);
    for (key, value) in [
        ("direction", json!([0, 0, 0])),
        ("color", json!([-1, 1, 1])),
        ("intensity", json!(-1)),
    ] {
        let old = request["state"]["sun"][key].take();
        request["state"]["sun"][key] = value;
        assert_eq!(
            inspect(request.to_string().as_bytes(), 2)["error"]["code"],
            "invalid_sun"
        );
        request["state"]["sun"][key] = old;
    }
    request["state"]["sun"] = Value::Null;
    inspect(request.to_string().as_bytes(), 2);
}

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
            "invalid_id",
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

const TWINS: &[u8] = include_bytes!("../examples/scenes/pyramids.json");

#[test]
fn shared_mesh_replays_and_counts_references() {
    let data = inspect(TWINS, 0)["data"].take();
    assert_eq!(
        data["assets"],
        json!([{"id":"pyramid","kind":"mesh","triangles":6,"references":2,"status":"loaded"}])
    );
    let mut request = json!({"schema":1,"state":data["state"],"ops":[]});
    for (remaining, id) in [(1, "west"), (0, "east")] {
        request["ops"]
            .as_array_mut()
            .unwrap()
            .push(json!({"op":"remove","id":id}));
        assert_eq!(
            inspect(request.to_string().as_bytes(), 0)["data"]["assets"][0]["references"],
            remaining
        );
    }
}

#[test]
fn invalid_meshes_fail_before_drawing() {
    let original: Value = serde_json::from_slice(TWINS).unwrap();
    for (path, bad, code) in [
        ("/objects/1/mesh", json!("unknown"), "asset_not_found"),
        ("/objects/0/mesh", Value::Null, "invalid_json"),
        ("/meshes/0/id", json!("../x"), "invalid_asset_id"),
        ("/meshes/0/triangles", json!([]), "invalid_mesh"),
        ("/meshes/0/triangles/0/0", json!([1, -1, 1]), "invalid_mesh"),
        (
            "/meshes/0/triangles/1/2",
            json!([1001, 0, 0]),
            "invalid_mesh",
        ),
        (
            "/meshes",
            json!(vec![&original["state"]["meshes"][0]; 2]),
            "invalid_asset_id",
        ),
    ] {
        let mut request = original.clone();
        *request["state"].pointer_mut(path).unwrap() = bad;
        let result = inspect(request.to_string().as_bytes(), 2);
        assert_eq!(result["error"]["code"], code, "{result}");
    }
}

#[test]
fn decimal_mesh_replays_without_drift() {
    let mut doc: Value = serde_json::from_slice(TWINS).unwrap();
    let face = json!([[0.1, 0.2, 0.3], [1.1, 0.2, 0.3], [0.1, 1.2, 0.3]]);
    doc["state"]["meshes"][0]["triangles"] = json!(vec![face; 500]);
    let input = serde_json::to_vec(&doc).unwrap();
    let first = inspect(&input, 0);
    let replay = serde_json::to_vec(&json!({"schema":1,"state":first["data"]["state"]})).unwrap();
    eprintln!("input={} replay={}", input.len(), replay.len());
    let mut result = inspect(&replay, 0);
    assert_eq!(result, first);
    for _ in 1..10 {
        let input = json!({"schema":1,"state":result["data"]["state"]});
        result = inspect(input.to_string().as_bytes(), 0);
        assert_eq!(result, first);
    }
    for i in 0..10 {
        let state = &result["data"]["state"];
        let mut camera = state["camera"].clone();
        camera["position"][1] = json!(i as f32 + 0.125);
        let edit = json!({"schema":1,"state":state,"ops":[{"op":"camera","camera":camera}]});
        result = inspect(edit.to_string().as_bytes(), 0);
        assert_eq!(result["data"]["state"]["camera"], camera);
        assert_eq!(
            result["data"]["state"]["meshes"],
            first["data"]["state"]["meshes"]
        );
    }
    let faces = |state: &Value| {
        serde_json::from_value::<Vec<[[f32; 3]; 3]>>(state["meshes"][0]["triangles"].clone())
            .unwrap()
    };
    assert_eq!(faces(&result["data"]["state"]), faces(&doc["state"]));
}

#[test]
fn cli_counts_every_byte_including_newlines() {
    for size in [65535, 65536, 65537] {
        let mut input = TWINS.to_vec();
        input.resize(size - 2, b' ');
        input.extend(b"\r\n");
        if size > 65536 {
            let failure = inspect(&input, 2);
            assert_eq!(failure["error"]["code"], "input_limit");
            assert!(failure.get("data").is_none());
        } else {
            assert_eq!(inspect(&input, 0), inspect(TWINS, 0));
        }
    }
}

fn pack_faces(state: &mut Value) {
    use base64::{Engine, prelude::BASE64_STANDARD};
    let field = &mut state["meshes"][0]["triangles"];
    let faces: Vec<[[f32; 3]; 3]> = serde_json::from_value(field.take()).unwrap();
    let bytes: Vec<_> = faces
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(f32::to_le_bytes)
        .collect();
    *field = json!(format!("f32le:{}", BASE64_STANDARD.encode(bytes)));
}

#[test]
fn expanded_state_can_be_recovered_and_edited() {
    let mut doc: Value = serde_json::from_slice(TWINS).unwrap();
    let face = json!([[1e-5, 1e-5, 1e-5], [1, 1e-5, 1e-5], [1e-5, 1, 1e-5]]);
    doc["state"]["meshes"][0]["triangles"] = json!(vec![face; 1000]);
    let compact = doc.to_string().replace("0.00001", "1e-5");
    assert!(compact.len() <= 65536);
    let mut state = inspect(compact.as_bytes(), 0)["data"]["state"].take();
    let original = state["meshes"].clone();
    let expanded = json!({"schema":1,"state":state}).to_string();
    assert!(expanded.len() > 65536);
    assert_eq!(
        inspect(expanded.as_bytes(), 2)["error"]["code"],
        "input_limit"
    );
    pack_faces(&mut state);
    let edit = json!({"schema":1,"state":state,"ops":[{"op":"remove","id":"west"}]});
    let result = inspect(edit.to_string().as_bytes(), 0);
    assert_eq!(result["data"]["state"]["meshes"], original);
    assert_eq!(result["data"]["assets"][0]["references"], 1);
}

#[test]
fn packed_faces_still_require_valid_geometry() {
    let mut doc: Value = serde_json::from_slice(TWINS).unwrap();
    for (text, code) in [
        ("f32le:AAAA".into(), "invalid_json"),
        ("f32le:".to_owned() + &"?".repeat(48), "invalid_json"),
        ("f32le:".to_owned() + &"A".repeat(48), "invalid_mesh"),
        ("f32le:".to_owned() + &"/".repeat(48), "invalid_mesh"),
        ("f32le:".to_owned() + &"A".repeat(48 * 1025), "invalid_mesh"),
    ] {
        doc["state"]["meshes"][0]["triangles"] = json!(text);
        let failure = inspect(doc.to_string().as_bytes(), 2);
        assert_eq!(failure["error"]["code"], code);
        assert!(failure.get("data").is_none());
    }
}

#[test]
fn repeated_edits_preserve_f32_bits() {
    let mut doc: Value = serde_json::from_slice(TWINS).unwrap();
    let xyz = [f32::from_bits(1), -1.2345678e-20, -0.0];
    doc["state"]["camera"]["target"] = json!(xyz);
    doc["state"]["meshes"][0]["triangles"][0][0] = json!(xyz);
    for i in 0..10 {
        let mut transform = doc["state"]["objects"][0]["transform"].clone();
        transform["position"] = json!([xyz[0], xyz[1], i]);
        doc["ops"] = json!([{"op":"transform","id":"west","transform":transform}]);
        let state = inspect(doc.to_string().as_bytes(), 0)["data"]["state"].take();
        for (index, value) in [
            &state["camera"]["target"],
            &state["meshes"][0]["triangles"][0][0],
            &state["objects"][0]["transform"]["position"],
        ]
        .into_iter()
        .enumerate()
        {
            let actual: [f32; 3] = serde_json::from_value(value.clone()).unwrap();
            let mut expected = xyz;
            if index == 2 {
                expected[2] = i as f32;
            }
            assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
        }
        doc["state"] = state;
    }
}

#[test]
fn session_usage_is_structured() {
    for args in [
        &["session"][..],
        &["session", "--bad"],
        &["session", "--project", "", "--captures", "x"],
    ] {
        let (reply, _) = run(args, 2);
        assert_eq!(reply["error"]["code"], "invalid_config");
        assert!(
            reply["error"]["action"]
                .as_str()
                .unwrap()
                .contains("--project")
        );
    }
    assert!(
        run(&["unknown"], 2).0["error"]["action"]
            .as_str()
            .unwrap()
            .contains("session")
    );
}

#[test]
fn closed_output_does_not_panic() {
    use std::{io::Write, process::Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_cryless"))
        .args(["scene", "--stdin", "--inspect"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    child.stdin.take().unwrap().write_all(TWINS).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(out.stderr.is_empty());
}

#[test]
fn scene_records_must_be_maps() {
    let doc: Value = serde_json::from_slice(TWINS).unwrap();
    let state = &doc["state"];
    let camera = json!([[0, 2, 7], [0, 0, 0], 40]);
    let transform = json!([[0, 0, 0], [0, 0, 0], [1, 1, 1]]);
    for bad in [
        json!([1, state, []]),
        json!({"schema":1,"state":["x",state["camera"],[]]}),
        json!({"schema":1,"state":{"id":"x","camera":camera,"objects":[]}}),
        json!({"schema":1,"state":{"id":"x","camera":state["camera"],"objects":[["a","pyramid",state["objects"][0]["transform"]]],"meshes":state["meshes"]}}),
        json!({"schema":1,"state":{"id":"x","camera":state["camera"],"objects":[],"meshes":[["pyramid",state["meshes"][0]["triangles"]]]}}),
        json!({"schema":1,"state":state,"ops":[{"op":"camera","camera":camera}]}),
        json!({"schema":1,"state":state,"ops":[{"op":"transform","id":"west","transform":transform}]}),
        json!({"schema":1,"state":state,"ops":[{"op":"add","object":["new","pyramid",state["objects"][0]["transform"]]}]}),
    ] {
        assert_eq!(
            inspect(bad.to_string().as_bytes(), 2)["error"]["code"],
            "invalid_json"
        );
    }
}

#[test]
fn cyclic_thin_triangle_and_numeric_edges() {
    let mut doc: Value = serde_json::from_slice(TWINS).unwrap();
    let mut face = [[0., 0., 0.], [999., 998.9375, 0.], [999.0625, 999., 0.]];
    for _ in 0..3 {
        doc["state"]["meshes"][0]["triangles"] = json!([face]);
        doc["state"]["camera"]["fov_y_degrees"] = json!(120.000001);
        let out = inspect(doc.to_string().as_bytes(), 0);
        assert_eq!(out["data"]["state"]["camera"]["fov_y_degrees"], 120.0);
        face.rotate_left(1);
    }
    doc["state"]["camera"]["fov_y_degrees"] = json!(120.00001);
    assert_eq!(
        inspect(doc.to_string().as_bytes(), 2)["error"]["code"],
        "invalid_camera"
    );
}

#[test]
fn game_replays_the_reference_twice_without_a_window() {
    let run = || {
        let out = Command::new(env!("CARGO_BIN_EXE_cryless"))
            .args(["game", "replay"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let first = run();
    assert_eq!(first, run());
    let reference: Value = serde_json::from_str(include_str!(
        "../examples/games/it-was-right-there/roteiro-de-referencia.json"
    ))
    .unwrap();
    assert_eq!(first["schema"], 1);
    assert_eq!(first["ok"], true);
    assert_eq!(first["data"]["game_id"], "it-was-right-there");
    assert_eq!(
        first["data"]["steps_per_second"],
        reference["passos_por_segundo"]
    );
    let checkpoints = first["data"]["checkpoints"].as_array().unwrap();
    assert_eq!(checkpoints.len(), 7);
    for (actual, expected) in checkpoints.iter().zip(
        std::iter::once(&reference["inicio"]).chain(
            reference["sequencia"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| &e["esperado"]),
        ),
    ) {
        assert_eq!(actual["xz"][0].as_f64(), expected["xz"][0].as_f64());
        assert_eq!(actual["xz"][1].as_f64(), expected["xz"][1].as_f64());
        assert_eq!(actual["step"], expected["passo"]);
        assert_eq!(actual["status"], expected["status"]);
    }
    for (point, round) in checkpoints.iter().zip([1, 1, 1, 1, 1, 1, 2]) {
        assert_eq!(point["round_id"], round);
        assert_eq!(point["control"], "commanded");
        assert_eq!(point["game_id"], first["data"]["game_id"]);
    }
}

#[test]
fn geometry_can_exceed_the_legacy_triangle_limit() {
    let mut request: Value = serde_json::from_slice(TWINS).unwrap();
    request["state"]["meshes"][0]["triangles"] =
        json!(vec![[[0, 0, 0], [1, 0, 0], [0, 1, 0]]; 1025]);
    assert_eq!(inspect(request.to_string().as_bytes(), 0)["ok"], true);
}

const WALK: &str = "examples/projects/werewolf-walk";

#[test]
fn autonomous_run_ends_at_the_duration_declared_by_data() {
    let (value, out) = run(&["game", "auto", "--project", WALK, "--headless"], 0);
    assert!(out.stderr.is_empty());
    assert_eq!(value["data"]["duration"], 300);
    assert_eq!(value["data"]["step"], 300);
    assert_eq!(value["data"]["status"], "duration");

    // Same binary, same scene, different data: the length follows the file.
    let root = std::env::temp_dir().join(format!("cryless-auto-{}", std::process::id()));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    for file in ["cryless.json", "scene-stage.json", "assets/triangles.glb"] {
        std::fs::copy(format!("{WALK}/{file}"), root.join(file)).unwrap();
    }
    let scene = root.join("scene-stage.json");
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&scene).unwrap()).unwrap();
    let project = root.to_str().unwrap();
    doc["state"]["program"]["duration"] = json!(77);
    std::fs::write(&scene, doc.to_string()).unwrap();
    let (value, _) = run(&["game", "auto", "--project", project, "--headless"], 1);
    assert_eq!(value["ok"], false, "a mark past the duration");
    doc["state"]["program"]
        .as_object_mut()
        .unwrap()
        .remove("timeline");
    std::fs::write(&scene, doc.to_string()).unwrap();
    let (value, _) = run(&["game", "auto", "--project", project, "--headless"], 0);
    assert_eq!(value["data"]["step"], 77);

    // Without a duration the run must be refused instead of never ending.
    doc["state"]["program"]
        .as_object_mut()
        .unwrap()
        .remove("duration");
    std::fs::write(&scene, doc.to_string()).unwrap();
    let (value, _) = run(&["game", "auto", "--project", project, "--headless"], 1);
    assert_eq!(value["error"]["code"], "invalid_project");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_autonomous_options_fail_before_opening_a_window() {
    for args in [
        &["game", "auto"][..],
        &["game", "auto", "--project"],
        &["game", "auto", "--project", WALK, "--project", WALK],
        &["game", "auto", "--project", WALK, "--backend", "unknown"],
        &[
            "game",
            "auto",
            "--project",
            WALK,
            "--headless",
            "--backend",
            "vulkan",
        ],
    ] {
        let (response, _) = run(args, 2);
        assert_eq!(response["error"]["code"], "invalid_config");
    }
}

#[test]
fn a_broken_project_names_the_file_line_and_field() {
    let root = std::env::temp_dir().join(format!("cryless-errors-{}", std::process::id()));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    let manifest = std::fs::read_to_string(format!("{WALK}/cryless.json")).unwrap();
    let scene = std::fs::read_to_string(format!("{WALK}/scene-stage.json")).unwrap();
    std::fs::copy(
        format!("{WALK}/assets/triangles.glb"),
        root.join("assets/triangles.glb"),
    )
    .unwrap();
    let open = |manifest: &str, scene: &str| {
        std::fs::write(root.join("cryless.json"), manifest).unwrap();
        std::fs::write(root.join("scene-stage.json"), scene).unwrap();
        let project = root.to_str().unwrap();
        run(&["game", "auto", "--project", project, "--headless"], 1).0["error"].take()
    };

    let error = open("{\n  \"schema\": 2,\n}", &scene);
    assert_eq!(error["code"], "invalid_project");
    assert_eq!(error["file"], "cryless.json");
    assert_eq!(error["line"], 3);

    let error = open(
        &manifest,
        &scene.replacen("\"fov_y_degrees\"", "\"fov\"", 1),
    );
    assert_eq!(error["file"], "scene-stage.json");
    assert!(error["line"].as_u64().unwrap() > 1);
    let detail = error["detail"].as_str().unwrap();
    assert!(detail.contains("unknown field `fov`"), "{detail}");

    let error = open(
        &manifest.replace("assets/triangles.glb", "assets/gone.glb"),
        &scene,
    );
    assert_eq!(error["file"], "assets/gone.glb");
    assert_eq!(error["cause"], "Project file is missing");

    let mut value: Value = serde_json::from_str(&scene).unwrap();
    value["state"]["camera"]["fov_y_degrees"] = json!(500);
    let error = open(&manifest, &value.to_string());
    assert_eq!(error["code"], "invalid_camera");
    assert_eq!(error["file"], "scene-stage.json");

    let error = open(&format!("\u{feff}{manifest}"), &scene);
    assert!(error["cause"].as_str().unwrap().contains("BOM"));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_new_project_opens_and_never_replaces_files() {
    let root = std::env::temp_dir().join(format!("cryless-new-{}", std::process::id()));
    let target = root.join("First Game");
    let path = target.to_str().unwrap();
    let (value, _) = run(&["project", "new", path], 0);
    assert_eq!(value["data"]["project_id"], "my-game");
    // The template only needs a duration to be playable without a person.
    let scene = target.join("scene-main.json");
    let mut doc: Value = serde_json::from_slice(&std::fs::read(&scene).unwrap()).unwrap();
    doc["state"]["program"]["duration"] = json!(5);
    std::fs::write(&scene, doc.to_string()).unwrap();
    let (value, _) = run(&["game", "auto", "--project", path, "--headless"], 0);
    assert_eq!(value["data"]["step"], 5);

    let before = std::fs::read(&scene).unwrap();
    let (value, _) = run(&["project", "new", path], 1);
    assert_eq!(value["error"]["code"], "project_exists");
    assert_eq!(std::fs::read(&scene).unwrap(), before);
    let named = root.join("cave");
    let (value, _) = run(&["project", "new", named.to_str().unwrap()], 0);
    assert_eq!(value["data"]["project_id"], "cave");
    for args in [
        &["project"][..],
        &["project", "new"],
        &["project", "old", path],
    ] {
        let (value, _) = run(args, 2);
        assert_eq!(value["error"]["code"], "invalid_config");
    }
    std::fs::remove_dir_all(root).unwrap();
}
