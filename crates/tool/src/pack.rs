//! What a player receives: the release executable and the licenses, as a folder
//! and a .zip, without anything that names the computer that built it.

use crate::{Game, build};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use zip::write::SimpleFileOptions;

const NOTICES: &str = "THIRD-PARTY.txt";
/// Notices that a crate leaves out of its package, by the name of the crate.
const MISSING: [(&str, &str); 1] = [("meshopt", include_str!("../notices/meshoptimizer.txt"))];

fn output(project: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(project)
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

fn licenses(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = name.to_uppercase();
            path.is_file()
                && ["LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"]
                    .iter()
                    .any(|start| name.starts_with(start))
        })
        .collect();
    files.sort();
    files
}

/// The licenses of fonts inside a package: text files next to them.
fn font_licenses(package: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(package.join("fonts"))
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    files
}

fn notice_of(package: &Value) -> &'static str {
    let known = MISSING.iter().find(|(name, _)| package["name"] == *name);
    known.map_or("", |(_, notice)| notice)
}

fn folder(package: &Value) -> &Path {
    let manifest = Path::new(package["manifest_path"].as_str().unwrap_or(""));
    manifest.parent().unwrap_or(manifest)
}

/// Name, license and license texts of everything linked into the game.
fn notices(project: &Path, metadata: &Value, host: &str) -> Result<String, String> {
    let tree = ["tree", "--target", host, "--edges", "normal,build"];
    let tree = output(
        project,
        "cargo",
        &[
            &tree[..],
            &["--prefix", "none", "--no-dedupe", "--format", "{p}"],
        ]
        .concat(),
    )?;
    let used: Vec<String> = tree
        .lines()
        .map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    let packages = metadata["packages"].as_array().ok_or("no packages")?;
    let mut text = String::new();
    for package in packages {
        let field = |key: &str| package[key].as_str().unwrap_or("");
        let name = format!("{} v{}", field("name"), field("version"));
        if package["id"] == metadata["resolve"]["root"] || !used.contains(&name) {
            continue;
        }
        let license = field("license");
        text += &format!("{name} {license} {}\n", field("repository"));
        // In a repository with several crates the license is at its root.
        let mut files = folder(package)
            .ancestors()
            .take(3)
            .map(licenses)
            .find(|files| !files.is_empty())
            .unwrap_or_default();
        if files.is_empty() {
            let serde = packages.iter().find(|p| p["name"] == "serde");
            match serde {
                Some(serde) if license.contains("Apache-2.0") => {
                    files.push(folder(serde).join("LICENSE-APACHE"));
                }
                _ => return Err(format!("{name} has no license file")),
            }
        }
        files.extend(font_licenses(folder(package)));
        for file in files {
            let bytes = fs::read(&file).map_err(|e| format!("license of {name}: {e}"))?;
            text += &String::from_utf8_lossy(&bytes);
            text.push('\n');
        }
        text += notice_of(package);
    }
    Ok(text)
}

fn metadata(project: &Path, host: &str) -> Result<Value, String> {
    let metadata = output(
        project,
        "cargo",
        &["metadata", "--format-version=1", "--filter-platform", host],
    )?;
    serde_json::from_str(&metadata).map_err(|e| e.to_string())
}

/// Writes `dist/NAME/` and `dist/NAME.zip` inside the project.
pub fn pack(project: &Path) -> Result<String, String> {
    let host = output(project, "rustc", &["--print", "host-tuple"])?;
    let host = host.trim();
    let metadata = metadata(project, host)?;

    // The last prefix that matches wins, so the widest comes first.
    let home = std::env::home_dir().ok_or("no home folder")?;
    let cargo = std::env::var_os("CARGO_HOME").map_or(home.join(".cargo"), PathBuf::from);
    let target = metadata["target_directory"].as_str().unwrap_or("target");
    let mut private = vec![
        (home.clone(), "home"),
        (cargo, "cargo"),
        (target.into(), "target"),
    ];
    for package in metadata["packages"].as_array().into_iter().flatten() {
        if package["source"].is_null() {
            let name = package["name"].as_str().unwrap_or("game");
            private.push((folder(package).into(), name));
        }
    }
    let mut flags: Vec<String> = private
        .iter()
        .map(|(path, name)| format!("--remap-path-prefix={}={name}", path.display()))
        .collect();
    flags.push("-Cstrip=symbols".into());
    if cfg!(windows) {
        // Players may not have the Visual C++ runtime.
        flags.push("-Ctarget-feature=+crt-static".into());
        flags.push("-Clink-arg=/PDBALTPATH:%_PDB%".into());
    }
    let exe = build(project, |cargo| {
        // An explicit target keeps these flags away from build scripts.
        cargo
            .args(["--release", "--target", host])
            .args(["--config", "profile.release.incremental=false"])
            // Only the players' build: it compiles slower and runs faster.
            .args(["--config", r#"profile.release.lto="thin""#])
            .args(["--config", "profile.release.codegen-units=1"])
            .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"));
    })?;
    Game::spawn(&exe, project)?.call(&json!({"op": "step", "n": 1}))?;

    let binary = fs::read(&exe).map_err(|e| format!("cannot read the executable: {e}"))?;
    // The separator keeps a short home such as /root from matching other text.
    private[0].0 = home.join("");
    for (path, name) in &private {
        let path = path.display().to_string();
        for path in [path.replace('\\', "/"), path] {
            if binary
                .windows(path.len())
                .any(|part| part == path.as_bytes())
            {
                return Err(format!(
                    "the executable contains the path of `{name}` on this computer; look for env!, file! or a path written in the code"
                ));
            }
        }
    }

    let part = |name: Option<&std::ffi::OsStr>| name.unwrap_or_default().display().to_string();
    let name = part(exe.file_stem());
    let mut files = vec![
        (part(exe.file_name()), binary),
        (NOTICES.into(), notices(project, &metadata, host)?.into()),
    ];
    for path in licenses(project) {
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        files.push((part(path.file_name()), bytes));
    }

    for path in within(&project.join("resources"))? {
        // Only there so that git keeps the empty folder.
        if path.ends_with(".gitkeep") {
            continue;
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        let inside = path.strip_prefix(project).map_err(|e| e.to_string())?;
        files.push((inside.display().to_string().replace('\\', "/"), bytes));
    }

    let dist = project.join("dist");
    write(&dist, &name, &files).map_err(|e| format!("cannot write dist/{name}: {e}"))?;
    let names: Vec<&String> = files.iter().map(|(name, _)| name).collect();
    Ok(format!(
        "wrote dist/{name}/ and dist/{name}.zip with {names:?}"
    ))
}

/// Every file under a folder, in the same order everywhere; none without it.
fn within(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = vec![];
    if !folder.is_dir() {
        return Ok(files);
    }
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            files.extend(within(&path)?);
        } else {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn write(dist: &Path, name: &str, files: &[(String, Vec<u8>)]) -> std::io::Result<()> {
    let folder = dist.join(name);
    // Only a previous package is replaced.
    if folder.join(NOTICES).is_file() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(dist)?;
    fs::create_dir(&folder)?;
    let mut zip = zip::ZipWriter::new(fs::File::create(dist.join(format!("{name}.zip")))?);
    for (index, (file, bytes)) in files.iter().enumerate() {
        if let Some(parent) = folder.join(file).parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(folder.join(file), bytes)?;
        let mode = if index == 0 { 0o755 } else { 0o644 };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(folder.join(file), fs::Permissions::from_mode(mode))?;
        }
        let options = SimpleFileOptions::default().unix_permissions(mode);
        zip.start_file(format!("{name}/{file}"), options)?;
        zip.write_all(bytes)?;
    }
    zip.finish()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_have_what_the_crates_of_the_game_leave_out() {
        let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo");
        let host = output(&game, "rustc", &["--print", "host-tuple"]).unwrap();
        let metadata = metadata(&game, host.trim()).unwrap();
        let text = notices(&game, &metadata, host.trim()).unwrap();
        for license in [
            "SIL OPEN FONT LICENSE Version 1.1",
            "UBUNTU FONT LICENCE Version 1.0",
            "BITSTREAM VERA LICENSE",
        ] {
            assert!(text.contains(license), "{license}");
        }

        // A crate brings its notice only when the game uses it.
        let meshoptimizer = "Copyright (c) 2016-2026 Arseny Kapoulkine";
        let packages = metadata["packages"].as_array().unwrap();
        let used = packages.iter().any(|p| p["name"] == "meshopt");
        assert_eq!(text.contains(meshoptimizer), used);
        assert!(notice_of(&json!({"name": "meshopt"})).contains(meshoptimizer));
    }
}
