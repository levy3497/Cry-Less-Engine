use crate::runtime::State;
use crate::{
    runtime::{records, valid_id},
    scene::{Result, error},
};
use cap_std::{ambient_authority, fs::Dir};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Read, Seek},
    path::{Path, PathBuf},
};

const FILE_LIMIT: u64 = 16 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 64 * 1024 * 1024;

pub fn undeclared_cue(cue: &str) -> serde_json::Value {
    let mut failure = error(
        "invalid_audio",
        "Action or walk references an undeclared cue",
        "Declare the cue in audio_cues",
    );
    failure["cue"] = json!(cue);
    failure
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    startup: Option<Startup>,
    schema: u32,
    id: String,
    #[serde(default, deserialize_with = "entries")]
    assets: Option<Vec<Entry>>,
    audio_cues: Option<BTreeMap<String, crate::audio::resources::CueEntry>>,
}
fn entries<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Vec<Entry>>, D::Error> {
    records(d).map(Some)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    version: u32,
    path: String,
}

pub struct Asset {
    pub version: u32,
    path: String,
    pub bytes: Vec<u8>,
}
pub type Catalog = BTreeMap<String, Asset>;

fn bad() -> Value {
    error(
        "invalid_project",
        "Invalid manifest or project asset",
        "Check cryless.json, unique IDs, versions, asset paths and budgets",
    )
}

/// The same failure, naming what an author has to fix.
fn invalid(file: &str, cause: &str) -> Value {
    let mut failure = bad();
    failure["cause"] = json!(cause);
    failure["file"] = json!(file);
    failure
}

/// A version this binary does not read, with what it found and what it reads.
fn version(file: &str, found: u32, expected: &[u32]) -> Value {
    let mut failure = invalid(file, "Unsupported schema version");
    failure["action"] = json!("Migrate the file, see docs/referencia/cenas.md#compatibilidade");
    failure["field"] = json!("schema");
    failure["found"] = json!(found);
    failure["expected"] = json!(expected);
    failure
}

/// JSON and schema errors point at the line and field. The detail quotes the
/// author's own file and is bounded.
fn parse<T: serde::de::DeserializeOwned>(file: &str, bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| {
        let mut failure = invalid(file, "Invalid JSON or unexpected field");
        failure["action"] = json!("Fix that line; save as UTF-8 and reopen");
        failure["line"] = json!(e.line());
        failure["column"] = json!(e.column());
        failure["detail"] = json!(e.to_string().chars().take(200).collect::<String>());
        failure
    })
}

fn portable(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit();
    !reserved
        && !part.starts_with('.')
        && !part.ends_with('.')
        && !part.is_empty()
        && part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

// Inspect the same open file that supplies the bytes. A path check cannot
// distinguish another hard link from an ordinary file.
fn checked_length(file: &std::fs::File, limit: u64) -> Result<u64> {
    let meta = file.metadata().map_err(|_| bad())?;
    if !meta.is_file() || meta.len() > limit {
        return Err(bad());
    }
    if identity(file).map_err(|_| bad())?.2 != 1 {
        return Err(bad());
    }
    Ok(meta.len())
}

/// Failures name the project file, relative to the project directory.
fn read(root: &Dir, name: &str, limit: u64) -> Result<Vec<u8>> {
    read_file(root, name, limit).map_err(|mut failure| {
        failure["file"] = json!(name);
        failure
    })
}

fn read_file(root: &Dir, name: &str, limit: u64) -> Result<Vec<u8>> {
    if name.len() > 240 {
        return Err(bad());
    }
    let mut path = PathBuf::new();
    for part in name.split('/') {
        if !portable(part) {
            return Err(bad());
        }
        path.push(part);
        let meta = root.symlink_metadata(&path).map_err(|e| {
            let mut failure = bad();
            if e.kind() == std::io::ErrorKind::NotFound {
                failure["cause"] = json!("Project file is missing");
            }
            failure
        })?;
        if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
            return Err(bad());
        }
    }
    let file = root.open(path).map_err(|_| bad())?.into_std();
    read_snapshot(&file, limit, || {})
}

fn read_snapshot(file: &std::fs::File, limit: u64, between: impl FnOnce()) -> Result<Vec<u8>> {
    file.try_lock_shared().map_err(|_| bad())?;
    let length = checked_length(file, limit)?;
    let modified = file
        .metadata()
        .and_then(|m| m.modified())
        .map_err(|_| bad())?;
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(length + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| bad())?;
    between();
    let mut stream = file;
    stream.rewind().map_err(|_| bad())?;
    let mut scratch = [0; 8192];
    for chunk in bytes.chunks(scratch.len()) {
        stream
            .read_exact(&mut scratch[..chunk.len()])
            .map_err(|_| bad())?;
        if chunk != &scratch[..chunk.len()] {
            return Err(bad());
        }
    }
    if bytes.len() as u64 != length
        || checked_length(file, limit)? != length
        || file
            .metadata()
            .and_then(|m| m.modified())
            .map_err(|_| bad())?
            != modified
    {
        return Err(bad());
    }
    Ok(bytes)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Startup {
    snapshot: String,
    walk: Option<crate::simulation::Config>,
}
pub struct Source {
    pub audio: Option<std::sync::Arc<crate::audio::resources::Bank>>,
    startup: Option<Startup>,
    /// Scene ID inside the startup snapshot, which need not match its file name.
    startup_scene: Option<String>,
    root: Dir,
    manifest: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    schema: u32,
    #[serde(default)]
    project_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<ModelRef>,
    state: State,
}

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct ModelRef {
    id: String,
    version: u32,
    sha256: String,
}

impl Asset {
    fn reference(&self, id: &str) -> ModelRef {
        ModelRef {
            id: id.into(),
            version: self.version,
            sha256: format!("{:x}", Sha256::digest(&self.bytes)),
        }
    }
}

fn changed_asset() -> Value {
    error(
        "asset_changed",
        "Saved asset is missing or changed",
        "Restore the catalog entry and original file",
    )
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub mesh: String,
    pub asset: String,
    pub primitive: usize,
    pub version: u32,
    pub sha256: String,
}
impl Source {
    pub fn resolve(&self, state: &mut State, catalog: Option<&Catalog>) -> Result<()> {
        if state.resources.is_empty() {
            return Ok(());
        }
        if state.source_asset.is_some() || !self.unchanged(catalog) {
            return Err(changed_asset());
        }
        let mut groups = BTreeMap::new();
        let mut keys = HashSet::new();
        for (i, r) in state.resources.iter().enumerate() {
            if !valid_id(&r.mesh) || !keys.insert((&r.asset, r.primitive)) {
                return Err(bad());
            }
            groups.entry(&r.asset).or_insert_with(Vec::new).push(i);
        }
        let mut resolved = BTreeMap::new();
        let mut faces = state.faces();
        for (id, indices) in groups {
            let asset = catalog.and_then(|c| c.get(id)).ok_or_else(changed_asset)?;
            let reference = asset.reference(id);
            for &i in &indices {
                let r = &state.resources[i];
                if r.version != reference.version || r.sha256 != reference.sha256 {
                    return Err(changed_asset());
                }
            }
            let (model, _) = crate::model::build(id, crate::import::inspect(&asset.bytes)?)?;
            for i in indices {
                let r = &state.resources[i];
                let source = model.meshes.get(r.primitive).ok_or_else(bad)?;
                faces += source.triangles.len();
                crate::runtime::budget::check(
                    crate::runtime::budget::charge(
                        state.objects.len(),
                        state.meshes.len() + state.resources.len(),
                        faces,
                    ),
                    0,
                )?;
                let mut mesh = source.clone();
                mesh.id = r.mesh.clone();
                resolved.insert(i, mesh);
            }
        }
        state.meshes.extend(resolved.into_values());
        Ok(())
    }

    pub fn controller(&self, id: &str) -> Option<crate::simulation::Config> {
        self.startup
            .as_ref()
            .filter(|_| self.startup_scene.as_deref() == Some(id))
            .and_then(|s| s.walk.clone())
    }
    pub fn validate_cues(&self, state: &State) -> Result<()> {
        if let Some(bank) = &self.audio
            && let Some(program) = &state.program
            && let Some(missing) = program
                .actions
                .values()
                .filter_map(|action| action.cue.as_deref())
                .find(|cue| !bank.contains(cue))
        {
            return Err(undeclared_cue(missing));
        }
        Ok(())
    }

    /// Every scene an action leads to has its file.
    fn validate_scenes(&self, state: &State) -> Result<()> {
        let actions = state.program.iter().flat_map(|p| &p.actions);
        for (id, action) in actions {
            if let Some(scene) = &action.scene
                && !self.root.is_file(format!("scene-{scene}.json"))
            {
                let mut failure = invalid("scene", "Invalid scene link");
                failure["cause"] = json!(format!("scene-{scene}.json is missing"));
                failure["field"] = json!(format!("state.program.actions.{id}.scene"));
                return Err(failure);
            }
        }
        Ok(())
    }

    pub fn validate_walk(&self, walk: &crate::simulation::Config) -> Result<()> {
        match walk.step_cue() {
            Some(cue) if !self.audio.as_ref().is_some_and(|bank| bank.contains(cue)) => {
                Err(undeclared_cue(cue))
            }
            _ => Ok(()),
        }
    }

    pub fn startup(&mut self, id: &str, catalog: Option<&Catalog>) -> Result<Option<State>> {
        let Some(start) = &self.startup else {
            return Ok(None);
        };
        let state = self.load(id, &start.snapshot, catalog)?;
        if let Some(walk) = &start.walk {
            self.validate_walk(walk)?;
            crate::simulation::Simulation::new(&state, start.walk.clone())?;
        }
        self.startup_scene = Some(state.id.clone());
        Ok(Some(state))
    }
    pub fn load(
        &self,
        project_id: &str,
        snapshot: &str,
        catalog: Option<&Catalog>,
    ) -> Result<State> {
        if !valid_id(snapshot) {
            return Err(invalid("cryless.json", "Invalid snapshot ID"));
        }
        let file = format!("scene-{snapshot}.json");
        let bytes = read(
            &self.root,
            &file,
            crate::runtime::budget::limits().bytes as u64,
        )?;
        let saved: Snapshot = parse(&file, &bytes)?;
        let legacy = saved.schema == 1 && saved.project_id.is_empty() && saved.model.is_none();
        if !legacy && saved.schema != 2 {
            return Err(version(&file, saved.schema, &[2]));
        }
        if !legacy && saved.project_id != project_id {
            let mut failure = invalid(&file, "Snapshot belongs to another project");
            failure["action"] = json!("Use the project_id of cryless.json");
            failure["field"] = json!("project_id");
            return Err(failure);
        }
        let mut state = saved.state;
        if let Some(reference) = saved.model {
            let asset = catalog
                .and_then(|c| c.get(&reference.id))
                .ok_or_else(changed_asset)?;
            if reference != asset.reference(&reference.id) || !self.unchanged(catalog) {
                return Err(changed_asset());
            }
            if !state.meshes.is_empty() || state.id != reference.id {
                return Err(bad());
            }
            let (model, _) =
                crate::model::build(&reference.id, crate::import::inspect(&asset.bytes)?)?;
            state.meshes = model.meshes;
            state.source_asset = Some(reference.id);
        }
        self.resolve(&mut state, catalog)
            .and_then(|()| state.expand())
            .and_then(|()| state.validate())
            .and_then(|()| self.validate_cues(&state))
            .and_then(|()| self.validate_scenes(&state))
            .map_err(|mut failure| {
                failure["file"] = json!(file);
                failure
            })?;
        Ok(state)
    }

    fn unchanged(&self, catalog: Option<&Catalog>) -> bool {
        read(&self.root, "cryless.json", 65536).is_ok_and(|b| b == self.manifest)
            && catalog
                .into_iter()
                .flat_map(|c| c.values())
                .all(|a| read(&self.root, &a.path, FILE_LIMIT).is_ok_and(|b| b == a.bytes))
    }

    pub fn save(
        &self,
        project_id: &str,
        state: &State,
        revision: &str,
        catalog: Option<&Catalog>,
    ) -> Result<Value> {
        use std::io::Write;
        self.validate_cues(state)?;
        let conflict = || {
            error(
                "save_conflict",
                "Cannot publish snapshot",
                "Check permissions and existing revision",
            )
        };
        let changed = || {
            error(
                "project_changed",
                "Project files changed",
                "Reopen the project and check the current version",
            )
        };
        if !self.unchanged(catalog) {
            return Err(changed());
        }
        let mut stored = state.stored().into_owned();
        stored.meshes.retain(|m| m.primitive.is_none());
        let model = if let Some(id) = &state.source_asset {
            stored.meshes.clear();
            Some(
                catalog
                    .and_then(|c| c.get(id))
                    .ok_or_else(changed_asset)?
                    .reference(id),
            )
        } else {
            None
        };
        let payload = serde_json::to_vec(&Snapshot {
            schema: 2,
            project_id: project_id.into(),
            model,
            state: stored,
        })
        .map_err(|_| conflict())?;
        if payload.len() > crate::runtime::budget::limits().bytes {
            return Err(conflict());
        }
        let name = format!("scene-{revision}.json");
        let temp = format!(".{name}.part");
        let options = cap_std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .to_owned();
        let mut file = self
            .root
            .open_with(&temp, &options)
            .map_err(|_| conflict())?
            .into_std();
        let original = identity(&file).map_err(|_| conflict())?;
        let ours = || {
            self.root
                .open(&temp)
                .ok()
                .and_then(|f| identity(&f.into_std()).ok())
                .is_some_and(|i| (i.0, i.1) == (original.0, original.1))
        };
        let result = (|| {
            file.try_lock().map_err(|_| conflict())?;
            file.write_all(&payload)
                .and_then(|()| file.sync_all())
                .map_err(|_| conflict())?;
            if !self.unchanged(catalog) {
                return Err(changed());
            }
            if !ours() || identity(&file).map_err(|_| conflict())?.2 != 1 {
                return Err(conflict());
            }
            self.root
                .hard_link(&temp, &self.root, &name)
                .map_err(|_| conflict())?;
            Ok(json!({"file":name,"revision":revision}))
        })();
        drop(file);
        if ours() {
            self.root.remove_file(&temp).map_err(|_| conflict())?;
        }
        result
    }
}

pub fn open(path: &Path) -> Result<(String, Option<Catalog>, Source)> {
    let root = Dir::open_ambient_dir(path, ambient_authority()).map_err(|_| bad())?;
    let bytes = read(&root, "cryless.json", 65536)?;
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(invalid(
            "cryless.json",
            "Expected a JSON object in UTF-8 without BOM",
        ));
    }
    let manifest: Manifest = parse("cryless.json", &bytes)?;
    if !valid_id(&manifest.id) {
        return Err(invalid("cryless.json", "Invalid project id"));
    }
    if !matches!(manifest.schema, 1 | 2) {
        return Err(version("cryless.json", manifest.schema, &[1, 2]));
    }
    if manifest.startup.is_some() && manifest.schema != 2 {
        return Err(version("cryless.json", manifest.schema, &[2]));
    }
    let mut source = Source {
        audio: None,
        startup: manifest.startup,
        startup_scene: None,
        root,
        manifest: bytes,
    };
    let entries = match (manifest.schema, manifest.assets) {
        (1, None) if manifest.audio_cues.is_none() => return Ok((manifest.id, None, source)),
        (2, entries) if entries.as_ref().is_none_or(|e| e.len() <= 256) => {
            entries.unwrap_or_default()
        }
        _ => {
            return Err(invalid(
                "cryless.json",
                "Use schema 2 with at most 256 assets, or schema 1 without assets and cues",
            ));
        }
    };
    let mut remaining = TOTAL_LIMIT;
    let mut seen = HashSet::new();
    let mut catalog = Catalog::new();
    for item in entries {
        if !valid_id(&item.id)
            || item.version == 0
            || !item.path.starts_with("assets/")
            || !seen.insert(item.path.to_ascii_lowercase())
            || catalog.contains_key(&item.id)
        {
            let mut failure = invalid(
                "cryless.json",
                "Asset needs a unique id and path, version above 0 and a path under assets/",
            );
            failure["asset"] = json!(item.id);
            return Err(failure);
        }
        let bytes = read(&source.root, &item.path, remaining.min(FILE_LIMIT))?;
        remaining -= bytes.len() as u64;
        catalog.insert(
            item.id,
            Asset {
                version: item.version,
                path: item.path,
                bytes,
            },
        );
    }
    if let Some(cues) = manifest.audio_cues {
        source.audio = Some(crate::audio::resources::Bank::load(cues, &catalog)?);
    }
    Ok((manifest.id, Some(catalog), source))
}

pub fn summary(catalog: &Catalog) -> Vec<Value> {
    catalog
        .iter()
        .map(|(id, a)| json!({"id":id,"version":a.version,"bytes":a.bytes.len()}))
        .collect()
}

pub(crate) fn identity(file: &std::fs::File) -> std::io::Result<(u64, u64, u64)> {
    #[cfg(windows)]
    {
        let info = winapi_util::file::information(file)?;
        Ok((
            info.volume_serial_number(),
            info.file_index(),
            info.number_of_links(),
        ))
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = file.metadata()?;
        Ok((meta.dev(), meta.ino(), meta.nlink()))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn security_rejects_concurrent_change() {
        let path = std::env::temp_dir().join(format!("cryless-snapshot-{}", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut file, b"abc").unwrap();
        drop(file);
        let file = std::fs::File::open(&path).unwrap();
        let mut changed = false;
        let result = read_snapshot(&file, 3, || {
            if let Ok(mut writer) = std::fs::OpenOptions::new().write(true).open(&path) {
                changed = std::io::Write::write_all(&mut writer, b"xyz").is_ok();
            }
        });
        drop(file);
        std::fs::remove_file(path).unwrap();
        if changed {
            assert!(result.is_err());
        } else {
            assert_eq!(result.unwrap(), b"abc");
        }
    }

    #[test]
    fn reject_ambiguous_paths() {
        for bad in [
            "", ".", "..", "C:", "aux.txt", "COM1", "a.", "a:b", "a\\b", "a b", "~1",
        ] {
            assert!(!portable(bad), "{bad}");
        }
    }
}
