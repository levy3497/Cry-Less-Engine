//! The whole cycle on a game written by the test: the expectations live here,
//! outside the game, and a planted defect has to fail them.

use cle::Session;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Once;

mod enemy;

/// Every game that these tests build shares one build of the engine. Call it first.
fn share_build() -> &'static Path {
    static SHARED: Once = Once::new();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    SHARED.call_once(|| {
        // SAFETY: the tests touch the environment only through `std`, which locks it.
        unsafe { std::env::set_var("CARGO_TARGET_DIR", folder.join("games")) };
    });
    folder
}

/// A new project.
fn new_game(name: &str) -> PathBuf {
    let folder = share_build();
    let project = folder.join(name);
    let _ = std::fs::remove_dir_all(&project);
    cle::create(&project).unwrap();
    project
}

/// Turns every part of the engine on, for a test that needs more than a new game has.
fn all_parts(project: &Path) {
    let file = project.join("Cargo.toml");
    let manifest = std::fs::read_to_string(&file).unwrap();
    let full = manifest.replace(", default-features = false, features = [\"drawing\"]", "");
    assert_ne!(full, manifest);
    std::fs::write(file, full).unwrap();
}

fn cle(args: &[&str], project: &Path) -> Result<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_cle"))
        .args(args)
        .current_dir(project)
        // The package is only checked here, so it does not need to be fast.
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "0")
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    if output.status.success() {
        Ok(text(output.stdout))
    } else {
        Err(text(output.stderr))
    }
}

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
    let project = new_game("cycle-game");
    all_parts(&project);
    for asset in ["bear.glb", "gate.wav"] {
        std::fs::copy(
            workspace.join("crates/demo/assets").join(asset),
            project.join("resources").join(asset),
        )
        .unwrap();
    }
    let main = project.join("src/main.rs");
    let demo = std::fs::read_to_string(workspace.join("crates/demo/src/main.rs"))
        .unwrap()
        .replace("../assets/", "../resources/");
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
    let reloaded = session.reload().unwrap();
    assert_eq!(reloaded["tick"], 47);
    assert!(reloaded["build_s"].as_f64().unwrap() > 0.0, "{reloaded}");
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

    // A live change is repeated by `reload`, which says it is not in the code.
    let set = json!({"op": "set", "name": "mark", "field": "Pos.0", "value": 9.0});
    session.call(set).unwrap();
    let reply = session.reload().unwrap();
    assert_eq!(
        reply["live_changes"].as_array().unwrap().len(),
        1,
        "{reply}"
    );
    let marked = session
        .call(json!({"op": "query", "name": "mark"}))
        .unwrap();
    assert_eq!(marked["objects"][0]["Pos"][0], 9.0);

    // A kept state comes back after other things, and an earlier tick too.
    let here = session.call(json!({"op": "query"})).unwrap();
    session.keep("here").unwrap();
    session
        .call(json!({"op": "spawn", "copy": "mark", "parts": {"Name": "twin"}}))
        .unwrap();
    session.call(json!({"op": "step", "n": 30})).unwrap();
    session.back(Some("here"), None).unwrap();
    assert_eq!(session.call(json!({"op": "query"})).unwrap(), here);
    assert_eq!(session.back(None, Some(10)).unwrap()["tick"], 10);
    assert_eq!(
        session.back(Some("here"), None).unwrap()["tick"],
        here["tick"]
    );
    assert!(session.keep("../out").is_err());
}

#[test]
fn a_new_game_passes_its_test_fails_with_a_defect_and_is_packed() {
    let project = new_game("new-game");
    let error = cle(&["new", "."], &project).unwrap_err();
    assert!(error.contains("not empty"), "{error}");
    let read = |file: &str| std::fs::read_to_string(project.join(file)).unwrap();
    assert!(read(".cargo/config.toml").contains("/target/games"));
    assert!(read(".mcp.json").contains("mcpServers"));
    let report = cle(&["test"], &project).unwrap();
    assert!(report.contains("w_walks_forward ... ok"), "{report}");

    let main = project.join("src/main.rs");
    let good = std::fs::read_to_string(&main).unwrap();
    let plant = |from: &str, to: &str| {
        let bad = good.replace(from, to);
        assert_ne!(bad, good);
        std::fs::write(&main, bad).unwrap();
    };

    // Planted defect: the player walks backward.
    plant("z * player.speed", "-z * player.speed");
    let error = cle(&["test"], &project).unwrap_err();
    let wanted = "still waiting for \"the player is 2.5 m ahead\" after 90 steps";
    assert!(error.contains(wanted), "{error}");

    // The clock changes from one run to the next.
    plant(
        "speed: 3.0",
        "speed: 3.0 + std::time::UNIX_EPOCH.elapsed().unwrap().subsec_nanos() as f32 * 1e-12",
    );
    let error = cle(&["test"], &project).unwrap_err();
    assert!(error.contains("not repeatable: in step "), "{error}");
    assert!(error.contains("player"), "{error}");

    // A path of this computer inside the executable is refused.
    plant(
        "Game::new()",
        "println!(\"{}\", env!(\"CARGO_MANIFEST_DIR\"));\n    Game::new()",
    );
    let error = cle(&["pack"], &project).unwrap_err();
    assert!(error.contains("path of `"), "{error}");
    assert!(!project.join("dist").exists());

    std::fs::write(&main, &good).unwrap();
    std::fs::write(project.join("LICENSE"), "mine").unwrap();
    std::fs::create_dir_all(project.join("resources/forest")).unwrap();
    std::fs::write(project.join("resources/forest/tree.glb"), "leaves").unwrap();
    cle(&["pack"], &project).unwrap();
    // A second package replaces the first.
    cle(&["pack"], &project).unwrap();
    let dist = project.join("dist");
    let exe = format!("new-game{}", std::env::consts::EXE_SUFFIX);
    let packed = |file: &str| std::fs::read(dist.join("new-game").join(file)).unwrap();
    let file = std::fs::File::open(dist.join("new-game.zip")).unwrap();
    let mut zip = zip::ZipArchive::new(file).unwrap();
    let mut names: Vec<String> = zip
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names.sort();
    let tree = "resources/forest/tree.glb";
    let mut expected = [&exe, "LICENSE", "THIRD-PARTY.txt", tree].map(|f| format!("new-game/{f}"));
    expected.sort();
    assert_eq!(names, expected);
    for file in [&exe, "LICENSE", "THIRD-PARTY.txt", tree] {
        let mut bytes = vec![];
        let mut entry = zip.by_name(&format!("new-game/{file}")).unwrap();
        entry.read_to_end(&mut bytes).unwrap();
        assert!(bytes == packed(file), "{file}");
    }

    let notices = String::from_utf8(packed("THIRD-PARTY.txt")).unwrap();
    for name in ["cryless-engine v", "wgpu v"] {
        assert!(notices.contains(name), "{name}");
    }
    // A new game is empty: what it did not ask for is not in it.
    for name in ["rapier3d v", "kira v", "egui v", "gltf v"] {
        assert!(!notices.contains(name), "{name}");
    }
    let home = std::env::home_dir().unwrap().display().to_string();
    for private in [home.clone(), home.replace('\\', "/")] {
        for file in [&exe, "THIRD-PARTY.txt"] {
            let bytes = packed(file);
            let mut parts = bytes.windows(private.len());
            assert!(!parts.any(|p| p == private.as_bytes()), "{file}");
        }
    }

    // The packaged game runs on its own.
    let mut game = Command::new(dist.join("new-game").join(&exe))
        .env("CLE_AGENT", "1")
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        game.stdin.take().unwrap(),
        "{}",
        json!({"op": "step", "n": 2})
    )
    .unwrap();
    let output = game.wait_with_output().unwrap();
    let reply = output.stdout.trim_ascii().strip_prefix(b"@cle ").unwrap();
    let reply: serde_json::Value = serde_json::from_slice(reply).unwrap();
    assert_eq!(reply["tick"], 2);
}

#[test]
fn a_test_clicks_a_menu_and_types_into_it() {
    let project = new_game("menu-game");
    all_parts(&project);
    let main = project.join("src/main.rs");
    let code = std::fs::read_to_string(&main).unwrap();
    let with_menu = code.replace(
        ".tick(walk)",
        r#".tick(walk).tick(|w| {
            use cryless::egui;
            let (id, _) = w.each::<Player>().remove(0);
            let Some(Name(mut name)) = w.get(id) else { return };
            egui::Window::new("Menu")
                .fixed_pos([100.0, 100.0])
                .show(&w.ui(), |ui| {
                    ui.add_sized([200.0, 40.0], egui::TextEdit::singleline(&mut name));
                    if ui.add_sized([200.0, 40.0], egui::Button::new("+")).clicked() {
                        name += "!";
                        w.pause(true);
                        let sound = w.load_sound(include_bytes!("../resources/gate.wav"));
                        w.name_sound(&sound, "gate");
                        w.play(cryless::Sound { volume: 0.5, ..sound });
                    }
                });
            w.set(id, Name(name));
        })"#,
    );
    assert_ne!(with_menu, code);
    std::fs::write(&main, with_menu).unwrap();
    let sound = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo/assets/gate.wav");
    std::fs::copy(sound, project.join("resources/gate.wav")).unwrap();
    let test = r#"
#[test]
fn a_click_and_a_text_reach_the_menu() {
    play(crate::game, |p| {
        p.click("+");
        assert_eq!(p.playing("gate"), Some(0.5));
        assert!(p.world().paused());
        p.cursor([0.2, 0.28]);
        p.press("mouse1");
        p.press("end");
        p.text("ção");
        p.until("the name has the text", 5, |p| {
            p.world().each::<cryless::Name>().iter().any(|(_, n)| n.0 == "player!ção")
        });
        assert_eq!(p.played("gate"), 1);
    });
}
"#;
    let tests = project.join("src/tests.rs");
    let old = std::fs::read_to_string(&tests).unwrap();
    std::fs::write(&tests, old + test).unwrap();
    let report = cle(&["test"], &project).unwrap();
    assert!(report.contains("2 passed"), "{report}");

    // The command line looks at the game after a click, with no test written.
    let seen = cle(&["describe", ".", "click=+", "visible=true"], &project).unwrap();
    assert!(
        seen.contains("player!") && seen.contains("\"Button\""),
        "{seen}"
    );
    let missed = cle(&["describe", ".", "click=no"], &project).unwrap_err();
    assert!(missed.contains("0 items"), "{missed}");
    let times = cle(&["profile", ".", "n=30"], &project).unwrap();
    let times: serde_json::Value = serde_json::from_str(times.trim()).unwrap();
    assert!(times["step_ms"]["max"].is_number(), "{times}");
    assert!(times["stages_ms"]["Game"].is_number(), "{times}");
    assert_eq!(
        (&times["tick"], &times["build"]),
        (&json!(31), &json!("release"))
    );
}

#[test]
fn the_guide_comes_from_the_tool() {
    let text = cle(&["guide"], Path::new(".")).unwrap();
    assert!(text.contains("## Testes") && text.contains("## Páginas"));
    // One reading: what an agent takes in at once.
    assert!(text.len() < 32_000, "{}", text.len());
    let page = cle(&["guide", "fisica"], Path::new(".")).unwrap();
    assert!(page.contains("## Física"));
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
            "back", "click", "compare", "describe", "despawn", "files", "guide", "input", "keep",
            "new", "pack", "profile", "query", "reload", "set", "shot", "spawn", "start", "step",
            "test"
        ]
    );
}

#[test]
#[ignore = "needs a GPU or a software Vulkan driver"]
fn the_image_shows_the_gate_leaving() {
    share_build();
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo");
    let mut session = Session::default();
    session.start(&demo).unwrap();
    let before = session.shot(json!({})).unwrap();
    assert!(before.starts_with(b"\x89PNG"));
    assert_eq!(
        before,
        session.shot(json!({})).unwrap(),
        "same state, same image"
    );
    walk_to_the_plate(&mut session);
    let after = session.shot(json!({})).unwrap();
    assert_ne!(before, after);
    // A free camera sees something else and leaves the camera of the game.
    let free = json!({"eye": [0.0, 30.0, -0.1], "target": [0.0, 0.0, 0.0]});
    assert_ne!(session.shot(free).unwrap(), after);
    assert_eq!(session.shot(json!({})).unwrap(), after);
    // The world changes with the game running, and `was` brings the image back.
    let set = |value| json!({"op": "set", "field": "sky.ambient", "value": value});
    let reply = session.call(set(json!([1, 0, 0]))).unwrap();
    assert_ne!(session.shot(json!({})).unwrap(), after);
    session.call(set(reply["was"].clone())).unwrap();
    assert_eq!(session.shot(json!({})).unwrap(), after);
    // Variations hold for their image only, and a wrong one does not stop the others.
    let red = json!([{"field": "sky.ambient", "value": [1, 0, 0]}]);
    let wrong = json!([{"field": "sky.ambiente", "value": [1, 0, 0]}]);
    let made = session.compare(vec![json!([]), wrong, red], json!({}));
    let made = made.unwrap();
    let (same, png) = made[0].as_ref().unwrap();
    assert_eq!((&same["changed"], png), (&json!(0.0), &after));
    assert!(made[1].as_ref().unwrap_err().contains("sky.ambiente"));
    let (other, png) = made[2].as_ref().unwrap();
    assert!(other["changed"].as_f64().unwrap() > 0.0 && *png != after);
    assert_eq!(session.shot(json!({})).unwrap(), after);
    assert!(session.compare(vec![], json!({})).is_err());
    if let Ok(folder) = std::env::var("CLE_KEEP_SHOTS") {
        std::fs::write(Path::new(&folder).join("before.png"), before).unwrap();
        std::fs::write(Path::new(&folder).join("after.png"), after).unwrap();
    }
}
