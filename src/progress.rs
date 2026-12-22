//! Progress a player keeps between runs: the names a program's actions saved.
//! It lives in the user's data folder, never inside the project, which may be
//! read only.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// Distinct names one program may save.
pub const MAX_NAMES: usize = 32;
const MAX_STORED: usize = 64;
const MAX_BYTES: u64 = 8192;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema: u32,
    project_id: String,
    saved: BTreeSet<String>,
}

pub struct Store {
    project: String,
    /// Absent when nothing may be written.
    path: Option<PathBuf>,
    saved: BTreeSet<String>,
}

fn data_root() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(root) = var("CRYLESS_DATA_DIR") {
        return Some(root.into());
    }
    if cfg!(windows) {
        return var("LOCALAPPDATA").map(|root| Path::new(&root).join("CryLessEngine"));
    }
    var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| Path::new(&home).join(".local/share")))
        .map(|root| root.join("cryless"))
}

fn read(path: &Path, project: &str) -> Result<BTreeSet<String>, &'static str> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(_) => return Err("it cannot be read"),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "it cannot be read")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("it is too large");
    }
    let file: File = serde_json::from_slice(&bytes).map_err(|_| "it is not a progress file")?;
    if file.schema != 1 {
        return Err("its schema is unknown");
    }
    if file.project_id != project {
        return Err("it belongs to another project");
    }
    if file.saved.len() > MAX_STORED || !file.saved.iter().all(|n| crate::runtime::valid_id(n)) {
        return Err("its names are invalid");
    }
    Ok(file.saved)
}

impl Store {
    /// Never fails: a game opens with no progress when the file cannot be used,
    /// and that file is left as it was.
    pub fn open(project: &str) -> (Self, Option<String>) {
        Self::at(data_root(), project)
    }

    fn at(root: Option<PathBuf>, project: &str) -> (Self, Option<String>) {
        let mut store = Self {
            project: project.into(),
            path: None,
            saved: BTreeSet::new(),
        };
        let Some(root) = root.filter(|_| crate::runtime::valid_id(project)) else {
            return (store, Some("No data folder: progress is not saved".into()));
        };
        let path = root.join(project).join("progress.json");
        match read(&path, project) {
            Ok(saved) => {
                store.saved = saved;
                store.path = Some(path);
                (store, None)
            }
            Err(cause) => {
                let notice = format!(
                    "Progress file ignored and kept because {cause}; progress is not saved: {}",
                    path.display()
                );
                (store, Some(notice))
            }
        }
    }

    pub fn saved(&self) -> &BTreeSet<String> {
        &self.saved
    }

    /// Writes only when the run adds a name.
    pub fn record(&mut self, names: &BTreeSet<String>) -> Option<String> {
        if names.is_subset(&self.saved) {
            return None;
        }
        self.saved.extend(names.iter().take(MAX_STORED).cloned());
        let path = self.path.as_ref()?;
        let file = File {
            schema: 1,
            project_id: self.project.clone(),
            saved: self.saved.iter().take(MAX_STORED).cloned().collect(),
        };
        let written = (|| {
            fs::create_dir_all(path.parent()?).ok()?;
            let partial = path.with_extension("part");
            fs::write(&partial, serde_json::to_vec(&file).ok()?).ok()?;
            fs::rename(&partial, path).ok()
        })();
        written
            .is_none()
            .then(|| format!("Progress could not be written: {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cle-progress-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn saved_names_survive_a_new_store() {
        let root = root("keep");
        let (mut store, notice) = Store::at(Some(root.clone()), "reach");
        assert!(notice.is_none() && store.saved().is_empty());
        assert!(store.record(&["won".to_owned()].into()).is_none());
        let (store, notice) = Store::at(Some(root.clone()), "reach");
        assert!(notice.is_none() && store.saved().contains("won"));
        assert!(Store::at(Some(root.clone()), "other").0.saved().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_bad_file_is_ignored_and_never_overwritten() {
        let root = root("bad");
        let path = root.join("reach/progress.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        for bytes in [
            b"{".to_vec(),
            br#"{"schema":2,"project_id":"reach","saved":[]}"#.to_vec(),
            br#"{"schema":1,"project_id":"other","saved":["won"]}"#.to_vec(),
            br#"{"schema":1,"project_id":"reach","saved":["a b"]}"#.to_vec(),
            vec![b' '; MAX_BYTES as usize + 1],
        ] {
            fs::write(&path, &bytes).unwrap();
            let (mut store, notice) = Store::at(Some(root.clone()), "reach");
            assert!(notice.is_some() && store.saved().is_empty());
            store.record(&["won".to_owned()].into());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::remove_dir_all(root).unwrap();
    }
}
