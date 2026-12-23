//! A new game: the smallest one that compiles, moves and has a passing case.

use std::fs;
use std::io::Write;
use std::path::Path;

/// Never replaces anything: the folder must be absent or empty.
pub fn create(folder: &Path) -> Result<String, String> {
    let failed = |e| format!("cannot create {}: {e}", folder.display());
    match fs::read_dir(folder).map(|mut entries| entries.next().is_some()) {
        Ok(true) => {
            return Err(format!(
                "{} is not empty; choose a new or empty folder",
                folder.display()
            ));
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(failed(e)),
        _ => {}
    }
    // The folder names the game when Cargo accepts it as a name.
    let name = std::path::absolute(folder)
        .ok()
        .and_then(|path| path.file_name()?.to_str().map(str::to_owned))
        .filter(|name| valid(name))
        .unwrap_or_else(|| "my-game".into());
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    let engine = crates.ok_or("no engine folder")?.join("engine");
    let root = engine.join("../..");
    let read = |file: &str| {
        fs::read_to_string(root.join(file))
            .map_err(|e| format!("cannot read {file} of the engine: {e}"))
    };
    // The same patches and lockfile give the game the versions the engine was tested with.
    let mut workspace: toml::Table =
        toml::from_str(&read("Cargo.toml")?).map_err(|e| e.to_string())?;
    workspace.retain(|key, _| key == "patch");
    let path = toml::Value::from(engine.display().to_string());
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"

[dependencies]
cryless = {{ package = "cryless-engine", path = {path} }}
serde = {{ version = "1", features = ["derive"] }}

[workspace]

[profile.dev]
debug = 0

# Finding ways stalls the game without it.
[profile.dev.package.rerecast]
opt-level = 3

{workspace}"#
    );
    let files = [
        ("Cargo.toml", manifest.as_str()),
        ("Cargo.lock", &read("Cargo.lock")?),
        (".gitignore", "/target/\n/dist/\n"),
        ("src/main.rs", include_str!("../template/main.rs")),
        ("tests/walk.toml", include_str!("../template/walk.toml")),
        ("assets/.gitkeep", ""),
    ];
    for (file, text) in files {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap_or(folder))
            .and_then(|()| fs::File::create_new(&path)?.write_all(text.as_bytes()))
            .map_err(failed)?;
    }
    Ok(format!(
        "created {name}: the game is src/main.rs, its cases are tests/walk.toml"
    ))
}

fn valid(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c))
        // Folders that Cargo keeps for itself, and the engine.
        && !["build", "deps", "examples", "incremental", "cryless-engine"].contains(&name)
}
