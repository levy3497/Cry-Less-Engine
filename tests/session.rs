use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
};
struct Client {
    child: Child,
    root: PathBuf,
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.root);
    }
}
impl Client {
    fn new(name: &str) -> Self {
        Self::with_options(name, &[])
    }
    fn with_options(name: &str, options: &[&str]) -> Self {
        Self::configured(name, options, &[])
    }
    fn configured(name: &str, options: &[&str], env: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("cle-{}-{name}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_cryless"))
            .arg("session")
            .arg("--project")
            .arg(&root)
            .arg("--captures")
            .arg(root.join("shots"))
            .args(options)
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self { child, root }
    }
    fn raw(&mut self, line: &str) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
        let mut s = String::new();
        BufReader::new(self.child.stdout.as_mut().unwrap())
            .read_line(&mut s)
            .unwrap();
        serde_json::from_str(&s).unwrap()
    }
    fn call(&mut self, mut v: Value) -> Value {
        v["schema"] = json!(1);
        v["request_id"] = json!("a");
        self.raw(&v.to_string())
    }
    fn open(&mut self) {
        fs::write(
            self.root.join("cryless.json"),
            r#"{"schema":1,"id":"demo"}"#,
        )
        .unwrap();
        assert_eq!(
            self.call(json!({"op":"project.open"}))["data"],
            json!({"project_id":"demo","scenes":[]})
        );
    }
    fn create(&mut self) -> Value {
        let v: Value = serde_json::from_str(include_str!("../examples/scenes/pair.json")).unwrap();
        self.call(json!({"op":"scene.create","project_id":"demo","state":v["state"]}))
    }
}
fn clips_client(name: &str) -> Client {
    example_client(name, "clips")
}

fn example_client(name: &str, example: &str) -> Client {
    let client = Client::with_options(name, &["--backend", "vulkan"]);
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples/projects")
        .join(example);
    fs::create_dir(client.root.join("assets")).unwrap();
    for path in ["cryless.json", "scene-room.json", "assets/triangles.glb"] {
        fs::copy(project.join(path), client.root.join(path)).unwrap();
    }
    client
}

/// Changes clips in the middle of a transition and returns the final report.
fn change_clips(c: &mut Client, id: &Value, mut frame: impl FnMut(&mut Client)) -> Value {
    let mut step = 0;
    let mut last = Value::Null;
    for (action, steps) in [("reach", 30), ("turn", 30), ("rest", 90)] {
        last = c.call(json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":step,"action":action,"steps":steps}));
        step += steps;
        assert_eq!(last["data"]["step"], step, "{last}");
        frame(c);
    }
    let mut data = last["data"].take();
    for key in ["run_id", "event_cursor"] {
        data.as_object_mut().unwrap().remove(key);
    }
    data
}

#[test]
fn clip_changes_replay_and_reject_what_the_rig_lacks() {
    let mut c = example_client("transitions-invalid", "transitions");
    let path = c.root.join("scene-room.json");
    let snapshot = fs::read(&path).unwrap();
    let authored: Value = serde_json::from_slice(&snapshot).unwrap();
    for (key, value) in [
        ("clip", json!("missing")),
        ("entity", json!("nobody")),
        ("blend", json!(601)),
        ("rate", json!(17)),
    ] {
        let mut invalid = authored.clone();
        invalid["state"]["program"]["actions"]["turn"]["play"][key] = value;
        fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        let response = c.call(json!({"op":"project.open"}));
        assert_eq!(response["ok"], false, "{key}: {response}");
    }

    let reports: Vec<_> = ["transitions-a", "transitions-b"]
        .map(|name| {
            let mut c = example_client(name, "transitions");
            assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
            let run = c.call(json!({"op":"run.start","project_id":"transitions","scene_id":"room","control":"commanded","headless":true}));
            change_clips(&mut c, &run["data"]["run_id"], |_| {})
        })
        .into();
    assert_eq!(reports[0], reports[1]);
    assert_eq!(
        reports[0]["clips"]["left"][0]["clip"], "turn",
        "{}",
        reports[0]
    );
}

#[test]
#[ignore = "opens a window"]
fn clip_changes_move_only_their_entity_without_jumping() {
    let mut c = example_client("transitions-graphics", "transitions");
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run = c.call(json!({"op":"run.start","project_id":"transitions","scene_id":"room","control":"commanded"}));
    let id = run["data"]["run_id"].clone();
    // The left half of the frame above the texts, where only one actor is.
    let left = |c: &mut Client| {
        let shot = c.call(json!({"op":"run.capture","run_id":id}));
        let ppm = fs::read(
            c.root
                .join("shots")
                .join(shot["data"]["path"].as_str().unwrap()),
        )
        .unwrap();
        ppm[b"P6\n768 512\n255\n".len()..]
            .as_chunks::<{ 768 * 3 }>()
            .0[..430]
            .iter()
            .flat_map(|row| row[..384 * 3].iter().copied())
            .collect::<Vec<_>>()
    };
    let changed = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a != b).count();
    let advance = |c: &mut Client, action: &str, step, steps| {
        let response = c.call(json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":step,"action":action,"steps":steps}));
        assert_eq!(response["data"]["step"], step + steps, "{response}");
    };
    // Rest is reached through a transition, so the pose ends still.
    advance(&mut c, "rest", 0, 90);
    let rest = left(&mut c);
    advance(&mut c, "reach", 90, 1);
    let first = left(&mut c);
    assert_eq!(
        changed(&rest, &first),
        0,
        "the first tick shows the old pose"
    );
    advance(&mut c, "reach", 91, 30);
    let middle = left(&mut c);
    advance(&mut c, "reach", 121, 30);
    let end = left(&mut c);
    assert!(changed(&rest, &middle) > 0 && changed(&middle, &end) > 0);
}

#[test]
fn unsupported_clip_channel_is_rejected_by_the_worker() {
    use sha2::{Digest, Sha256};
    let mut client = clips_client("clips-unsupported-channel");
    let glb_path = client.root.join("assets/triangles.glb");
    let mut glb = fs::read(&glb_path).unwrap();
    let token = b"translation";
    let offset = glb
        .windows(token.len())
        .position(|slice| slice == token)
        .unwrap();
    glb[offset..offset + token.len()].copy_from_slice(b"unsupported");
    fs::write(glb_path, &glb).unwrap();
    let scene_path = client.root.join("scene-room.json");
    let mut scene: Value = serde_json::from_slice(&fs::read(&scene_path).unwrap()).unwrap();
    scene["state"]["resources"][0]["sha256"] = json!(format!("{:x}", Sha256::digest(&glb)));
    fs::write(scene_path, serde_json::to_vec(&scene).unwrap()).unwrap();
    let response = client.call(json!({"op":"project.open"}));
    assert_eq!(response["error"]["code"], "invalid_asset", "{response}");
}

#[test]
fn multiple_clips_import_and_validate_through_the_worker() {
    let mut c = clips_client("clips-headless");
    let path = c.root.join("scene-room.json");
    let snapshot = fs::read(&path).unwrap();
    let mut invalid: Value = serde_json::from_slice(&snapshot).unwrap();
    invalid["state"]["playback"]["right"]["clip"] = json!("missing");
    fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
    assert_eq!(
        c.call(json!({"op":"project.open"}))["error"]["code"],
        "invalid_animation"
    );
    fs::write(&path, snapshot).unwrap();
    let opened = c.call(json!({"op":"project.open"}));
    assert_eq!(
        opened["data"],
        json!({"project_id":"clips","scenes":["room"]}),
        "{opened}"
    );
    let asset = c.call(json!({"op":"asset.inspect","project_id":"clips","asset_id":"rig"}));
    assert_eq!(
        asset["data"]["animation"]["clips"],
        json!([
            {"index":0,"name":"turn","duration_s":1.0},
            {"index":1,"name":"reach","duration_s":1.0}
        ]),
        "{asset}"
    );
    let run = c.call(json!({"op":"run.start","project_id":"clips","scene_id":"room","control":"commanded","headless":true}));
    assert_eq!(run["ok"], true, "{run}");
    let action = c.call(json!({"op":"game.action","run_id":run["data"]["run_id"],"round_id":1,"expected_step":0,"action":"wait","steps":60}));
    assert_eq!(action["data"]["step"], 60, "{action}");
}

#[test]
#[ignore = "requires a desktop and Vulkan adapter"]
fn multiple_clips_deform_shared_instances_independently() {
    let mut c = clips_client("clips-graphics");
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run = c.call(
        json!({"op":"run.start","project_id":"clips","scene_id":"room","control":"commanded"}),
    );
    assert_eq!(run["ok"], true, "{run}");
    let id = &run["data"]["run_id"];
    let capture = |c: &mut Client| {
        let shot = c.call(json!({"op":"run.capture","run_id":id}));
        assert_eq!(shot["ok"], true, "{shot}");
        let ppm = fs::read(
            c.root
                .join("shots")
                .join(shot["data"]["path"].as_str().unwrap()),
        )
        .unwrap();
        let header = b"P6\n768 512\n255\n";
        assert!(ppm.starts_with(header));
        let body = &ppm[header.len()..];
        let half = |side: usize| {
            body.as_chunks::<{ 768 * 3 }>()
                .0
                .iter()
                .flat_map(|row| row[side * 384 * 3..(side + 1) * 384 * 3].iter().copied())
                .collect::<Vec<_>>()
        };
        [half(0), half(1)]
    };
    let advance = |c: &mut Client, step, steps| {
        let response = c.call(json!({"op":"game.action","round_id":1,"run_id":id,"expected_step":step,"action":"wait","steps":steps}));
        assert_eq!(response["data"]["step"], step + steps, "{response}");
    };
    let start = capture(&mut c);
    advance(&mut c, 0, 30);
    let halfway = capture(&mut c);
    assert!(
        start[0] != halfway[0] && start[1] != halfway[1],
        "each instance should deform"
    );
    advance(&mut c, 30, 30);
    let end = capture(&mut c);
    assert!(
        end[0] != start[0] && end[1] == start[1],
        "once holds while loop returns to start"
    );
    advance(&mut c, 60, 30);
    let later = capture(&mut c);
    assert!(
        later[0] == end[0] && later[1] == halfway[1],
        "once and loop play independently"
    );
    let reset = c.call(json!({"op":"game.reset","run_id":id,"round_id":1,"expected_step":90}));
    assert_eq!(reset["data"]["step"], 0, "{reset}");
    assert!(capture(&mut c) == start, "reset restores both poses");
}

fn street_client(name: &str, role: &str) -> Client {
    let mut client = Client::with_options(name, &["--backend", "vulkan", "--role", role]);
    fs::create_dir(client.root.join("assets")).unwrap();
    for (path, bytes) in [
        (
            "cryless.json",
            &include_bytes!("../examples/projects/street/cryless.json")[..],
        ),
        (
            "assets/bear.glb",
            include_bytes!("../examples/projects/street/assets/bear.glb"),
        ),
        (
            "assets/step.wav",
            include_bytes!("../examples/projects/street/assets/step.wav"),
        ),
        (
            "scene-avenue.json",
            include_bytes!("../examples/projects/street/scene-avenue.json"),
        ),
    ] {
        fs::write(client.root.join(path), bytes).unwrap();
    }
    let opened = client.call(json!({"op":"project.open"}));
    assert_eq!(
        opened["data"],
        json!({"project_id":"street","scenes":["avenue"]}),
        "{opened}"
    );
    client
}

#[test]
fn street_opens_and_walks_headless() {
    {
        let mut client = street_client("street-headless", "player");
        let run = client.call(json!({
            "op":"run.start","project_id":"street","scene_id":"avenue","control":"commanded","headless":true
        }));
        assert_eq!(run["ok"], true, "{run}");
        let step = client.call(json!({
            "op":"game.step","run_id":run["data"]["run_id"],"round_id":1,"expected_step":0,"direction":"W","steps":60
        }));
        assert_eq!(step["data"]["step"], 60, "{step}");
        assert!(
            (step["data"]["xz"][1].as_f64().unwrap() - 0.6).abs() < 0.00001,
            "{step}"
        );
    }
}

#[test]
fn resource_cues_are_validated_and_emit_distinct_headless_events() {
    let mut client = Client::new("resource-cues");
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/projects/cues");
    fs::create_dir(client.root.join("assets")).unwrap();
    for path in [
        "cryless.json",
        "scene-room.json",
        "assets/rise.wav",
        "assets/fall.wav",
    ] {
        fs::copy(project.join(path), client.root.join(path)).unwrap();
    }
    let invalid = client.root.join("assets/fall.wav");
    fs::write(&invalid, b"RIFF invalid").unwrap();
    let opened = client.call(json!({"op":"project.open"}));
    assert_eq!(opened["error"]["code"], "invalid_audio", "{opened}");
    fs::copy(project.join("assets/fall.wav"), invalid).unwrap();
    let opened = client.call(json!({"op":"project.open"}));
    assert_eq!(
        opened["data"],
        json!({"project_id":"cues","scenes":["room"]}),
        "{opened}"
    );
    let capabilities = client.call(json!({"op":"project.capabilities","project_id":"cues"}));
    assert_eq!(capabilities["data"]["audio_cues"], json!(["fall", "rise"]));
    assert_eq!(
        capabilities["data"]["limits"],
        json!({"max_request_bytes":65536,"max_scene_bytes":134217728,"max_scene_triangles":4000000,"max_posed_vertices":250000})
    );
    let wav = client.call(json!({"op":"asset.inspect","project_id":"cues","asset_id":"rise"}));
    assert_eq!(
        wav["data"],
        json!({"format":"wav","sample_rate":8000,"frames":1200,"channels":1,"version":1})
    );
    let run = client.call(json!({"op":"run.start","project_id":"cues","scene_id":"room","control":"commanded","headless":true}));
    assert_eq!(run["ok"], true, "{run}");
    let run_id = &run["data"]["run_id"];
    for (step, action) in ["first", "second"].into_iter().enumerate() {
        let response = client.call(json!({"op":"game.action","run_id":run_id,"round_id":1,"expected_step":step,"action":action,"steps":1}));
        assert_eq!(response["data"]["step"], step + 1, "{response}");
    }
    let events = json!({"op":"game.events","run_id":run_id,"limit":128});
    let page = client.call(events.clone());
    let cue_names: Vec<_> = page["data"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == "presentation_cue")
        .map(|event| &event["payload"]["id"])
        .collect();
    assert_eq!(cue_names, [&json!("rise"), &json!("fall")], "{page}");
    assert_eq!(page, client.call(events.clone()));
    assert_eq!(
        client.call(json!({"op":"game.reset","run_id":run_id,"round_id":1,"expected_step":2}))["ok"],
        true
    );
    assert_eq!(client.call(events)["data"]["events"], json!([]));
    assert_eq!(
        client.call(json!({"op":"run.stop","run_id":run_id}))["ok"],
        true
    );
    let authored = client.call(json!({"op":"scene.state","project_id":"cues"}));
    let released = client.call(
        json!({"op":"scene.release","project_id":"cues","scene_id":"room",
        "expected_revision":authored["data"]["revision"]}),
    );
    assert_eq!(released["ok"], true, "{released}");
    let mut invalid = authored["data"]["state"].clone();
    invalid["program"]["actions"]["first"]["cue"] = json!("unknown");
    let rejected = client.call(json!({"op":"scene.create","project_id":"cues","state":invalid}));
    assert_eq!(rejected["error"]["code"], "invalid_audio", "{rejected}");
    let created = client
        .call(json!({"op":"scene.create","project_id":"cues","state":authored["data"]["state"]}));
    assert_eq!(created["ok"], true, "{created}");
}

#[test]
fn rejected_start_dimensions_preserve_the_stopped_scene() {
    let mut client = Client::new("resolution");
    client.open();
    assert_eq!(client.create()["ok"], true);
    let inspect = json!({"op":"scene.state","project_id":"demo"});
    let before = client.call(inspect.clone())["data"].clone();
    for fullscreen in [json!("true"), json!(1), Value::Null] {
        let response = client.call(json!({
            "op":"run.start","project_id":"demo","scene_id":"studio","fullscreen":fullscreen
        }));
        assert_eq!(response["error"]["code"], "invalid_request", "{response}");
        assert_eq!(client.call(inspect.clone())["data"], before);
    }
    for (width, height, code) in [
        (json!(641), None, "invalid_config"),
        (json!(0), Some(480), "invalid_config"),
        (json!(4097), Some(1), "invalid_config"),
        (json!(1920), Some(1081), "invalid_config"),
        (json!(-1), Some(480), "invalid_request"),
        (json!(1.5), Some(480), "invalid_request"),
        (json!(null), Some(480), "invalid_request"),
        (json!("641"), Some(480), "invalid_request"),
        (json!(4294967296_u64), Some(480), "invalid_request"),
    ] {
        let mut start =
            json!({"op":"run.start","project_id":"demo","scene_id":"studio","width":width});
        if let Some(height) = height {
            start["height"] = json!(height);
        }
        let response = client.call(start);
        assert_eq!(response["request_id"], "a");
        assert_eq!(response["error"]["code"], code, "{response}");
        assert_eq!(client.call(inspect.clone())["data"], before);
    }
}

#[test]
fn open_recovers_after_bad_line() {
    let mut c = Client::new("bad");
    assert_eq!(c.raw("{")["error"]["code"], "invalid_json");
    let extra = c.call(json!({"op":"project.open","extra":1}));
    assert_eq!(extra["request_id"], "a");
    assert_eq!(extra["error"]["code"], "invalid_request");
    assert_eq!(c.raw(&"x".repeat(65537))["error"]["code"], "input_limit");
    c.open();
}

#[test]
fn session_contract_recovers_project_id_when_open_reply_is_lost() {
    let mut c = Client::new("open-reply");
    c.open();
    let retry = c.call(json!({"op":"project.open"}));
    assert_eq!(retry["error"]["code"], "already_open");
    assert_eq!(retry["error"]["project_id"], "demo");
    assert_eq!(
        c.call(json!({"op":"scene.state","project_id":retry["error"]["project_id"]}))["ok"],
        true
    );
}

#[test]
fn session_contract_rejects_numeric_edit_tags_without_mutating() {
    let mut c = Client::new("edit-tag");
    c.open();
    let created = c.create();
    let scene = &created["data"];
    let edit = c.call(
        json!({"op":"scene.edit","project_id":"demo","scene_id":scene["scene_id"],
        "expected_revision":scene["revision"],"ops":[{"op":1,"id":"left"}]}),
    );
    assert_eq!(edit["error"]["code"], "invalid_request");
    assert_eq!(
        c.call(json!({"op":"scene.state","project_id":"demo"}))["data"],
        *scene
    );
}

#[test]
fn session_contract_requires_textual_game_modes_and_directions() {
    let mut c = Client::new("game-shape");
    for control in [json!({"commanded":null}), Value::Null, json!(0)] {
        let reply = c.call(
            json!({"op":"run.start","project_id":"missing","scene_id":"missing","control":control}),
        );
        assert_eq!(reply["request_id"], "a");
        assert_eq!(reply["error"]["code"], "invalid_request");
    }
    for direction in [json!({"W":null}), Value::Null, json!(0)] {
        let reply = c.call(json!({"op":"game.step","run_id":"missing","round_id":1,"expected_step":0,"direction":direction,"steps":1}));
        assert_eq!(reply["error"]["code"], "invalid_request");
    }
    let reply = c.call(
        json!({"op":"run.start","project_id":"missing","scene_id":"missing","control":"commanded"}),
    );
    assert_eq!(reply["error"]["code"], "project_not_found");
    let reply = c.call(json!({"op":"game.step","run_id":"missing","round_id":1,"expected_step":0,"direction":"W","steps":1}));
    assert_eq!(reply["error"]["code"], "run_not_found");
}
#[test]
fn manifest_rejects_shared_file_before_opening_project() {
    let mut c = Client::new("manifest-links");
    let source = c.root.join("shared.json");
    fs::write(&source, r#"{"schema":1,"id":"demo"}"#).unwrap();
    fs::hard_link(&source, c.root.join("cryless.json")).unwrap();
    let open = json!({"op":"project.open"});
    let failed = c.call(open.clone());
    assert_eq!(failed["error"]["code"], "invalid_project");
    assert!(!failed.to_string().contains("shared.json"));
    fs::remove_file(source).unwrap();
    assert_eq!(c.call(open)["ok"], true);
}

#[test]
fn security_catalog_refuses_truncated_and_over_budget_assets() {
    let mut c = Client::new("security-budget");
    fs::create_dir(c.root.join("assets")).unwrap();
    let doc = json!({"schema":2,"id":"demo","assets":[{"id":"data","path":"assets/block.bin","version":1}]});
    fs::write(c.root.join("cryless.json"), doc.to_string()).unwrap();
    let block = c.root.join("assets/block.bin");
    fs::File::create_new(&block)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert_eq!(
        c.call(json!({"op":"project.open"}))["error"]["code"],
        "invalid_project"
    );
    fs::write(block, b"123").unwrap();
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    assert_eq!(
        c.call(json!({"op":"asset.inspect","project_id":"demo","asset_id":"data"}))["error"]["code"],
        "invalid_asset"
    );
}

#[cfg(unix)]
#[test]
fn security_catalog_refuses_directory_symlink() {
    let mut c = Client::new("security-link");
    fs::create_dir(c.root.join("other")).unwrap();
    fs::write(c.root.join("other/data.bin"), b"test").unwrap();
    std::os::unix::fs::symlink("other", c.root.join("assets")).unwrap();
    fs::write(
        c.root.join("cryless.json"),
        json!({"schema":2,"id":"demo","assets":[
            {"id":"data","path":"assets/data.bin","version":1}
        ]})
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        c.call(json!({"op":"project.open"}))["error"]["code"],
        "invalid_project"
    );
}

#[test]
fn catalog_rejects_files_with_multiple_links() {
    let mut c = Client::new("catalog-links");
    fs::create_dir(c.root.join("assets")).unwrap();
    let source = c.root.join("private.bin");
    fs::write(&source, b"test-only").unwrap();
    fs::hard_link(&source, c.root.join("assets/local.bin")).unwrap();
    let manifest = json!({"schema":2,"id":"demo","assets":[
        {"id":"sample","path":"assets/local.bin","version":1}
    ]});
    fs::write(c.root.join("cryless.json"), manifest.to_string()).unwrap();
    let open = json!({"op":"project.open"});
    assert_eq!(c.call(open.clone())["ok"], false);
    fs::remove_file(source).unwrap();
    assert_eq!(c.call(open)["ok"], true);
}

#[test]
fn project_catalog_retries_without_publishing_partial_assets() {
    let mut c = Client::new("catalog");
    fs::create_dir(c.root.join("assets")).unwrap();
    fs::write(c.root.join("assets/block.bin"), b"abc").unwrap();
    let item = json!({"id":"block","path":"assets/block.bin","version":1});
    let open = json!({"op":"project.open"});
    for path in [
        "../block.bin",
        "assets/../block.bin",
        "assets/CON.bin",
        "assets/foo:bar",
        "assets/missing.bin",
        "assets/block.bin",
    ] {
        let mut bad = item.clone();
        bad["path"] = json!(path);
        if path != "assets/block.bin" {
            bad["id"] = json!("other");
        }
        fs::write(
            c.root.join("cryless.json"),
            json!({"schema":2,"id":"demo","assets":[item,bad]}).to_string(),
        )
        .unwrap();
        assert_eq!(c.call(open.clone())["ok"], false);
    }
    fs::write(
        c.root.join("cryless.json"),
        json!({"schema":2,"id":"demo","assets":[item]}).to_string(),
    )
    .unwrap();
    assert_eq!(c.call(open)["ok"], true);
    fs::remove_file(c.root.join("assets/block.bin")).unwrap();
    let list = c.call(json!({"op":"asset.list","project_id":"demo"}));
    assert_eq!(
        list["data"]["catalog"][0],
        json!({"id":"block","version":1,"bytes":3})
    );
}

#[test]
fn security_roles_are_fixed_by_operator() {
    for role in ["player", "evaluator"] {
        let mut c = Client::with_options(role, &["--role", role]);
        fs::write(c.root.join("cryless.json"), r#"{"schema":1,"id":"demo"}"#).unwrap();
        assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
        let inspect = json!({"op":"scene.state","project_id":"demo"});
        let before = c.call(inspect.clone());
        assert_eq!(before["data"]["status"], "empty");
        assert_eq!(c.create()["error"]["code"], "permission_denied");
        assert_eq!(c.call(json!({"op":"run.start","project_id":"demo","scene_id":"absent","headless":true,"control":"commanded","walk":{"object":"left","speed_mm_s":2000}}))["error"]["code"],"permission_denied");
        assert_eq!(
            c.call(json!({"op":"scene.release","project_id":"demo","scene_id":"absent"}))["error"]
                ["code"],
            "permission_denied"
        );
        assert_eq!(
            c.call(json!({"op":"project.open","role":"author"}))["ok"],
            false
        );
        assert_eq!(c.call(inspect)["data"], before["data"]);
        let capture = c.call(json!({"op":"run.capture","run_id":"missing"}));
        assert_eq!(
            capture["error"]["code"] == "permission_denied",
            role == "player"
        );
    }
}

#[test]
fn security_isolated_import_only_sees_catalog_bytes() {
    let mut c = Client::new("isolated");
    fs::create_dir(c.root.join("assets")).unwrap();
    let manifest = json!({"schema":2,"id":"demo","assets":[
        {"id":"sample","path":"assets/sample.bin","version":1},
        {"id":"bad","path":"assets/bad.bin","version":1}
    ]});
    fs::write(c.root.join("cryless.json"), manifest.to_string()).unwrap();
    fs::write(c.root.join("assets/sample.bin"), b"P6\n1 1\n255\nabc").unwrap();
    fs::write(c.root.join("assets/bad.bin"), b"P6\n1 1\n255\n").unwrap();
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    fs::remove_file(c.root.join("assets/sample.bin")).unwrap();
    let inspect = json!({"op":"asset.inspect","project_id":"demo","asset_id":"sample"});
    let good = c.call(inspect.clone());
    assert_eq!(good["data"]["format"], "ppm", "{good}");
    assert_eq!(good["data"]["width"], 1);
    for id in ["bad", "../sample", "missing"] {
        let mut bad = inspect.clone();
        bad["asset_id"] = json!(id);
        assert_eq!(c.call(bad)["ok"], false);
    }
    assert_eq!(c.call(inspect)["data"], good["data"]);
}

#[test]
fn security_save_checks_disk_and_revision_and_never_overwrites() {
    let mut c = Client::new("save-security");
    c.open();
    let created = c.create();
    let mut save = json!({"op":"scene.save","scene_id":"studio","project_id":"demo","expected_revision":"stale"});
    assert_eq!(c.call(save.clone())["error"]["code"], "revision_conflict");
    save["expected_revision"] = created["data"]["revision"].clone();
    let manifest = c.root.join("cryless.json");
    let original = fs::read(&manifest).unwrap();
    fs::write(&manifest, br#"{"schema":1,"id":"diff"}"#).unwrap();
    assert_eq!(c.call(save.clone())["error"]["code"], "project_changed");
    fs::write(manifest, original).unwrap();
    let saved = c.call(save.clone());
    assert_eq!(saved["ok"], true, "{saved}");
    let path = c.root.join(saved["data"]["file"].as_str().unwrap());
    let bytes = fs::read(&path).unwrap();
    assert_eq!(c.call(save)["error"]["code"], "save_conflict");
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn saved_scene_reopens_in_another_project_directory() {
    let mut c = Client::new("first-root");
    c.open();
    let created = c.create();
    let revision = &created["data"]["revision"];
    let saved=c.call(json!({"op":"scene.save","project_id":"demo","scene_id":"studio","expected_revision":revision}));
    let file = saved["data"]["file"].as_str().unwrap();
    let mut second = Client::new("moved-root");
    fs::copy(c.root.join(file), second.root.join(file)).unwrap();
    drop(c);
    second.open();
    for bad in ["../outside", "CON", "a/b"] {
        assert_eq!(
            second.call(json!({"op":"scene.load","project_id":"demo","snapshot":bad}))["ok"],
            false
        );
    }
    let load = json!({"op":"scene.load","project_id":"demo","snapshot":revision});
    let result = second.call(load.clone());
    assert_eq!(result["ok"], true, "{result}");
    assert_ne!(result["data"]["revision"], *revision);
    let before = second.call(json!({"op":"scene.state","project_id":"demo"}));
    assert_eq!(before["data"]["state"], created["data"]["state"]);
    assert_eq!(second.call(load)["ok"], false);
    assert_eq!(
        second.call(json!({"op":"scene.state","project_id":"demo"}))["data"],
        before["data"]
    );
}

#[test]
fn invalid_manifest() {
    let mut c = Client::new("manifest");
    for s in ["", r#"[1,"demo"]"#, "{\"schema\":1,\"id\":\"../\"}"] {
        if !s.is_empty() {
            fs::write(c.root.join("cryless.json"), s).unwrap();
        }
        assert_eq!(
            c.call(json!({"op":"project.open"}))["error"]["code"],
            "invalid_project"
        );
    }
}
#[test]
fn invalid_transform_is_atomic() {
    let mut c = Client::new("invalid");
    c.open();
    let mut v: Value = serde_json::from_str(include_str!("../examples/scenes/pair.json")).unwrap();
    v["state"]["objects"][0]["transform"]["scale"] = json!([0, 0, 0]);
    assert_eq!(
        c.call(json!({"op":"scene.create","project_id":"demo","state":v["state"]}))["ok"],
        false
    );
    assert_eq!(c.create()["ok"], true);
}
#[test]
fn diagnostics_contract() {
    let mut c = Client::new("diagnostics-contract");
    c.open();
    let cases: Vec<Value> = serde_json::from_str(include_str!("parity.json")).unwrap();
    for case in cases {
        let mut args = case["args"].clone();
        args["op"] = json!("diagnostics.list");
        let reply = c.call(args);
        assert_eq!(reply["ok"], case["ok"], "{case}");
        if case["ok"] == true {
            assert!(reply["data"]["events"].is_array());
        } else {
            for field in ["code", "cause", "action"] {
                assert!(reply["error"][field].is_string());
            }
        }
    }
}

#[test]
fn missing_scene_keeps_state() {
    let mut c = Client::new("missing");
    c.open();
    assert_eq!(c.create()["ok"], true);
    for i in 0..129 {
        assert_eq!(
            c.raw(&json!({"schema":1,"request_id":format!("q{i}"),"op":"run.start","project_id":"demo","scene_id":"absent"}).to_string())["error"]["code"],
            "scene_not_found"
        );
    }
    let v = c.call(json!({"op":"diagnostics.list","project_id":"demo"}));
    assert_eq!(v["data"]["events"].as_array().unwrap().len(), 128);
    assert_eq!(v["data"]["dropped"], 1);
    for (i, event) in v["data"]["events"].as_array().unwrap().iter().enumerate() {
        assert_eq!(event["request_id"], format!("q{}", i + 1));
        assert_eq!(event["op"], "run.start");
    }
    assert_eq!(c.create()["ok"], false);
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], false);
    assert_eq!(
        c.call(json!({"op":"diagnostics.list","project_id":"other"}))["ok"],
        false
    );
}
#[test]
fn closed_reader_exits() {
    let mut c = Client::new("disconnect");
    drop(c.child.stdout.take());
    writeln!(c.child.stdin.as_mut().unwrap(), "bad").unwrap();
    for _ in 0..200 {
        if let Some(status) = c.child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(1));
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("engine did not exit")
}
#[test]
fn reader_eof_is_successful() {
    let mut c = Client::new("eof");
    drop(c.child.stdin.take());
    assert!(c.child.wait().unwrap().success());
}
fn check_run_size(run: &Value, requested: (u64, u64)) {
    let width = run["width"].as_u64().filter(|v| *v > 0).unwrap();
    let height = run["height"].as_u64().filter(|v| *v > 0).unwrap();
    if std::env::var("CRYLESS_REQUIRE_EXACT_SIZE").as_deref() == Ok("1") {
        assert_eq!((width, height), requested);
    }
    if (width, height) == requested {
        assert!(run.get("requested_width").is_none());
        assert!(run.get("requested_height").is_none());
    } else {
        assert_eq!(
            (
                run["requested_width"].as_u64(),
                run["requested_height"].as_u64()
            ),
            (Some(requested.0), Some(requested.1))
        );
    }
}
#[test]
#[ignore]
fn live_session() {
    let mut c = Client::new("live");
    c.open();
    let scene = c.create()["data"]["state"]["id"].clone();
    let mut previous_id = Value::Null;
    for n in 1..=2 {
        let r = c.call(json!({"op":"run.start","project_id":"demo","scene_id":scene}));
        assert_eq!(r["ok"], true, "{r}");
        let id = &r["data"]["run_id"];
        assert!(id.as_str().unwrap().starts_with("run-"));
        assert_ne!(id, &previous_id);
        assert_eq!(r["data"]["status"], "running");
        assert!(r["data"]["frame"].as_u64().unwrap() > 0);
        if n == 2 {
            assert_eq!(
                c.call(json!({"op":"run.stop","run_id":previous_id}))["ok"],
                false
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        let a = c.call(json!({"op":"run.state","run_id":id}))["data"]["frame"]
            .as_u64()
            .unwrap();
        assert!(a > 1);
        let summary = c.call(json!({"op":"run.state","run_id":id,"summary":true}));
        assert_eq!(summary["ok"], true, "{summary}");
        let data = &summary["data"];
        assert_eq!(&data["run_id"], id);
        assert_eq!(data["status"], "running");
        assert_eq!(data["scene_id"], scene);
        assert_eq!(data["assets"], json!([]));
        assert!(data.get("state").is_none());
        assert!(data["frame"].as_u64().unwrap() >= a);
        if n == 1 {
            let dest = c.root.join("shots");
            fs::write(&dest, "keep").unwrap();
            let failure = c.call(json!({"op":"run.capture","run_id":id}));
            assert_eq!(failure["error"]["code"], "capture");
            assert_eq!(failure["error"]["stage"], "file");
            let event = last_event(&mut c, &failure);
            assert_eq!(&event["run_id"], id);
            assert!(
                !event
                    .to_string()
                    .contains(&format!("cle-{}", std::process::id()))
            );
            assert_eq!(fs::read_to_string(&dest).unwrap(), "keep");
            fs::remove_file(dest).unwrap();
        }
        let v = c.call(json!({"op":"run.capture","run_id":id}));
        assert_eq!(v["ok"], true, "{v}");
        let bytes = fs::read(
            c.root
                .join("shots")
                .join(v["data"]["path"].as_str().unwrap()),
        )
        .unwrap();
        let width = v["data"]["width"].as_u64().unwrap();
        let height = v["data"]["height"].as_u64().unwrap();
        assert!(width > 0 && height > 0);
        assert_eq!(
            (width, height),
            (
                r["data"]["width"].as_u64().unwrap(),
                r["data"]["height"].as_u64().unwrap()
            )
        );
        check_run_size(&r["data"], (768, 512));
        let header = format!("P6\n{width} {height}\n255\n");
        assert!(bytes.starts_with(header.as_bytes()));
        assert_eq!(bytes.len() as u64, header.len() as u64 + width * height * 3);
        assert!(
            bytes[header.len()..]
                .as_chunks::<3>()
                .0
                .iter()
                .any(|p| p[0] > 160 && p[2] < 100)
        );
        let b = v["data"]["frame"].as_u64().unwrap();
        assert!(b >= a);
        assert!(
            c.call(json!({"op":"run.state","run_id":id}))["data"]["frame"]
                .as_u64()
                .unwrap()
                >= b
        );
        if n == 1 {
            assert_eq!(c.call(json!({"op":"run.stop","run_id":id}))["ok"], true);
            previous_id = id.clone();
        }
    }
    drop(c.child.stdin.take());
    assert!(c.child.wait().unwrap().success());

    let mut replacement = Client::new("reconnect");
    replacement.open();
    assert_eq!(replacement.create()["ok"], true);
    let start = replacement.call(json!({"op":"run.start","project_id":"demo","scene_id":scene}));
    assert_eq!(start["ok"], true, "{start}");
    assert_ne!(start["data"]["run_id"], previous_id);
    let stale = replacement.call(json!({"op":"run.stop","run_id":previous_id}));
    assert_eq!(stale["error"]["code"], "run_not_found");
    assert_eq!(
        replacement.call(json!({"op":"run.state","run_id":start["data"]["run_id"]}))["ok"],
        true
    );
}

#[test]
fn line_limits_preserve_loaded_scene_and_correlation() {
    let mut c = Client::new("limits");
    c.open();
    let mut doc: Value =
        serde_json::from_str(include_str!("../examples/scenes/pyramids.json")).unwrap();
    let face = json!([[0.1, 0.2, 0.3], [1.1, 0.2, 0.3], [0.1, 1.2, 0.3]]);
    doc["state"]["meshes"][0]["triangles"] = json!(vec![face; 500]);
    let mut create = json!({"op":"scene.create","project_id":"demo","state":doc["state"]});
    let loaded = c.call(create.clone());
    assert_eq!(loaded["ok"], true);
    let assets = &loaded["data"]["assets"];
    let list = json!({"op":"asset.list","project_id":"demo"});
    for suffix in ["", "\r"] {
        for size in [65535, 65536, 65537, 131072] {
            let mut line =
                json!({"schema":1,"request_id":"q","op":"asset.list","project_id":"demo"})
                    .to_string();
            line.push_str(&" ".repeat(size - line.len()));
            line.push_str(suffix);
            let reply = c.raw(&line);
            if size > 65536 {
                assert_eq!(reply["error"]["code"], "input_limit");
                assert_eq!(reply["request_id"], Value::Null);
            } else {
                assert_eq!(reply["request_id"], "q");
                assert_eq!(reply["data"]["assets"], *assets);
            }
            let next = c.call(list.clone());
            assert_eq!(next["request_id"], "a");
            assert_eq!(next["data"]["assets"], *assets);
        }
    }
    create["state"] = loaded["data"]["state"].clone();
    assert!(json!({"schema":1,"request_id":"a","op":"scene.create","project_id":"demo","state":create["state"]}).to_string().len() <= 65536);
    let failure = c.call(create.clone());
    assert_eq!(failure["error"]["code"], "scene_exists");
    assert_eq!(failure["request_id"], "a");
    assert_eq!(
        c.call(json!({"op":"scene.release","project_id":"demo","scene_id":"twins","expected_revision":loaded["data"]["revision"]}))["ok"],
        true
    );
    let recreated = c.call(create);
    assert_eq!(recreated["data"]["state"], loaded["data"]["state"]);
    assert_ne!(recreated["data"]["revision"], loaded["data"]["revision"]);
}

#[test]
fn manifest_byte_limit_allows_retry() {
    for limit in [65536, 65535] {
        let mut c = Client::new("manifest-size");
        for size in [65537, limit] {
            let mut doc = r#"{"schema":1,"id":"demo"}"#.to_owned();
            doc.push_str(&" ".repeat(size - doc.len()));
            fs::write(c.root.join("cryless.json"), doc).unwrap();
            let reply = c.call(json!({"op":"project.open"}));
            assert_eq!(reply["request_id"], "a");
            if size > 65536 {
                assert_eq!(reply["error"]["code"], "invalid_project");
            } else {
                assert_eq!(reply["ok"], true);
            }
        }
    }
}

#[test]
fn ambiguous_fields_cannot_create_or_release_a_scene() {
    let mut c = Client::new("duplicates");
    c.open();
    let state = include_str!("../examples/scenes/pyramids.json");
    let state = serde_json::from_str::<Value>(state).unwrap()["state"].to_string();
    let invalid = state.replace(r#""id":"twins""#, r#""id":"first","id":"twins""#);
    let create = format!(
        r#"{{"schema":1,"request_id":"b","op":"scene.create","project_id":"demo","state":{invalid}}}"#
    );
    let reply = c.raw(&create);
    assert_eq!(reply["request_id"], "b");
    assert_eq!(reply["error"]["code"], "invalid_request");
    assert_eq!(c.raw(&create.replace(&invalid, &state))["ok"], true);
    for fields in [
        r#""op":"asset.list","op":"scene.release""#,
        r#""op":"scene.release","scene_id":"absent""#,
    ] {
        let reply = c.raw(&format!(
            r#"{{"schema":1,"request_id":"c",{fields},"project_id":"demo","scene_id":"twins"}}"#
        ));
        assert_eq!(reply["request_id"], "c");
        assert_eq!(reply["error"]["code"], "invalid_request");
    }
    let ambiguous=c.raw(r#"{"schema":1,"request_id":"a","request_id":"b","op":"scene.release","project_id":"demo","scene_id":"twins"}"#);
    assert_eq!(ambiguous["request_id"], Value::Null);
    assert_eq!(ambiguous["error"]["code"], "invalid_request");
    assert_eq!(
        c.call(json!({"op":"asset.list","project_id":"demo"}))["data"]["assets"][0]["references"],
        2
    );
}

fn last_event(c: &mut Client, reply: &Value) -> Value {
    let history = c.call(json!({"op":"diagnostics.list"}));
    let event = history["data"]["events"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(event["request_id"], reply["request_id"]);
    assert_eq!(event["op"], reply["op"]);
    assert_eq!(event["message"], reply["error"]["cause"]);
    for field in ["code", "stage", "action", "asset_id", "triangle_index"] {
        assert_eq!(event.get(field), reply["error"].get(field), "{field}");
    }
    event.clone()
}

#[test]
fn asset_diagnostics_and_summary_validation() {
    let mut c = Client::new("details");
    c.open();
    let mut request: Value =
        serde_json::from_str(include_str!("../examples/scenes/pyramids.json")).unwrap();
    request["op"] = json!("scene.create");
    request["project_id"] = json!("demo");
    request["request_id"] = json!("face");
    request["state"]["meshes"][0]["triangles"][2] = json!([[0, 0, 0], [0, 0, 0], [0, 0, 0]]);
    let failure = c.raw(&request.to_string());
    assert_eq!(failure["error"]["triangle_index"], 2);
    assert_eq!(failure["error"]["asset_id"], "pyramid");
    last_event(&mut c, &failure);
    request["request_id"] = json!("ref");
    request["state"]["meshes"] = json!([]);
    let missing = c.raw(&request.to_string());
    assert_eq!(missing["error"]["code"], "asset_not_found");
    assert_eq!(missing["error"]["asset_id"], "pyramid");
    last_event(&mut c, &missing);
    for (summary, expected) in [
        (json!(true), "run_not_found"),
        (json!(false), "run_not_found"),
        (json!("true"), "invalid_request"),
        (Value::Null, "invalid_request"),
    ] {
        assert_eq!(
            c.call(json!({"op":"run.state","run_id":"none","summary":summary}))["error"]["code"],
            expected
        );
    }
    assert_eq!(c.create()["ok"], true);
}

#[test]
fn stale_release_cannot_remove_replacement() {
    let mut c = Client::new("revision");
    c.open();
    let query = json!({"op":"scene.state","project_id":"demo"});
    let old = c.create()["data"].take();
    let id = &old["scene_id"];
    let mut release = json!({"op":"scene.release","project_id":"demo","scene_id":id});
    assert_eq!(
        c.call(release.clone())["error"]["code"],
        "revision_required"
    );
    assert!(old["revision"].is_string());
    release["expected_revision"] = old["revision"].clone();
    assert_eq!(c.call(release.clone())["ok"], true);
    assert_eq!(c.call(query.clone())["data"]["status"], "empty");
    let mut state = old["state"].clone();
    state["objects"] = json!([]);
    let new = c.call(json!({"op":"scene.create","project_id":"demo","state":state}));
    assert_ne!(new["data"]["revision"], old["revision"]);
    assert_eq!(
        c.call(release.clone())["error"]["code"],
        "revision_conflict"
    );
    let snapshot = c.call(query);
    assert_eq!(snapshot["data"]["state"], state);
    assert_eq!(snapshot["data"]["status"], "stopped");
    release["expected_revision"] = snapshot["data"]["revision"].clone();
    assert_eq!(c.call(release)["ok"], true);
}

#[test]
fn session_rejects_positional_records_and_identifies_bad_input() {
    let mut c = Client::new("schema");
    c.open();
    let missing = c.call(json!({"op":"run.start","project_id":"demo","scene_id":"absent"}));
    assert_eq!(missing["error"]["scene_id"], "absent");
    assert_eq!(last_event(&mut c, &missing)["scene_id"], "absent");
    let bad = c.call(
        json!({"op":"scene.create","project_id":"demo","state":["x",[[0,0,1],[0,0,0],40],[]]}),
    );
    assert_eq!(bad["error"]["code"], "invalid_request");
    let mut doc: Value =
        serde_json::from_str(include_str!("../examples/scenes/pyramids.json")).unwrap();
    for (text, reason) in [
        ("f32le:Oops".to_owned(), "incomplete_triangle"),
        (format!("f32le:{}", "?".repeat(48)), "invalid_base64"),
    ] {
        doc["state"]["meshes"][0]["triangles"] = json!(text);
        let reply = c.call(json!({"op":"scene.create","project_id":"demo","state":doc["state"]}));
        assert_eq!(reply["error"]["reason"], reason);
        assert_eq!(reply["error"]["asset_id"], "pyramid");
        assert_eq!(last_event(&mut c, &reply)["triangle_index"], 0);
    }
    assert_eq!(c.create()["ok"], true);
}

#[test]
fn stopped_edit_is_atomic_and_revision_checked() {
    let mut c = Client::new("edit");
    c.open();
    let before = c.create()["data"].clone();
    let inspect = json!({"op":"scene.state","project_id":"demo"});
    let mut edit = json!({"op":"scene.edit","project_id":"demo","scene_id":before["scene_id"],
        "expected_revision":before["revision"],"ops":[{"op":"transform","id":"left","transform":{"position":[1,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}},
        {"op":"add","object":{"id":"replacement","mesh":"missing","transform":
            {"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}}]});
    let failure = c.call(edit.clone());
    assert_eq!(failure["error"]["code"], "asset_not_found");
    assert_eq!(failure["error"]["operation_index"], 1);
    assert_eq!(c.call(inspect.clone())["data"], before);
    edit["ops"].as_array_mut().unwrap().pop();
    let after = c.call(edit.clone())["data"].clone();
    assert_eq!(after["changed"].as_array().unwrap().len(), 1);
    assert_eq!(after["changed"][0]["id"], "left");
    assert_eq!(
        after["changed"][0]["transform"],
        json!({"position":[1.0,0.0,0.0]})
    );
    assert_eq!(after["removed"], json!([]));
    assert_eq!(after.get("state"), None);
    assert_ne!(after["revision"], before["revision"]);
    assert_eq!(c.call(edit)["error"]["code"], "revision_conflict");
    let read =
        c.call(json!({"op":"scene.page","project_id":"demo","ids":["left"]}))["data"].clone();
    assert_eq!(read["objects"], after["changed"]);
    assert_eq!(read["revision"], after["revision"]);
    for (bad, code) in [
        (json!({"ids":["left","missing"]}), "not_found"),
        (json!({"ids":[]}), "invalid_request"),
        (json!({"ids":["left"],"offset":0}), "invalid_request"),
        (json!({"offset":0}), "invalid_request"),
    ] {
        let mut request = json!({"op":"scene.page","project_id":"demo"});
        request
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        let reply = c.call(request);
        assert_eq!(reply["ok"], false, "{reply}");
        if code == "not_found" {
            assert_eq!(reply["error"]["code"], code);
        }
    }
    let removed = c.call(
        json!({"op":"scene.edit","project_id":"demo","scene_id":after["scene_id"],
        "expected_revision":after["revision"],"ops":[{"op":"remove","id":"left"}]}),
    )["data"]
        .clone();
    assert_eq!(removed["changed"], json!([]));
    assert_eq!(removed["removed"], json!(["left"]));
    assert_eq!(c.call(inspect)["data"]["revision"], removed["revision"]);
}

#[test]
#[ignore = "requires a desktop and GPU adapter"]
fn commanded_game_validates_before_mutating_and_restarts() {
    let mut c = Client::new("commanded");
    c.open();
    let scene: Value =
        serde_json::from_str(include_str!("../examples/projects/reach/scene-room.json")).unwrap();
    let id = &scene["state"]["id"];
    assert_eq!(
        c.call(json!({"op":"scene.create","project_id":"demo","state":scene["state"]}))["ok"],
        true
    );
    let start = json!({"op":"run.start","project_id":"demo","scene_id":id,"control":"commanded"});
    let mut invalid = start.clone();
    invalid["height"] = json!(480);
    assert_eq!(c.call(invalid)["error"]["code"], "invalid_config");
    let mut custom = start.clone();
    custom["width"] = json!(641);
    custom["height"] = json!(480);
    let run = c.call(custom);
    assert_eq!(run["ok"], true, "{run}");
    let run_id = &run["data"]["run_id"];
    assert!(run_id.as_str().is_some_and(|id| !id.is_empty()));
    check_run_size(&run["data"], (641, 480));
    let query = json!({"op":"game.state","run_id":run_id});
    let initial = c.call(query.clone())["data"].clone();
    let mut step = json!({"op":"game.step","run_id":run_id,"round_id":initial["round_id"],
        "expected_step":0,"direction":"D","steps":108});
    for (field, bad, code) in [
        ("steps", json!(121), "invalid_steps"),
        ("direction", json!("up"), "invalid_request"),
        ("round_id", json!(2), "game_conflict"),
        ("run_id", json!("old"), "run_not_found"),
    ] {
        let mut command = step.clone();
        command[field] = bad;
        assert_eq!(c.call(command)["error"]["code"], code);
        assert_eq!(c.call(query.clone())["data"], initial);
    }
    let _ = c.call(step.clone()); // Simulate a lost mutation response.
    let recovered = c.call(query.clone())["data"].clone();
    assert_eq!(recovered["step"], 108);
    assert_eq!(c.call(step.clone())["error"]["code"], "game_conflict");
    step["expected_step"] = json!(108);
    step["direction"] = json!("W");
    step["steps"] = json!(52);
    assert_eq!(c.call(step.clone())["data"]["step"], 160);
    let answer = c.call(json!({"op":"game.action","run_id":run_id,
        "round_id":initial["round_id"],"expected_step":160,"action":"arrive","steps":1}));
    assert_eq!(answer["data"]["outcome"], "success", "{answer}");
    let won = c.call(query.clone())["data"].clone();
    step["expected_step"] = json!(161);
    assert_eq!(c.call(step.clone())["error"]["code"], "game_finished");
    let shot = c.call(json!({"op":"run.capture","run_id":run_id}));
    assert_eq!(shot["ok"], true, "{shot}");
    let width = run["data"]["width"].as_u64().unwrap();
    let height = run["data"]["height"].as_u64().unwrap();
    assert_eq!(
        (
            shot["data"]["width"].as_u64(),
            shot["data"]["height"].as_u64()
        ),
        (Some(width), Some(height))
    );
    let ppm = fs::read(
        c.root
            .join("shots")
            .join(shot["data"]["path"].as_str().unwrap()),
    )
    .unwrap();
    let header = format!("P6\n{width} {height}\n255\n");
    assert!(ppm.starts_with(header.as_bytes()));
    assert_eq!(ppm.len() as u64, header.len() as u64 + width * height * 3);
    assert_eq!(c.call(query.clone())["data"], won);
    let reset =
        json!({"op":"game.reset","run_id":run_id,"round_id":won["round_id"],"expected_step":161});
    let mut stale_reset = reset.clone();
    stale_reset["expected_step"] = json!(160);
    assert_eq!(c.call(stale_reset)["error"]["code"], "game_conflict");
    assert_eq!(c.call(query.clone())["data"], won);
    let reset_data = c.call(reset.clone())["data"].clone();
    assert_ne!(reset_data["round_id"], won["round_id"]);
    assert_eq!(reset_data["step"], 0);
    assert_eq!(reset_data["position_m"], initial["position_m"]);
    step["expected_step"] = json!(0);
    assert_eq!(c.call(step)["error"]["code"], "game_conflict");
    assert_eq!(c.call(reset)["error"]["code"], "game_conflict");
    assert_eq!(c.call(query.clone())["data"], reset_data);
    assert_eq!(c.call(json!({"op":"run.stop","run_id":run_id}))["ok"], true);
    let next = c.call(start);
    assert_eq!(next["ok"], true, "{next}");
    assert!(
        next["data"]["run_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert_ne!(next["data"]["run_id"], *run_id);
    check_run_size(&next["data"], (768, 512));
    assert_eq!(c.call(query)["error"]["code"], "run_not_found");
}
/// Declares one project cue, "step", in an otherwise empty demo project.
fn declare_step_cue(c: &Client) {
    fs::create_dir(c.root.join("assets")).unwrap();
    fs::write(
        c.root.join("assets/step.wav"),
        include_bytes!("../examples/projects/street/assets/step.wav"),
    )
    .unwrap();
    fs::write(
        c.root.join("cryless.json"),
        r#"{"schema":2,"id":"demo","assets":[{"id":"step","version":1,"path":"assets/step.wav"}],
        "audio_cues":{"step":{"asset":"step"}}}"#,
    )
    .unwrap();
}

#[test]
fn walk_ticks_are_independent_of_presentation() {
    let mut c = Client::new("walk");
    declare_step_cue(&c);
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    c.create();
    let undeclared = c.call(json!({"op":"run.start","project_id":"demo","scene_id":"studio","control":"commanded","walk":{"object":"left","speed_mm_s":3000,"step_cue":"absent"},"headless":true}));
    assert_eq!(undeclared["error"]["code"], "invalid_audio", "{undeclared}");
    let mut last = Value::Null;
    for batch in [1, 2, 60] {
        let start=c.call(json!({"op":"run.start","project_id":"demo","scene_id":"studio","control":"commanded","walk":{"object":"left","speed_mm_s":3000,"step_cue":(batch==60).then_some("step")},"headless":true}));
        assert_eq!(start["ok"], true, "{start}");
        let id = &start["data"]["run_id"];
        let mut step = json!({"op":"game.step","run_id":id,"round_id":1,"expected_step":0,"direction":"D","steps":batch});
        for i in (0..60).step_by(batch) {
            step["expected_step"] = json!(i);
            last = c.call(step.clone());
            assert_eq!(last["ok"], true, "{last}");
        }
        assert_eq!(last["data"]["xz"], json!([1.75, 0.0]));
        assert_eq!(last["data"]["game_id"], "studio");
        assert_eq!(last["data"]["status"], "playing");
        if batch != 60 {
            assert_eq!(last["data"]["audio"], json!([]));
        } else {
            assert_eq!(
                last["data"]["audio"],
                json!([{"id":"step","tick":30},{"id":"step","tick":60}])
            );
        }
        assert_eq!(c.call(step.clone())["error"]["code"], "game_conflict");
        assert_eq!(c.call(json!({"op":"run.capture","run_id":id}))["ok"], false);
        assert_eq!(
            c.call(json!({"op":"game.reset","run_id":id,"round_id":1,"expected_step":60}))["data"]
                ["xz"],
            json!([-1.25, 0.0])
        );
        step["expected_step"] = json!(0);
        assert_eq!(c.call(step)["error"]["code"], "game_conflict");
        c.call(json!({"op":"run.stop","run_id":id}));
    }
}

#[test]
fn progressive_scene_is_atomic_and_paged() {
    let mut c = Client::new("progressive");
    c.open();
    let mut state: Value = serde_json::from_str::<Value>(include_str!(
        "../examples/scenes/pair.json"
    ))
    .unwrap()["state"]
        .take();
    let obj = state["objects"][0].clone();
    let batch = |base: usize| {
        (base..base + 100)
            .map(|i| {
                let mut o = obj.clone();
                o["id"] = json!(format!("item{i}"));
                o
            })
            .collect::<Vec<_>>()
    };
    state["objects"] = json!(batch(0));
    let created = c.call(json!({"op":"scene.create","project_id":"demo","state":state}));
    assert_eq!(created["ok"], true, "{created}");
    let mut rev = created["data"]["revision"].clone();
    for b in 1..=21 {
        let r=c.call(json!({"op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":rev,"objects":batch(b*100)}));
        assert_eq!(r["ok"], true, "{r}");
        rev = r["data"]["revision"].clone();
    }
    let mut bad = batch(2200);
    bad[99]["id"] = json!("item2");
    let r=c.call(json!({"op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":rev,"objects":bad}));
    assert_eq!(r["error"]["code"], "invalid_id");
    let page=c.call(json!({"op":"scene.page","project_id":"demo","offset":2199,"limit":10,"expected_revision":rev}));
    assert_eq!(page["data"]["objects"][0]["id"], "item2199");
    assert_eq!(page["data"]["total"], 2200);
    let r=c.call(json!({"op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":rev,"objects":batch(2200)}));
    assert_eq!(r["data"]["objects"], 2300, "{r}");
    assert_eq!(c.call(json!({"op":"scene.page","project_id":"demo","offset":0,"limit":10,"expected_revision":rev}))["error"]["code"],"revision_conflict");
}

#[test]
fn security_scene_budgets_are_operator_owned_and_atomic() {
    for (name, env, n) in [
        ("tiny-faces", ("CRYLESS_TRIANGLES", "1200"), 100usize),
        ("tiny-memory", ("CRYLESS_SCENE_MIB", "1"), 2048usize),
    ] {
        let mut c = Client::configured(name, &[], &[env]);
        c.open();
        let mut rev = c.create()["data"]["revision"].clone();
        let state =
            serde_json::from_str::<Value>(include_str!("../examples/scenes/pair.json")).unwrap();
        let object = |i| {
            let mut o = state["state"]["objects"][0].clone();
            o["id"] = json!(format!("o{i}"));
            o
        };
        for i in (1..n).step_by(200) {
            let objects = (i..n.min(i + 200)).map(object).collect::<Vec<_>>();
            let response=c.call(json!({"op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":rev,"objects":objects}));
            assert_eq!(response["ok"], true, "{response}");
            rev = response["data"]["revision"].clone();
        }
        let fail=c.call(json!({"op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":rev,"objects":[object(n)]}));
        assert_eq!(fail["error"]["code"], "asset_limit", "{fail}");
        let page=c.call(json!({"op":"scene.page","project_id":"demo","expected_revision":rev,"offset":0,"limit":1}));
        assert_eq!(page["data"]["total"], n);
        let wrong=c.call(json!({"op":"scene.batch","project_id":"demo","scene_id":"studio","expected_revision":rev,"keep_objects":0,"max_bytes":9000}));
        assert_eq!(wrong["ok"], false);
    }
}

#[test]
fn glb_shared_nodes_use_scene_budget() {
    let mut c = Client::new("glb-shared-budget");
    fs::create_dir(c.root.join("assets")).unwrap();
    fs::write(
        c.root.join("cryless.json"),
        r#"{"schema":2,"id":"demo","assets":[{"id":"grid","path":"assets/grid.glb","version":1}]}"#,
    )
    .unwrap();
    let count = 2050;
    let doc = json!({
    "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":(0..count).collect::<Vec<_>>()}],
    "nodes":vec![json!({"mesh":0});count],
    "buffers":[{"byteLength":36}],"bufferViews":[{"buffer":0,"byteLength":36}],
    "accessors":[{"bufferView":0,"count":3,"type":"VEC3","componentType":5126,"min":[0,0,0],"max":[1,1,0]}],
    "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]
    });
    let mut header = serde_json::to_vec(&doc).unwrap();
    header.resize(header.len().next_multiple_of(4), b' ');
    let mut bytes = Vec::new();
    for n in [
        0x46546c67u32,
        2,
        28 + 36 + header.len() as u32,
        header.len() as u32,
        0x4e4f534a,
    ] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend(header);
    bytes.extend(36u32.to_le_bytes());
    bytes.extend(0x004e4942u32.to_le_bytes());
    for f in [0f32, 0., 0., 1., 0., 0., 0., 1., 0.] {
        bytes.extend(f.to_le_bytes());
    }
    fs::write(c.root.join("assets/grid.glb"), bytes).unwrap();
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let r = c.call(json!({"op":"scene.import","project_id":"demo","asset_id":"grid"}));
    assert_eq!(r["data"]["object_count"], count, "{r}");
    assert_eq!(r["data"]["model"]["triangles_unique"], 1);
    assert_eq!(r["data"]["model"]["triangles_instanced"], count);
}

#[test]
fn declared_actions_are_transactional_and_resettable() {
    for role in ["author", "player", "evaluator"] {
        let mut c = Client::with_options(&format!("actions-{role}"), &["--role", role]);
        for file in ["cryless.json", "scene-room.json"] {
            fs::copy(
                PathBuf::from("examples/projects/switches").join(file),
                c.root.join(file),
            )
            .unwrap();
        }
        assert_eq!(
            c.call(json!({"op":"project.open"}))["data"]["scenes"],
            json!(["room"])
        );
        assert_eq!(
            c.call(json!({"op":"project.capabilities","project_id":"switches"}))["data"]["actions"],
            json!(["open", "select", "wait"])
        );
        let r=c.call(json!({"op":"run.start","project_id":"switches","scene_id":"room","headless":true,"control":"commanded"}));
        let id = &r["data"]["run_id"];
        let action = |name: &str, step: u64| json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":step,"action":name,"steps":1});
        assert_eq!(c.call(action("open", 0))["error"]["code"], "action_blocked");
        assert_eq!(
            c.call(action("unknown", 0))["error"]["code"],
            "unknown_action"
        );
        assert_eq!(
            c.call(action("select", 0))["data"]["signals"],
            json!(["pad"])
        );
        assert_eq!(
            c.call(action("select", 0))["error"]["code"],
            "game_conflict"
        );
        let opened = c.call(action("open", 1));
        assert_eq!(opened["data"]["outcome"], "success");
        assert_eq!(
            opened["data"]["audio"],
            json!([{"id":"gate-release","tick":2}])
        );
        assert_eq!(
            c.call(json!({"op":"game.reset","run_id":id,"round_id":1,"expected_step":2}))["data"]["signals"],
            json!([])
        );
        assert_eq!(
            c.call(action("select", 0))["error"]["code"],
            "game_conflict"
        );
    }
}

#[test]
fn entity_colliders_are_headless_portable_and_role_independent() {
    let mut expected = None;
    for role in ["author", "player", "evaluator"] {
        for batch in [1, 2, 60] {
            let mut c =
                Client::with_options(&format!("colliders-{role}-{batch}"), &["--role", role]);
            for file in ["cryless.json", "scene-room.json"] {
                fs::copy(
                    PathBuf::from("examples/projects/kinematic").join(file),
                    c.root.join(file),
                )
                .unwrap();
            }
            assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
            let author =
                c.call(json!({"op":"scene.state","project_id":"kinematic"}))["data"]["state"]
                    .clone();
            assert!(author.is_object());
            assert_eq!(
                c.call(json!({"op":"project.capabilities","project_id":"kinematic"}))["data"]["input"],
                "game.step"
            );
            let run=c.call(json!({"op":"run.start","project_id":"kinematic","scene_id":"room","headless":true,"control":"commanded"}));
            assert_eq!(run["ok"], true, "{run}");
            let id = &run["data"]["run_id"];
            let invalid=c.call(json!({"op":"game.step","run_id":id,"round_id":1,"expected_step":0,"direction":"D","steps":0}));
            assert_eq!(invalid["error"]["code"], "invalid_steps");
            for tick in (0..60).step_by(batch) {
                assert_eq!(c.call(json!({"op":"game.step","run_id":id,"round_id":1,"expected_step":tick,"direction":"D","steps":batch}))["ok"],true);
            }
            let data = c.call(json!({"op":"game.state","run_id":id}));
            assert_eq!(data["data"]["step"], 60);
            assert_eq!(data["data"]["game_id"], "room");
            assert_eq!(data["data"]["status"], "playing");
            let position = &data["data"]["position_m"];
            assert!((position[0].as_f64().unwrap() - 0.649).abs() < 0.002);
            if let Some(previous) = &expected {
                assert_eq!(position, previous);
            } else {
                expected = Some(position.clone());
            }
            assert_eq!(
                c.call(json!({"op":"scene.state","project_id":"kinematic"}))["data"]["state"],
                author
            );
            assert_eq!(
                c.call(json!({"op":"game.reset","run_id":id,"round_id":1,"expected_step":60}))["data"]
                    ["position_m"],
                json!([0., 0., 0.])
            );
            c.call(json!({"op":"run.stop","run_id":id}));
            assert_eq!(c.call(json!({"op":"game.step","run_id":id,"round_id":2,"expected_step":0,"direction":"D","steps":1}))["error"]["code"],"run_not_found");
        }
    }
}

#[test]
fn invalid_collider_transform_does_not_replace_author_scene() {
    let mut c = Client::new("collider-atomic");
    for file in ["cryless.json", "scene-room.json"] {
        fs::copy(
            PathBuf::from("examples/projects/kinematic").join(file),
            c.root.join(file),
        )
        .unwrap();
    }
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let previous = c.call(json!({"op":"scene.state","project_id":"kinematic"}));
    let result=c.call(json!({"op":"scene.edit","project_id":"kinematic","scene_id":"room","expected_revision":previous["data"]["revision"],"ops":[{"op":"transform","id":"actor","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,2,1]}}]}));
    assert_eq!(result["error"]["code"], "invalid_physics");
    assert_eq!(
        previous,
        c.call(json!({"op":"scene.state","project_id":"kinematic"}))
    );
}

#[test]
fn autonomous_example_still_accepts_commanded_control() {
    let mut c = Client::new("walk-commanded");
    fs::create_dir(c.root.join("assets")).unwrap();
    for file in ["cryless.json", "scene-stage.json", "assets/triangles.glb"] {
        fs::copy(
            PathBuf::from("examples/projects/werewolf-walk").join(file),
            c.root.join(file),
        )
        .unwrap();
    }
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run = c.call(json!({"op":"run.start","project_id":"werewolf-walk","scene_id":"stage","headless":true,"control":"commanded"}));
    assert_eq!(run["ok"], true, "{run}");
    let id = &run["data"]["run_id"];
    // The clock only moves when the client asks for it.
    assert_eq!(
        c.call(json!({"op":"game.state","run_id":id}))["data"]["step"],
        0
    );
    for (expected, step) in [(0, 120), (120, 240), (240, 300)] {
        let reply = c.call(json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":expected,"action":"wait","steps":120}));
        assert_eq!(reply["data"]["step"], step, "{reply}");
    }
    let state = c.call(json!({"op":"game.state","run_id":id}));
    assert_eq!(state["data"]["outcome"], "duration");
}

#[test]
fn the_timeline_replays_the_same_shots_in_another_process() {
    let mut expected = None;
    // Each client is its own process; only the batch size differs.
    for batch in [1, 30] {
        let mut c = Client::new(&format!("timeline-{batch}"));
        fs::create_dir(c.root.join("assets")).unwrap();
        for file in ["cryless.json", "scene-stage.json", "assets/triangles.glb"] {
            fs::copy(
                PathBuf::from("examples/projects/werewolf-walk").join(file),
                c.root.join(file),
            )
            .unwrap();
        }
        assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
        let run = c.call(json!({"op":"run.start","project_id":"werewolf-walk","scene_id":"stage","headless":true,"control":"commanded"}));
        assert_eq!(run["ok"], true, "{run}");
        let id = &run["data"]["run_id"];
        let mut step = 0;
        let mut cameras = vec![];
        for stop in [30, 75, 120, 150, 210, 300] {
            while step < stop {
                let steps = batch.min(stop - step);
                let reply = c.call(json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":step,"action":"wait","steps":steps}));
                assert_eq!(reply["ok"], true, "{reply}");
                step += steps;
            }
            cameras.push(c.call(json!({"op":"game.state","run_id":id}))["data"]["camera"].clone());
        }
        assert_eq!(cameras[0]["position"], json!([0.0, 0.5, 6.0]));
        assert_eq!(cameras[1]["position"], json!([2.5, 2.0, 5.0]), "half way");
        assert_eq!(cameras[2]["position"], json!([5.0, 3.5, 4.0]));
        assert_eq!(cameras[3]["target"][0], -1.5);
        assert_eq!(cameras[4]["position"][0], 0.0);
        assert_eq!(cameras[5]["position"], json!([0.0, 0.5, 6.0]));
        let mut marks = vec![];
        let mut cursor = json!({"generation":1,"seq":0});
        loop {
            let page = c.call(json!({"op":"game.events","run_id":id,"cursor":cursor,"limit":128}));
            let events = page["data"]["events"].as_array().unwrap();
            marks.extend(
                events
                    .iter()
                    .filter(|e| e["kind"] == "timeline_action")
                    .map(|e| json!([e["tick"], e["payload"]["action"]])),
            );
            cursor = page["data"]["next"].clone();
            if events.len() < 128 {
                break;
            }
        }
        assert_eq!(
            marks,
            [
                json!([30, "high_side"]),
                json!([150, "close_left"]),
                json!([180, "close_right"]),
                json!([270, "wide"])
            ]
        );
        match &expected {
            None => expected = Some(cameras),
            Some(first) => assert_eq!(first, &cameras),
        }
    }
}

#[test]
fn actions_physics_triggers_and_timer_share_one_schedule() {
    let mut expected_history = None;
    for batch in [1, 2, 60] {
        let mut c = Client::new(&format!("systems-{batch}"));
        fs::create_dir(c.root.join("assets")).unwrap();
        for file in [
            "cryless.json",
            "scene-room.json",
            "assets/actor.glb",
            "assets/click.wav",
            "assets/finish.wav",
        ] {
            fs::copy(
                PathBuf::from("examples/projects/systems").join(file),
                c.root.join(file),
            )
            .unwrap();
        }
        assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
        let caps = c.call(json!({"op":"project.capabilities","project_id":"systems"}));
        assert_eq!(caps["data"]["inputs"], json!(["game.action", "game.step"]));
        let authored =
            c.call(json!({"op":"scene.state","project_id":"systems"}))["data"]["state"].clone();
        let run=c.call(json!({"op":"run.start","project_id":"systems","scene_id":"room","headless":true,"control":"commanded"}));
        assert_eq!(run["ok"], true, "{run}");
        let id = &run["data"]["run_id"];
        let query = json!({"op":"game.events","run_id":id,"limit":128});
        assert_eq!(c.call(json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":0,"action":"interact","steps":60}))["error"]["code"],"action_blocked");
        assert_eq!(c.call(query.clone())["data"]["events"], json!([]));
        for tick in (0..60).step_by(batch) {
            assert_eq!(c.call(json!({"op":"game.step","run_id":id,"round_id":1,"expected_step":tick,"direction":"D","steps":batch}))["ok"],true);
        }
        assert_eq!(
            c.call(json!({"op":"game.state","run_id":id}))["data"]["signals"],
            json!(["entered"])
        );
        let action = json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":60,"action":"interact","steps":60});
        let result = c.call(action.clone());
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["data"]["step"], 120);
        assert_eq!(result["data"]["outcome"], "duration");
        assert_eq!(result["data"]["materials"]["visual-only"], "active");
        assert_eq!(c.call(action)["error"]["code"], "game_conflict");
        let mut records = vec![];
        let mut cursor = json!({"generation":1,"seq":0});
        loop {
            let page = c.call(json!({"op":"game.events","run_id":id,"cursor":cursor,"limit":128}));
            assert_eq!(page["ok"], true);
            assert_eq!(page["data"]["dropped"], 0);
            let events = page["data"]["events"].as_array().unwrap();
            records.extend(events.iter().cloned());
            cursor = page["data"]["next"].clone();
            if events.len() < 128 {
                break;
            }
        }
        assert_eq!(
            records
                .iter()
                .filter(|e| e["kind"] == "input_action")
                .count(),
            1
        );
        assert_eq!(
            records
                .iter()
                .filter(|e| e["kind"] == "presentation_cue")
                .count(),
            1
        );
        let enter = records
            .iter()
            .position(|e| e["kind"] == "physics" && e["payload"]["kind"] == "sensor_enter")
            .unwrap();
        let signal = records.iter().position(|e| e["kind"] == "signal").unwrap();
        assert!(enter < signal);
        assert_eq!(
            records
                .iter()
                .find(|e| e["kind"] == "input_action")
                .unwrap()["tick"],
            61
        );
        if let Some(expected) = &expected_history {
            assert_eq!(&records, expected);
        } else {
            expected_history = Some(records);
        }
        assert_eq!(
            c.call(json!({"op":"scene.state","project_id":"systems"}))["data"]["state"],
            authored
        );
        let reset = c.call(json!({"op":"game.reset","run_id":id,"round_id":1,"expected_step":120}));
        assert_eq!(
            reset["data"],
            c.call(json!({"op":"game.state","run_id":id}))["data"]
        );
        assert_eq!(reset["data"]["signals"], json!([]));
        assert_eq!(reset["data"]["position_m"], json!([0., 0., 0.]));
        assert_eq!(c.call(query)["data"]["events"], json!([]));
    }
}

#[test]
fn logical_history_recovers_lost_action_and_rejects_stale_cursors() {
    let mut c = Client::new("event-actions");
    for file in ["cryless.json", "scene-room.json"] {
        fs::copy(
            PathBuf::from("examples/projects/switches").join(file),
            c.root.join(file),
        )
        .unwrap();
    }
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run=c.call(json!({"op":"run.start","project_id":"switches","scene_id":"room","control":"commanded","headless":true}));
    let id = &run["data"]["run_id"];
    let query = json!({"op":"game.events","run_id":id,"limit":128});
    assert_eq!(c.call(query.clone())["data"]["events"], json!([]));
    let blocked = json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":0,"action":"open","steps":60});
    assert_eq!(c.call(blocked)["error"]["code"], "action_blocked");
    assert_eq!(c.call(query.clone())["data"]["events"], json!([]));
    let action = json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":0,"action":"select","steps":60});
    // Discard the mutation reply as if it were lost.
    assert_eq!(c.call(action.clone())["ok"], true);
    let page = c.call(query.clone());
    assert_eq!(page["data"]["events"].as_array().unwrap().len(), 2);
    assert_eq!(page["data"]["events"][0]["kind"], "input_action");
    assert_eq!(page["data"]["events"][1]["kind"], "signal");
    assert_eq!(page["data"]["events"][0]["tick"], 1);
    assert_eq!(page, c.call(query.clone()));
    assert_eq!(c.call(action)["error"]["code"], "game_conflict");
    assert_eq!(page, c.call(query.clone()));
    let cursor = &page["data"]["next"];
    assert_eq!(
        c.call(json!({"op":"game.state","run_id":id}))["data"]["event_cursor"],
        *cursor
    );
    for invalid in [
        json!(null),
        json!([1, 2]),
        json!({"generation":1,"seq":0,"extra":true}),
        json!({"generation":1,"seq":0,"run_id":null}),
    ] {
        assert_eq!(
            c.call(json!({"op":"game.events","run_id":id,"limit":1,"cursor":invalid}))["ok"],
            false
        );
    }
    assert_eq!(
        c.call(
            json!({"op":"game.events","run_id":id,"limit":1,"cursor":{"generation":1,"seq":99}})
        )["error"]["code"],
        "event_cursor"
    );
    let reset = c.call(json!({"op":"game.reset","run_id":id,"round_id":1,"expected_step":60}));
    assert_eq!(reset["ok"], true);
    assert_eq!(
        reset["data"],
        c.call(json!({"op":"game.state","run_id":id}))["data"]
    );
    let stale = c.call(json!({"op":"game.events","run_id":id,"limit":1,"cursor":cursor}));
    assert_eq!(stale["error"]["code"], "event_generation");
    assert_eq!(stale["error"]["reset"], true);
    assert_eq!(c.call(query)["data"]["events"], json!([]));
    assert_eq!(cursor["run_id"], *id);
    assert!(
        c.call(json!({"op":"run.stop","run_id":id}))["ok"]
            .as_bool()
            .unwrap()
    );
    let another = c.call(json!({"op":"run.start","project_id":"switches","scene_id":"room","control":"commanded","headless":true}));
    let new_id = &another["data"]["run_id"];
    assert_ne!(new_id, id);
    let fresh = json!({"op":"game.action","run_id":new_id,"round_id":1,"expected_step":0,"action":"select","steps":60});
    assert_eq!(c.call(fresh)["ok"], true);
    let query = json!({"op":"game.events","run_id":new_id,"limit":1,"cursor":cursor});
    assert_eq!(c.call(query)["error"]["code"], "event_run");
    let page = c.call(json!({"op":"game.events","run_id":new_id,"limit":128}));
    assert_eq!(page["data"]["events"].as_array().unwrap().len(), 2);
    assert_eq!(page["data"]["next"]["run_id"], *new_id);
}

#[test]
fn walk_history_order_is_independent_of_chunking() {
    let mut expected = None;
    for batch in [1, 2, 60] {
        let mut c = Client::new(&format!("event-walk-{batch}"));
        declare_step_cue(&c);
        assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
        c.create();
        let run=c.call(json!({"op":"run.start","project_id":"demo","scene_id":"studio","control":"commanded","walk":{"object":"left","speed_mm_s":3000,"step_cue":"step"},"headless":true}));
        let id = &run["data"]["run_id"];
        for tick in (0..60).step_by(batch) {
            assert_eq!(c.call(json!({"op":"game.step","run_id":id,"round_id":1,"expected_step":tick,"direction":"D","steps":batch}))["ok"],true);
        }
        let page = c.call(json!({"op":"game.events","run_id":id,"limit":128}));
        assert_eq!(page["ok"], true, "{page}");
        let records = page["data"]["events"].clone();
        assert_eq!(records.as_array().unwrap().len(), 62);
        if let Some(previous) = &expected {
            assert_eq!(&records, previous);
        } else {
            expected = Some(records);
        }
    }
}

#[test]
fn delayed_event_reader_observes_overflow_and_queries_do_not_mutate() {
    let mut c = Client::new("event-overflow");
    c.open();
    c.create();
    let run=c.call(json!({"op":"run.start","project_id":"demo","scene_id":"studio","control":"commanded","walk":{"object":"left","speed_mm_s":3000},"headless":true}));
    let id = &run["data"]["run_id"];
    for tick in (0..1200).step_by(120) {
        assert_eq!(c.call(json!({"op":"game.step","run_id":id,"round_id":1,"expected_step":tick,"direction":"D","steps":120}))["ok"],true);
    }
    let query =
        json!({"op":"game.events","run_id":id,"cursor":{"generation":1,"seq":0},"limit":128});
    let page = c.call(query.clone());
    assert_eq!(page["data"]["earliest"]["seq"], 176);
    assert_eq!(page["data"]["dropped"], 176);
    assert_eq!(page["data"]["events"].as_array().unwrap().len(), 128);
    let state = c.call(json!({"op":"game.state","run_id":id}));
    assert_eq!(
        c.call(json!({"op":"game.events","run_id":id,"limit":129}))["error"]["code"],
        "invalid_event_limit"
    );
    assert_eq!(c.call(query), page);
    assert_eq!(c.call(json!({"op":"game.state","run_id":id})), state);
    assert_eq!(c.call(json!({"op":"run.stop","run_id":id}))["ok"], true);
    assert_eq!(
        c.call(json!({"op":"game.events","run_id":id,"limit":1}))["error"]["code"],
        "run_not_found"
    );
}

#[test]
fn a_saved_snapshot_can_be_the_startup_scene() {
    let source = PathBuf::from("examples/projects/switches");
    let mut author = Client::new("startup-author");
    for file in ["cryless.json", "scene-room.json"] {
        fs::copy(source.join(file), author.root.join(file)).unwrap();
    }
    assert_eq!(author.call(json!({"op":"project.open"}))["ok"], true);
    let state = author.call(json!({"op":"scene.state","project_id":"switches"}));
    let saved = author.call(json!({"op":"scene.save","project_id":"switches","scene_id":"room","expected_revision":state["data"]["revision"]}));
    let file = saved["data"]["file"].as_str().unwrap().to_owned();
    let name = &file["scene-".len()..file.len() - ".json".len()];

    let mut reader = Client::new("startup-reader");
    fs::copy(author.root.join(&file), reader.root.join(&file)).unwrap();
    let manifest = |snapshot: &str| {
        // A walk controller follows the startup scene, whatever its file is called.
        json!({"schema":2,"id":"switches","assets":[],"startup":{"snapshot":snapshot}}).to_string()
    };
    fs::write(reader.root.join("cryless.json"), manifest("absent")).unwrap();
    let failed = reader.call(json!({"op":"project.open"}));
    assert_eq!(failed["error"]["file"], "scene-absent.json", "{failed}");
    fs::write(reader.root.join("cryless.json"), manifest(name)).unwrap();
    let opened = reader.call(json!({"op":"project.open"}));
    assert_eq!(opened["data"]["scenes"], json!(["room"]), "{opened}");
}

#[test]
fn a_walk_controller_follows_a_renamed_startup_snapshot() {
    let mut c = Client::new("startup-walk");
    let scene = json!({"schema":2,"project_id":"walker","state":{
        "id":"room",
        "camera":{"position":[3,3,6],"target":[0,0,0],"fov_y_degrees":40},
        "objects":[{"id":"actor","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}]
    }});
    fs::write(c.root.join("scene-copy.json"), scene.to_string()).unwrap();
    let manifest = json!({"schema":2,"id":"walker","assets":[],
        "startup":{"snapshot":"copy","walk":{"object":"actor","speed_mm_s":1000}}});
    fs::write(c.root.join("cryless.json"), manifest.to_string()).unwrap();
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run = c.call(json!({"op":"run.start","project_id":"walker","scene_id":"room","headless":true,"control":"commanded"}));
    assert_eq!(run["ok"], true, "{run}");
    let step = c.call(json!({"op":"game.step","run_id":run["data"]["run_id"],"round_id":1,"expected_step":0,"direction":"D","steps":60}));
    assert_eq!(step["ok"], true, "{step}");
}

fn texts_client(name: &str, options: &[&str]) -> Client {
    let client = Client::with_options(name, options);
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/projects/texts");
    for path in ["cryless.json", "scene-room.json"] {
        fs::copy(project.join(path), client.root.join(path)).unwrap();
    }
    client
}

#[test]
fn a_line_the_font_cannot_draw_names_its_field() {
    let mut c = texts_client("texts-invalid", &[]);
    let path = c.root.join("scene-room.json");
    let mut scene: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for text in ["fim 🎉".to_owned(), "a".repeat(65)] {
        scene["state"]["program"]["texts"][1]["text"] = json!(text);
        fs::write(&path, serde_json::to_vec(&scene).unwrap()).unwrap();
        let reply = c.call(json!({"op":"project.open"}));
        assert_eq!(reply["error"]["code"], "invalid_text", "{reply}");
        assert_eq!(reply["error"]["field"], "state.program.texts[1].text");
        assert_eq!(reply["error"]["file"], "scene-room.json");
    }
}

#[test]
#[ignore = "needs a display and a Vulkan adapter"]
fn commanded_game_captures_declared_text() {
    let mut c = texts_client(
        "texts-window",
        &["--backend", "vulkan", "--role", "evaluator"],
    );
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run = c.call(
        json!({"op":"run.start","project_id":"texts","scene_id":"room","control":"commanded"}),
    );
    assert_eq!(run["ok"], true, "{run}");
    let id = run["data"]["run_id"].clone();
    let count = |c: &mut Client, color: [u8; 3]| {
        let shot = c.call(json!({"op":"run.capture","run_id":id}));
        let data = &shot["data"];
        let path = data["capture"]["path"].as_str().or(data["path"].as_str());
        let ppm = fs::read(c.root.join("shots").join(path.expect("capture path"))).unwrap();
        let header = format!("P6\n{} {}\n255\n", data["width"], data["height"]).len();
        ppm[header..]
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|&&pixel| pixel == color)
            .count()
    };
    let (white, red) = ([255, 255, 255], [240, 90, 80]);
    assert!(count(&mut c, white) > 100, "the first frame has no text");
    assert_eq!(count(&mut c, red), 0);
    let reply = c.call(json!({"op":"game.action","run_id":id,"round_id":1,"expected_step":0,"action":"quit","steps":1}));
    assert_eq!(reply["ok"], true, "{reply}");
    assert!(count(&mut c, red) > 500, "the failure screen is missing");
}

/// The whole `reach` round, judged by text alone: no window and no capture.
#[test]
fn reach_is_played_and_observed_without_a_capture() {
    let mut c = Client::new("reach-text");
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/projects/reach");
    for name in ["cryless.json", "scene-room.json"] {
        fs::copy(project.join(name), c.root.join(name)).unwrap();
    }
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let run = c.call(
        json!({"op":"run.start","project_id":"reach","scene_id":"room",
        "control":"commanded","headless":true}),
    );
    let run = run["data"]["run_id"].as_str().unwrap().to_owned();

    fn object<'a>(data: &'a Value, id: &str) -> &'a Value {
        let found = data["objects"].as_array().unwrap().iter();
        found.clone().find(|o| o["id"] == id).unwrap()
    }
    let describe = |c: &mut Client, changes: bool| {
        c.call(json!({"op":"run.describe","run_id":run,"changes":changes}))["data"].clone()
    };
    let state = |c: &mut Client| c.call(json!({"op":"game.state","run_id":run}))["data"].clone();
    let lines = |data: &Value| -> Vec<String> {
        data["texts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["text"].as_str().unwrap().to_owned())
            .collect()
    };
    let step = |c: &mut Client, direction: &str, steps: u32| {
        let now = state(c);
        let reply = c.call(
            json!({"op":"game.step","run_id":run,"round_id":now["round_id"],
            "expected_step":now["step"],"direction":direction,"steps":steps}),
        );
        assert_eq!(reply["ok"], true, "{reply}");
    };
    let act = |c: &mut Client| {
        let now = state(c);
        let reply = c.call(
            json!({"op":"game.action","run_id":run,"round_id":now["round_id"],
            "expected_step":now["step"],"action":"arrive","steps":1}),
        );
        assert_eq!(reply["ok"], true, "{reply}");
    };

    let start = describe(&mut c, false);
    assert_eq!(start["frame_size"], json!([768, 512]));
    assert_eq!(start["warnings"], json!([]), "{start}");
    assert_eq!(object(&start, "actor")["view"], "inside");
    assert_eq!(object(&start, "goal")["color"], json!([245, 190, 50]));
    assert!(lines(&start)[0].starts_with("Leve a caixa"), "{start}");
    assert_eq!(state(&mut c)["texts"], start["texts"]);

    // Walk: only the actor changes, to the right and then up.
    describe(&mut c, true);
    step(&mut c, "D", 108);
    let walked = describe(&mut c, true);
    assert_eq!(walked["total"], 1, "{walked}");
    let x = |o: &Value| o["rect"][0].as_i64().unwrap();
    let y = |o: &Value| o["rect"][1].as_i64().unwrap();
    assert!(x(object(&walked, "actor")) > x(object(&start, "actor")) + 100);
    step(&mut c, "W", 52);
    let arrived = describe(&mut c, false);
    assert!(y(object(&arrived, "actor")) < y(object(&walked, "actor")) - 20);
    assert!(
        lines(&arrived).contains(&"Chegou! Aperte E.".into()),
        "{arrived}"
    );

    // Win.
    act(&mut c);
    let won = describe(&mut c, false);
    assert_eq!(object(&won, "goal")["color"], json!([60, 220, 120]));
    assert_eq!(
        lines(&won),
        ["VOCÊ VENCEU!", "Aperte R para jogar de novo."]
    );
    // The headline is one character too wide for its declared size.
    assert_eq!(
        won["warnings"],
        json!([{"code":"text_shrunk","text":"VOCÊ VENCEU!"}])
    );
    assert_eq!(state(&mut c)["outcome"], "success");

    // Restart shows the start again.
    let reset = |c: &mut Client| {
        let now = state(c);
        let reply = c.call(
            json!({"op":"game.reset","run_id":run,"round_id":now["round_id"],
            "expected_step":now["step"]}),
        );
        assert_eq!(reply["ok"], true, "{reply}");
    };
    reset(&mut c);
    // Progress is the one thing a restart keeps: the start, plus the saved line.
    let mut again = describe(&mut c, false);
    assert_eq!(lines(&again)[0], "Você já chegou lá antes.");
    let restarted = again.clone();
    again["texts"].as_array_mut().unwrap().remove(0);
    assert_eq!(again, start);

    // Lose by waiting out the clock, then restart again.
    for _ in 0..5 {
        step(&mut c, "neutral", 120);
    }
    let lost = describe(&mut c, false);
    assert_eq!(
        lines(&lost),
        ["O TEMPO ACABOU", "Aperte R para jogar de novo."]
    );
    assert_eq!(state(&mut c)["outcome"], "failure");
    reset(&mut c);
    assert_eq!(describe(&mut c, false), restarted);

    let refused = c.call(json!({"op":"run.describe","run_id":run,"limit":0}));
    assert_eq!(refused["error"]["code"], "invalid_limit");
    let unknown = c.call(json!({"op":"run.describe","run_id":"other"}));
    assert_eq!(unknown["error"]["code"], "run_not_found");
}

#[test]
fn finishing_a_level_starts_the_next_and_replays() {
    let mut c = Client::new("levels");
    let scene = |id: &str, actions: Value| {
        json!({"schema":2,"project_id":"demo","state":{
            "id":id,"camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
            "objects":[{"id":id}],"program":{"actions":actions}}})
    };
    let write = |c: &Client, name: &str, value: &Value| {
        fs::write(c.root.join(name), value.to_string()).unwrap();
    };
    write(
        &c,
        "cryless.json",
        &json!({"schema":2,"id":"demo","startup":{"snapshot":"one"}}),
    );
    write(
        &c,
        "scene-one.json",
        &scene("one", json!({"go":{"scene":"two"}})),
    );
    let refused = c.call(json!({"op":"project.open"}));
    assert_eq!(refused["ok"], false, "{refused}");
    assert_eq!(refused["error"]["file"], "scene-one.json", "{refused}");
    assert_eq!(refused["error"]["cause"], "scene-two.json is missing");
    write(
        &c,
        "scene-two.json",
        &scene("two", json!({"win":{"outcome":"success"}})),
    );
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);

    let play = |c: &mut Client| {
        let start = c.call(
            json!({"op":"run.start","project_id":"demo","scene_id":"one",
            "control":"commanded","headless":true}),
        );
        let run = start["data"]["run_id"].clone();
        let next = c.call(json!({"op":"game.action","run_id":run,"round_id":1,
            "expected_step":0,"action":"go","steps":30}));
        let data = &next["data"];
        assert_eq!(data["game_id"], "two", "{next}");
        assert_eq!((&data["step"], &data["round_id"]), (&json!(0), &json!(2)));
        assert_eq!(data["applied_steps"], 1, "the old scene stops at once");
        let seen = c.call(json!({"op":"run.describe","run_id":run}));
        assert_eq!(seen["data"]["objects"][0]["id"], "two", "{seen}");
        let won = c.call(json!({"op":"game.action","run_id":run,"round_id":2,
            "expected_step":0,"action":"win","steps":1}));
        assert_eq!(won["data"]["outcome"], "success", "{won}");
        let events = c.call(json!({"op":"game.events","run_id":run,"limit":32}));
        assert_eq!(c.call(json!({"op":"run.stop","run_id":run}))["ok"], true);
        let events: Vec<_> = events["data"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["tick"].clone(), e["kind"].clone(), e["payload"].clone()))
            .collect();
        assert_eq!(events[0].1, "scene_change", "{events:?}");
        events
    };
    let first = play(&mut c);
    assert_eq!(play(&mut c), first);
}

#[test]
fn a_broken_destination_keeps_the_running_scene() {
    let mut c = Client::new("broken-level");
    let write = |c: &Client, name: &str, value: Value| {
        fs::write(c.root.join(name), value.to_string()).unwrap();
    };
    let scene = |id: &str, mesh: Option<&str>, actions: Value| {
        let mut object = json!({"id":id});
        if let Some(mesh) = mesh {
            object["mesh"] = json!(mesh);
        }
        json!({"schema":2,"project_id":"demo","state":{
            "id":id,"camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
            "objects":[object],"program":{"actions":actions}}})
    };
    write(
        &c,
        "cryless.json",
        json!({"schema":2,"id":"demo","startup":{"snapshot":"one"}}),
    );
    write(
        &c,
        "scene-one.json",
        scene("one", None, json!({"go":{"scene":"two"}})),
    );
    // The file exists, so the link is accepted; its content only fails on the switch.
    write(
        &c,
        "scene-two.json",
        scene("two", Some("missing"), json!({})),
    );
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    let start = c.call(
        json!({"op":"run.start","project_id":"demo","scene_id":"one",
        "control":"commanded","headless":true}),
    );
    let run = start["data"]["run_id"].clone();
    let failed = c.call(json!({"op":"game.action","run_id":run,"round_id":1,
        "expected_step":0,"action":"go","steps":1}));
    assert_eq!(failed["ok"], false, "{failed}");
    let state = c.call(json!({"op":"game.state","run_id":run}));
    println!("{failed}\n{state}");
    assert_eq!(state["data"]["game_id"], "one", "{state}");
    let reset = c.call(json!({"op":"game.reset","run_id":run,"round_id":1,
        "expected_step":state["data"]["step"]}));
    assert_eq!(
        (&reset["ok"], &reset["data"]["game_id"]),
        (&json!(true), &json!("one")),
        "{reset}"
    );
    let after = c.call(json!({"op":"game.state","run_id":run}));
    assert_eq!(after["ok"], true, "{after}");
}

#[test]
fn keys_is_won_and_lost_across_both_levels() {
    let mut c = Client::new("keys");
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/projects/keys");
    for name in ["cryless.json", "scene-level1.json", "scene-level2.json"] {
        fs::copy(project.join(name), c.root.join(name)).unwrap();
    }
    assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);

    // Walks until the steps run out, the level changes or the game ends.
    fn walk(c: &mut Client, run: &Value, now: &mut Value, direction: &str, mut steps: u64) {
        let level = now["game_id"].clone();
        while steps > 0 && now["game_id"] == level && now["outcome"].is_null() {
            let reply = c.call(json!({"op":"game.step","run_id":run,
                "round_id":now["round_id"],"expected_step":now["step"],
                "direction":direction,"steps":steps.min(120)}));
            assert_eq!(reply["ok"], true, "{reply}");
            *now = reply["data"].clone();
            steps -= now["applied_steps"].as_u64().unwrap();
        }
    }

    // Waiting at the start of the second level decides whether a guard is in the way.
    for (wait, outcome) in [(0, "failure"), (150, "success")] {
        let start = c.call(
            json!({"op":"run.start","project_id":"keys","scene_id":"level1",
            "control":"commanded","headless":true}),
        );
        let run = start["data"]["run_id"].clone();
        let state = c.call(json!({"op":"game.state","run_id":run}));
        let mut now = state["data"].clone();
        now["game_id"] = json!("level1");

        for (direction, steps) in [
            ("W", 20),
            ("A", 80),
            ("D", 20),
            ("W", 95),
            ("S", 75),
            ("D", 140),
        ] {
            walk(&mut c, &run, &mut now, direction, steps);
        }
        assert_eq!(now["counters"]["keys"], 3, "{now}");
        for (direction, steps) in [("A", 100), ("W", 50), ("W", 110)] {
            walk(&mut c, &run, &mut now, direction, steps);
        }
        assert_eq!(now["game_id"], "level2", "{now}");

        walk(&mut c, &run, &mut now, "neutral", wait);
        walk(&mut c, &run, &mut now, "W", 200);
        assert_eq!(now["outcome"], outcome, "wait {wait}: {now}");
        assert_eq!(c.call(json!({"op":"run.stop","run_id":run}))["ok"], true);
    }
}

#[test]
fn capabilities_name_the_movement_options_only_when_the_scene_declares_them() {
    for declared in [false, true] {
        let mut c = Client::new(&format!("movement-capabilities-{declared}"));
        fs::create_dir(c.root.join("assets")).unwrap();
        let source = PathBuf::from("examples/projects/systems");
        for file in [
            "cryless.json",
            "assets/actor.glb",
            "assets/click.wav",
            "assets/finish.wav",
        ] {
            fs::copy(source.join(file), c.root.join(file)).unwrap();
        }
        let mut scene: Value =
            serde_json::from_slice(&fs::read(source.join("scene-room.json")).unwrap()).unwrap();
        if declared {
            scene["state"]["physics"]["gravity_m_s2"] = json!(9.8);
            scene["state"]["physics"]["jump_m_s"] = json!(4);
            scene["state"]["physics"]["diagonal"] = json!(true);
        }
        fs::write(c.root.join("scene-room.json"), scene.to_string()).unwrap();
        assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
        let physics =
            c.call(json!({"op":"project.capabilities","project_id":"systems"}))["data"]["physics"]
                .clone();
        if declared {
            assert_eq!(physics["gravity_m_s2"], json!(9.8));
            assert_eq!(physics["jump_m_s"].as_f64(), Some(4.));
            assert_eq!(physics["diagonal"], json!(true));
        } else {
            for field in ["gravity_m_s2", "jump_m_s", "diagonal"] {
                assert!(physics.get(field).is_none(), "{field}: {physics}");
            }
        }
    }
}

/// Opens a project whose startup scene is `scene`, a snapshot with the given versions.
fn open_project(name: &str, manifest: u32, snapshot: u32, scene: Value) -> Value {
    let mut c = Client::new(name);
    fs::write(
        c.root.join("cryless.json"),
        json!({"schema":manifest,"id":"old","assets":[],"startup":{"snapshot":"main"}}).to_string(),
    )
    .unwrap();
    fs::write(
        c.root.join("scene-main.json"),
        json!({"schema":snapshot,"project_id":"old","state":scene}).to_string(),
    )
    .unwrap();
    c.call(json!({"op":"project.open"}))
}

#[test]
fn earlier_projects_open_or_say_what_to_change() {
    // The long form written before shapes, models and omitted defaults.
    let long = json!({"id":"main",
        "camera":{"position":[0,1,3],"target":[0,0,0],"fov_y_degrees":60},
        "environment":{"floor":false,"palette":{"red":{"rgb":[200,0,0],"cast":true,"receive":true}},
            "assignments":{"a":"red"}},
        "meshes":[{"id":"m","triangles":[[[0,0,0],[1,0,0],[0,1,0]]]}],
        "objects":[{"id":"a","mesh":"m","transform":
            {"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}]});
    let reply = open_project("compat-long", 2, 2, long.clone());
    assert_eq!(reply["ok"], true, "{reply}");

    for (name, manifest, snapshot, file, expected) in [
        ("compat-snapshot-old", 2, 1, "scene-main.json", json!([2])),
        ("compat-snapshot-new", 2, 3, "scene-main.json", json!([2])),
        ("compat-manifest-old", 1, 2, "cryless.json", json!([2])),
        ("compat-manifest-new", 9, 2, "cryless.json", json!([1, 2])),
    ] {
        let error = open_project(name, manifest, snapshot, long.clone())["error"].clone();
        let found = if file == "cryless.json" {
            manifest
        } else {
            snapshot
        };
        assert_eq!(error["file"], file, "{error}");
        assert_eq!(error["field"], "schema", "{error}");
        assert_eq!(error["found"], found, "{error}");
        assert_eq!(error["expected"], expected, "{error}");
    }

    // Removed contracts stay refused and are named.
    let mut rules = long.clone();
    rules["rules"] = json!({});
    let mut preset = long.clone();
    preset["objects"][0]["material"] = json!("goal");
    for (name, scene, word) in [
        ("compat-rules", rules, "rules"),
        ("compat-preset", preset, "goal"),
    ] {
        let error = open_project(name, 2, 2, scene)["error"].clone();
        assert_eq!(error["file"], "scene-main.json", "{error}");
        assert!(error["detail"].as_str().unwrap().contains(word), "{error}");
    }
}

#[test]
fn reading_and_editing_one_object_costs_the_same_in_a_larger_scene() {
    let mut sizes = Vec::new();
    for count in [2, 100] {
        let mut c = Client::new(&format!("payload-{count}"));
        c.open();
        let objects: Vec<Value> = (0..count)
            .map(|i| json!({"id":format!("o{i:03}"),"mesh":"m"}))
            .collect();
        let created = c.call(json!({"op":"scene.create","project_id":"demo","state":{
            "id":"main","camera":{"position":[0,1,3],"target":[0,0,0],"fov_y_degrees":60},
            "meshes":[{"id":"m","box":[1,1,1]}],"objects":objects}}));
        assert_eq!(created["ok"], true, "{created}");
        let page = c.call(json!({"op":"scene.page","project_id":"demo","ids":["o001"]}));
        let edit = c.call(
            json!({"op":"scene.edit","project_id":"demo","scene_id":"main",
            "expected_revision":page["data"]["revision"],
            "ops":[{"op":"transform","id":"o001","transform":{"position":[1,0,0]}}]}),
        );
        assert_eq!(edit["ok"], true, "{edit}");
        // Revisions differ between processes only in their instance prefix.
        let size = |mut data: Value| {
            data["revision"] = json!(0);
            data.to_string().len()
        };
        sizes.push((size(page["data"].clone()), size(edit["data"].clone())));
    }
    assert_eq!(sizes[0], sizes[1]);
}

/// M20: the declarative pieces composed in one scene, driven only through typed commands.
#[test]
fn composed_rules_survive_saving_a_broken_exit_and_reset() {
    let body =
        |kind: &str| json!({"kind":kind,"shape":{"type":"box","half_extents_m":[0.5,0.5,0.5]}});
    let mut sensor = body("sensor");
    sensor["entity"] = json!("block-b");
    let room = json!({"schema":2,"project_id":"demo","state":{
        "id":"gate","camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
        "meshes":[{"id":"cube","box":[1,1,1]}],
        "models":{"block":{"mesh":"cube","collider":body("static")}},
        "objects":[{"id":"actor"},
            {"id":"block-a","model":"block","transform":{"position":[0,0,-2]}},
            {"id":"block-b","model":"block","transform":{"position":[2,0,0]}}],
        "physics":{"actor":"actor","speed_m_s":3,
            "colliders":[{"entity":"actor","kind":"kinematic","shape":{"type":"box","half_extents_m":[0.4,0.4,0.4]}},sensor],
            "triggers":[{"sensor":"block-b","action":"arm","exit":"disarm"}]},
        "program":{"counters":{"passed":0},"actions":{
            "arm":{"after":[120,"boom"]},
            "disarm":{"cancel":"boom","add":["passed",1]},
            "boom":{"outcome":"failure"},
            "finish":{"at_least":["passed",1],"outcome":"success"},
            "leave":{"scene":"broken"}}}}});
    let broken = json!({"schema":2,"project_id":"demo","state":{
        "id":"broken","camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
        "objects":[{"id":"a","mesh":"missing"}]}});
    let open = |c: &mut Client, snapshot: &str, scene: &[u8]| {
        fs::write(c.root.join(format!("scene-{snapshot}.json")), scene).unwrap();
        fs::write(c.root.join("scene-broken.json"), broken.to_string()).unwrap();
        fs::write(
            c.root.join("cryless.json"),
            json!({"schema":2,"id":"demo","startup":{"snapshot":snapshot}}).to_string(),
        )
        .unwrap();
        assert_eq!(c.call(json!({"op":"project.open"}))["ok"], true);
    };

    let play = |c: &mut Client| {
        let start = c.call(
            json!({"op":"run.start","project_id":"demo","scene_id":"gate",
            "control":"commanded","headless":true}),
        );
        assert_eq!(start["ok"], true, "{start}");
        let run = start["data"]["run_id"].clone();
        let state =
            |c: &mut Client| c.call(json!({"op":"game.state","run_id":run}))["data"].clone();
        let send = |c: &mut Client, op: &str, extra: Value| {
            let now = state(c);
            let mut call = json!({"op":op,"run_id":run,"round_id":now["round_id"],
                "expected_step":now["step"]});
            call.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            c.call(call)
        };
        let walk = |c: &mut Client, direction: &str, steps: u32| {
            let reply = send(c, "game.step", json!({"direction":direction,"steps":steps}));
            assert_eq!(reply["ok"], true, "{reply}");
        };

        // The condition is false before anything happens, and nothing moves.
        let refused = send(c, "game.action", json!({"action":"finish","steps":1}));
        assert_eq!(refused["error"]["code"], "action_blocked", "{refused}");
        assert_eq!(state(c)["step"], 0);
        // The instance that kept the model collider is still solid.
        walk(c, "W", 60);
        let z = state(c)["position_m"][2].as_f64().unwrap();
        assert!((-1.2..-1.0).contains(&z), "{z}");
        walk(c, "S", 22);
        // The overridden one is crossed; leaving it cancels the timer.
        walk(c, "D", 80);
        walk(c, "neutral", 120);
        let now = state(c);
        assert!(now["position_m"][0].as_f64().unwrap() > 3.5, "{now}");
        assert_eq!(now["counters"]["passed"], 1, "{now}");
        assert!(now["outcome"].is_null() && now["timers"].is_null(), "{now}");
        // A destination that fails to load leaves the match as it was.
        let failed = send(c, "game.action", json!({"action":"leave","steps":1}));
        assert_eq!(failed["ok"], false, "{failed}");
        assert_eq!(state(c)["counters"]["passed"], 1);
        assert_eq!(
            send(c, "game.action", json!({"action":"finish","steps":1}))["data"]["outcome"],
            "success"
        );
        // Negative control: staying on the sensor lets the timer fire.
        assert_eq!(send(c, "game.reset", json!({}))["ok"], true);
        walk(c, "D", 40);
        walk(c, "neutral", 120);
        assert_eq!(state(c)["outcome"], "failure");
        assert_eq!(c.call(json!({"op":"run.stop","run_id":run}))["ok"], true);
    };

    let mut first = Client::new("composed");
    open(&mut first, "gate", room.to_string().as_bytes());
    play(&mut first);
    let revision =
        first.call(json!({"op":"scene.state","project_id":"demo"}))["data"]["revision"].clone();
    let saved = first.call(
        json!({"op":"scene.save","project_id":"demo","scene_id":"gate",
        "expected_revision":revision}),
    );
    let file = first.root.join(saved["data"]["file"].as_str().unwrap());
    let bytes = fs::read(file).unwrap();
    let stored: Value = serde_json::from_slice(&bytes).unwrap();
    let state = &stored["state"];
    assert_eq!(state["objects"][1]["model"], "block", "{state}");
    assert_eq!(state["physics"]["colliders"].as_array().unwrap().len(), 2);

    let mut second = Client::new("composed-reopened");
    open(&mut second, "kept", &bytes);
    play(&mut second);
}

#[test]
fn a_ray_names_the_first_solid_body_without_advancing() {
    let mut c = Client::new("ray");
    c.open();
    let collider = |id: &str, kind: &str| json!({"entity":id,"kind":kind,"shape":{"type":"box","half_extents_m":[0.5,0.5,0.5]}});
    let created = c.call(json!({"op":"scene.create","project_id":"demo","state":{
        "id":"yard","camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
        "objects":[{"id":"actor"},
            {"id":"zone","transform":{"position":[2,0,0]}},
            {"id":"wall","transform":{"position":[4,0,0]}},
            {"id":"box","transform":{"position":[6,0,0]}}],
        "physics":{"actor":"actor","speed_m_s":3,"colliders":[
            collider("actor","kinematic"),collider("zone","sensor"),
            collider("wall","static"),collider("box","dynamic")]},
        "program":{"actions":{"open":{"remove":["wall"]}}}}}));
    assert_eq!(created["ok"], true, "{created}");
    let start = c.call(
        json!({"op":"run.start","project_id":"demo","scene_id":"yard",
        "control":"commanded","headless":true}),
    );
    let run = start["data"]["run_id"].clone();
    let ray = |c: &mut Client, from: [f32; 3], to: [f32; 3], ignore: Option<&str>| {
        let mut call = json!({"op":"game.ray","run_id":run,"from":from,"to":to});
        if let Some(id) = ignore {
            call["ignore"] = json!(id);
        }
        c.call(call)
    };

    // The actor is in the way of its own ray unless ignored; the sensor never is.
    let own = ray(&mut c, [0.; 3], [10., 0., 0.], None);
    assert_eq!(own["data"]["hit"]["entity"], "actor", "{own}");
    let wall = ray(&mut c, [0.; 3], [10., 0., 0.], Some("actor"));
    assert_eq!(wall["data"]["hit"]["entity"], "wall", "{wall}");
    assert_eq!(wall["data"]["hit"]["distance_m"], 3.5);
    assert_eq!(wall["data"]["hit"]["point_m"], json!([3.5, 0.0, 0.0]));
    assert_eq!(wall["data"]["step"], 0);
    // Too short, and aimed elsewhere.
    assert!(ray(&mut c, [0.; 3], [3., 0., 0.], Some("actor"))["data"]["hit"].is_null());
    assert!(ray(&mut c, [0.; 3], [0., 10., 0.], Some("actor"))["data"]["hit"].is_null());

    // A ball grazes what a line at the same height misses.
    let swept = |c: &mut Client, radius: f32| {
        c.call(
            json!({"op":"game.ray","run_id":run,"from":[0,0.8,0],"to":[10,0.8,0],
            "radius_m":radius,"ignore":"actor"}),
        )
    };
    assert!(ray(&mut c, [0., 0.8, 0.], [10., 0.8, 0.], Some("actor"))["data"]["hit"].is_null());
    assert!(swept(&mut c, 0.2)["data"]["hit"].is_null());
    let grazed = swept(&mut c, 0.5);
    assert_eq!(grazed["data"]["hit"]["entity"], "wall", "{grazed}");
    let distance = grazed["data"]["hit"]["distance_m"].as_f64().unwrap();
    assert!((3.0..3.5).contains(&distance), "{grazed}");
    assert_eq!(swept(&mut c, 0.)["error"]["code"], "invalid_ray");

    let opened = c.call(json!({"op":"game.action","run_id":run,"round_id":1,
        "expected_step":0,"action":"open","steps":1}));
    assert_eq!(opened["ok"], true, "{opened}");
    let behind = ray(&mut c, [0.; 3], [10., 0., 0.], Some("actor"));
    assert_eq!(behind["data"]["hit"]["entity"], "box", "{behind}");

    for (from, to) in [([0.; 3], [0.; 3]), ([0.; 3], [2000., 0., 0.])] {
        assert_eq!(ray(&mut c, from, to, None)["error"]["code"], "invalid_ray");
    }
    let other = c.call(json!({"op":"game.ray","run_id":"other","from":[0,0,0],"to":[1,0,0]}));
    assert_eq!(other["error"]["code"], "run_not_found", "{other}");
}

#[test]
fn an_impulse_pushes_only_a_dynamic_body_and_replays() {
    let scene = |target: &str| {
        let collider = |id: &str, kind: &str| json!({"entity":id,"kind":kind,"shape":{"type":"box","half_extents_m":[0.5,0.5,0.5]}});
        let ground = json!({"entity":"ground","kind":"static",
            "shape":{"type":"box","half_extents_m":[50,0.1,50]},"offset_m":[0,-0.6,0]});
        json!({"op":"scene.create","project_id":"demo","state":{
            "id":"yard","camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
            "objects":[{"id":"actor","transform":{"position":[0,0,5]}},{"id":"ground"},
                {"id":"box","transform":{"position":[2,0,0]}}],
            "physics":{"actor":"actor","speed_m_s":3,"colliders":[
                collider("actor","kinematic"),ground,collider("box","dynamic")]},
            "program":{"actions":{"kick":{"impulse":[target,[50,0,0]]}}}}})
    };
    let mut c = Client::new("impulse");
    c.open();
    for target in ["actor", "ground", "missing"] {
        let refused = c.call(scene(target));
        assert_eq!(refused["ok"], false, "{target}: {refused}");
    }
    let created = c.call(scene("box"));
    assert_eq!(created["ok"], true, "{created}");
    let start = c.call(
        json!({"op":"run.start","project_id":"demo","scene_id":"yard",
        "control":"commanded","headless":true}),
    );
    let run = start["data"]["run_id"].clone();
    let mut ends = vec![];
    for (round, batch) in [(1, 1), (2, 60)] {
        let send = |c: &mut Client, op: &str, extra: Value| {
            let now = c.call(json!({"op":"game.state","run_id":run}))["data"].clone();
            assert_eq!(now["round_id"], round, "{now}");
            let mut call =
                json!({"op":op,"run_id":run,"round_id":round,"expected_step":now["step"]});
            call.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let reply = c.call(call);
            assert_eq!(reply["ok"], true, "{reply}");
            reply["data"].clone()
        };
        let x = |data: &Value| data["bodies"][0]["position_m"][0].as_f64().unwrap();
        // Untouched until the action.
        let still = send(
            &mut c,
            "game.step",
            json!({"direction":"neutral","steps":30}),
        );
        assert!((x(&still) - 2.).abs() < 1e-3, "{still}");
        send(&mut c, "game.action", json!({"action":"kick","steps":1}));
        let mut last = Value::Null;
        for _ in 0..60 / batch {
            last = send(
                &mut c,
                "game.step",
                json!({"direction":"neutral","steps":batch}),
            );
        }
        assert!(x(&last) > 3., "{last}");
        ends.push(last["bodies"].clone());
        send(&mut c, "game.reset", json!({}));
    }
    assert_eq!(ends[0], ends[1]);
}

#[test]
fn the_color_space_is_saved_only_when_declared_and_unknown_is_refused() {
    let mut c = Client::new("color-space");
    c.open();
    let mut create = |space: Value| {
        let mut state = json!({"id":"a","camera":{"position":[0,1,3],"target":[0,0,0],"fov_y_degrees":60},"objects":[]});
        if !space.is_null() {
            state["color_space"] = space;
        }
        c.call(json!({"op":"scene.create","project_id":"demo","state":state}))
    };
    assert_eq!(create(json!("gamma"))["ok"], false);
    assert_eq!(create(json!("linear"))["ok"], true);
    let state = c.call(json!({"op":"scene.state","project_id":"demo"}));
    assert_eq!(state["data"]["state"]["color_space"], "linear", "{state}");
}
