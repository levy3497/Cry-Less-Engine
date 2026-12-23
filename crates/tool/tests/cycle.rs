//! The whole cycle on a game written by the test: the expectations live here,
//! outside the game, and a planted defect has to fail them.

use cle::Session;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

fn walk_to_the_plate(session: &mut Session) {
    session.call(json!({"op": "input", "held": ["w"]})).unwrap();
    session.call(json!({"op": "step", "n": 45})).unwrap();
}

fn gate_is_open(session: &mut Session) -> bool {
    let reply = session
        .call(json!({"op": "query", "name": "gate"}))
        .unwrap();
    reply["objects"].as_array().unwrap().is_empty()
}

#[test]
fn edit_rebuild_and_return_to_the_same_point() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cycle-game");
    std::fs::create_dir_all(project.join("src")).unwrap();
    let engine = workspace.join("crates/engine").canonicalize().unwrap();
    let engine = engine.display().to_string().replace(r"\\?\", "");
    let manifest = std::fs::read_to_string(workspace.join("crates/demo/Cargo.toml"))
        .unwrap()
        .replace("\"../engine\"", &format!("'{engine}'"));
    std::fs::write(
        project.join("Cargo.toml"),
        manifest + "\n[workspace]\n[profile.dev]\ndebug = 0\n",
    )
    .unwrap();
    std::fs::copy(workspace.join("Cargo.lock"), project.join("Cargo.lock")).unwrap();
    std::fs::create_dir_all(project.join("assets")).unwrap();
    for asset in ["bear.glb", "gate.wav"] {
        std::fs::copy(
            workspace.join("crates/demo/assets").join(asset),
            project.join("assets").join(asset),
        )
        .unwrap();
    }
    let main = project.join("src/main.rs");
    let demo = std::fs::read_to_string(workspace.join("crates/demo/src/main.rs")).unwrap();
    // A click leaves a mark that records the mouse.
    let good = demo.replace(
        ".tick(walk)",
        ".tick(walk).tick(|w| if w.just_pressed(\"mouse1\") {
            let at = [w.mouse_moved()[0], w.wheel(), w.cursor()[0]];
            w.spawn((Name(\"mark\".into()), Pos(at)));
        })",
    );
    assert_ne!(demo, good);
    std::fs::write(&main, &good).unwrap();

    let mut session = Session::default();
    session.start(&project).unwrap();
    assert!(!gate_is_open(&mut session));
    let see = json!({"op": "describe", "changes": true});
    let before = session.call(see.clone()).unwrap();
    let gate = &before["objects"][1];
    assert_eq!(
        (&gate["name"], &gate["view"]),
        (&json!("gate"), &json!("inside"))
    );
    walk_to_the_plate(&mut session);
    assert!(gate_is_open(&mut session));
    assert_eq!(before["texts"].as_array().unwrap().len(), 1);
    let after = session.call(see).unwrap();
    assert_eq!(
        (&after["removed"], &after["texts"]),
        (&json!([gate["id"]]), &json!([]))
    );
    assert_eq!(before["sounds"], json!([]));
    assert_eq!(after["sounds"].as_array().unwrap().len(), 1);

    let click = json!({"op": "input", "held": ["mouse1"], "moved": [4.0, 0.0],
        "cursor": [0.25, 0.5], "wheel": -1.0});
    session.call(click).unwrap();
    session.call(json!({"op": "step", "n": 2})).unwrap();
    let mark = json!({"op": "query", "name": "mark"});
    let marked = session.call(mark.clone()).unwrap();
    assert_eq!(marked["objects"].as_array().unwrap().len(), 1);
    assert_eq!(marked["objects"][0]["Pos"], json!([4.0, -1.0, 0.25]));

    // Planted defect: the plate no longer removes the gate.
    let broken = good.replace(
        "w.despawn(plate.opens)",
        "w.get::<Pos>(plate.opens).is_none()",
    );
    assert_ne!(broken, good);
    std::fs::write(&main, broken).unwrap();
    assert_eq!(session.reload().unwrap()["tick"], 47);
    assert_eq!(session.call(mark).unwrap(), marked);
    assert!(!gate_is_open(&mut session));
    let silent = session.call(json!({"op": "describe"})).unwrap();
    assert_eq!(silent["sounds"], json!([]));

    // A compile error names the line and leaves the running game alone.
    std::fs::write(&main, good.replace("fn walk(", "fn walk(&")).unwrap();
    let error = session.reload().unwrap_err();
    assert!(error.contains("main.rs:"), "{error}");
    assert!(!gate_is_open(&mut session));

    // A panic comes back with its message, and a fix recovers the session.
    let head = "fn walk(w: &mut World) {";
    let crash = good.replace(
        head,
        &format!("{head}\n    assert!(w.tick() == 0, \"boom\");"),
    );
    assert_ne!(crash, good);
    std::fs::write(&main, crash).unwrap();
    let error = session.reload().unwrap_err();
    assert!(error.contains("boom"), "{error}");
    std::fs::write(&main, &good).unwrap();
    session.reload().unwrap();
    assert!(gate_is_open(&mut session));
}

#[test]
fn mcp_lists_the_tools() {
    let mut server = Command::new(env!("CARGO_BIN_EXE_cle"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    for message in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"test","version":"0"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ] {
        writeln!(input, "{message}").unwrap();
    }
    let reply = BufReader::new(server.stdout.take().unwrap())
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(&l.unwrap()).unwrap())
        .find(|v| v["id"] == 2)
        .unwrap();
    drop(input);
    server.wait().unwrap();
    let mut names: Vec<&str> = reply["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "describe", "input", "query", "reload", "shot", "start", "step"
        ]
    );
}

#[test]
#[ignore = "needs a GPU or a software Vulkan driver"]
fn the_image_shows_the_gate_leaving() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo");
    let mut session = Session::default();
    session.start(&demo).unwrap();
    let before = session.shot().unwrap();
    assert!(before.starts_with(b"\x89PNG"));
    assert_eq!(before, session.shot().unwrap(), "same state, same image");
    walk_to_the_plate(&mut session);
    let after = session.shot().unwrap();
    assert_ne!(before, after);
    if let Ok(folder) = std::env::var("CLE_KEEP_SHOTS") {
        std::fs::write(Path::new(&folder).join("before.png"), before).unwrap();
        std::fs::write(Path::new(&folder).join("after.png"), after).unwrap();
    }
}
