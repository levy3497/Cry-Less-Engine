//! A packaged game is the binary plus a `project` directory beside it.
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn package(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("cryless {name} {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let exe = Path::new(env!("CARGO_BIN_EXE_cryless"));
    std::fs::copy(exe, root.join(exe.file_name().unwrap())).unwrap();
    root
}

/// Runs without arguments from a directory that is not the package.
fn open(root: &Path, cwd: &Path, code: i32) -> Value {
    let exe = Path::new(env!("CARGO_BIN_EXE_cryless"));
    let out = Command::new(root.join(exe.file_name().unwrap()))
        .current_dir(cwd)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    assert!(out.stderr.is_empty(), "no prompt without a terminal");
    serde_json::from_slice::<Value>(&out.stdout).unwrap()["error"].take()
}

#[test]
fn a_package_opens_the_project_beside_the_executable_and_checks_it_first() {
    let root = package("package");
    std::fs::create_dir_all(root.join("project")).unwrap();
    let manifest = json!({
        "schema": 2,
        "id": "broken",
        "assets": [{"id": "rig", "version": 1, "path": "assets/missing.glb"}],
        "startup": {"snapshot": "room"}
    });
    std::fs::write(root.join("project/cryless.json"), manifest.to_string()).unwrap();

    let error = open(&root, Path::new(env!("CARGO_MANIFEST_DIR")), 1);
    assert_eq!(error["code"], "invalid_project");
    assert_eq!(error["file"], "assets/missing.glb");
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_project_in_the_current_directory_is_not_a_package() {
    let root = package("bare");
    let cwd = package("cwd");
    std::fs::create_dir(cwd.join("project")).unwrap();
    assert_eq!(open(&root, &cwd, 2)["code"], "invalid_command");
    std::fs::remove_dir_all(root).unwrap();
    std::fs::remove_dir_all(cwd).unwrap();
}
