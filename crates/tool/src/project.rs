//! A new game: the smallest one that compiles, moves and has a passing test.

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
    // Relative, so that the game still builds where both folders move together.
    fs::create_dir_all(folder).map_err(failed)?;
    let from_game = |to: &Path| {
        let path = match (fs::canonicalize(folder), fs::canonicalize(to)) {
            (Ok(from), Ok(to)) => relative(&from, &to),
            _ => None,
        };
        path.unwrap_or_else(|| to.display().to_string())
    };
    let path = toml::Value::from(from_game(&engine));
    // One build folder for every game: the engine compiles once, not once per game.
    let shared = format!("{}/target/games", from_game(&root));
    // The linker that ships with Rust relinks a game in about half the time.
    let config = format!(
        "[build]\ntarget-dir = {}\n\n[target.x86_64-pc-windows-msvc]\nlinker = \"rust-lld\"\n",
        toml::Value::from(shared)
    );
    // So that a session opened in the game has the tool. It names a file of this
    // computer, so git leaves it out.
    let cle = std::env::current_exe().map_err(|e| format!("cannot find the tool: {e}"))?;
    let mcp = serde_json::json!({"mcpServers": {"cle": {"command": cle}}}).to_string();
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"

[dependencies]
# A new game is empty. Add to `features` only what it uses: "ui" (menus and text),
# "models" (GLB), "physics", "physics-multicore", "paths", "sound", "animation",
# "attach", "effects" (realistic look, glow, screen effect), "gamepad".
# "drawing" is what `describe` and `shot` see.
cryless = {{ package = "cryless-engine", path = {path}, default-features = false, features = ["drawing"] }}
serde = {{ version = "1", features = ["derive"] }}

[workspace]

[profile.dev]
debug = 0

# After a change, `profile` and `start` in release build several times faster.
# The game runs the same. `pack` turns it off.
[profile.release]
incremental = true

# The engine and what it walks the world with: steps, tests and `back` run
# several times faster. A change in the game compiles as fast as before.
[profile.dev.package.cryless-engine]
opt-level = 2
[profile.dev.package.hecs]
opt-level = 2
[profile.dev.package.glam]
opt-level = 2

# Finding ways stalls the game without it.
[profile.dev.package.rerecast]
opt-level = 3

# Physics is several times faster; it costs one slower first build.
[profile.dev.package.rapier3d]
opt-level = 3
[profile.dev.package.parry3d]
opt-level = 3

{workspace}"#
    );
    let files = [
        ("Cargo.toml", manifest.as_str()),
        ("Cargo.lock", &read("Cargo.lock")?),
        (
            ".gitignore",
            "/target/\n/dist/\n/.mcp.json\n/.cargo/config.toml\n",
        ),
        (".cargo/config.toml", &config),
        (".mcp.json", &mcp),
        ("src/main.rs", include_str!("../template/main.rs")),
        ("src/tests.rs", include_str!("../template/tests.rs")),
        ("resources/.gitkeep", ""),
    ];
    for (file, text) in files {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap_or(folder))
            .and_then(|()| fs::File::create_new(&path)?.write_all(text.as_bytes()))
            .map_err(failed)?;
    }
    Ok(format!(
        "created {name}: the game is src/main.rs, its tests are src/tests.rs"
    ))
}

/// The way from a folder to another. None when they share no start, such as on
/// two disks.
fn relative(from: &Path, to: &Path) -> Option<String> {
    let (from, to): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    // The disk, or the root alone, is not a start in common.
    if same < 2 {
        return None;
    }
    let up = std::iter::repeat_n("..".into(), from.len() - same);
    let down = to[same..]
        .iter()
        .map(|part| part.as_os_str().to_string_lossy());
    Some(up.chain(down).collect::<Vec<_>>().join("/"))
}

fn valid(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c))
        // Folders that Cargo keeps for itself, and the engine.
        && !["build", "deps", "examples", "incremental", "cryless-engine"].contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_is_found_from_the_game_by_a_relative_way() {
        let way = |from, to| relative(Path::new(from), Path::new(to));
        assert_eq!(
            way("/home/a/games/duck", "/home/a/engine/crates/engine").as_deref(),
            Some("../../engine/crates/engine")
        );
        assert_eq!(way("/one/game", "/two/engine"), None);
    }
}
