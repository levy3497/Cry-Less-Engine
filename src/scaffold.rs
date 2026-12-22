//! A new project: the smallest scene that opens, moves and can be edited.
use crate::{
    runtime::valid_id,
    scene::{Result, error},
};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, io::Write, path::Path};

const FILES: [(&str, &str); 2] = [
    ("cryless.json", include_str!("template/cryless.json")),
    ("scene-main.json", include_str!("template/scene-main.json")),
];

pub fn run(args: &[OsString]) -> Result<Value> {
    let [verb, directory] = args else {
        return Err(invalid_usage());
    };
    if verb != "new" {
        return Err(invalid_usage());
    }
    create(Path::new(directory))
}

fn invalid_usage() -> Value {
    error(
        "invalid_config",
        "Expected a new project directory",
        "Run cryless project new DIR",
    )
}

/// Never replaces anything: the directory must be absent or empty.
fn create(directory: &Path) -> Result<Value> {
    let failed = || {
        error(
            "project_write",
            "Could not create the project",
            "Check the path, permissions and free space",
        )
    };
    match fs::read_dir(directory).map(|mut entries| entries.next().is_some()) {
        Ok(false) => {}
        Ok(true) => {
            return Err(error(
                "project_exists",
                "The directory is not empty",
                "Choose a new or empty directory",
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(directory).map_err(|_| failed())?;
        }
        Err(_) => return Err(failed()),
    }
    // The directory names the project when it is already a valid ID.
    let id = std::path::absolute(directory)
        .ok()
        .and_then(|path| path.file_name()?.to_str().map(str::to_owned))
        .filter(|name| valid_id(name))
        .unwrap_or_else(|| "my-game".into());
    for (name, template) in FILES {
        fs::File::create_new(directory.join(name))
            .and_then(|mut file| file.write_all(template.replace("my-game", &id).as_bytes()))
            .map_err(|_| failed())?;
    }
    Ok(json!({"project_id":id,"files":FILES.map(|(name, _)| name)}))
}
