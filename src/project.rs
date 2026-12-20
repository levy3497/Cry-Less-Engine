use crate::{
    runtime::{records, valid_id},
    scene::{Result, error},
};
use cap_std::{ambient_authority, fs::Dir};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    io::Read,
    path::{Path, PathBuf},
};

const FILE_LIMIT: u64 = 16 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    id: String,
    #[serde(default, deserialize_with = "entries")]
    assets: Option<Vec<Entry>>,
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
    #[cfg(windows)]
    let links = winapi_util::file::information(file)
        .map_err(|_| bad())?
        .number_of_links();
    #[cfg(unix)]
    let links = std::os::unix::fs::MetadataExt::nlink(&meta);
    #[cfg(not(any(unix, windows)))]
    let links = 0;
    if links != 1 {
        return Err(bad());
    }
    Ok(meta.len())
}

fn read(root: &Dir, name: &str, limit: u64) -> Result<Vec<u8>> {
    if name.len() > 240 {
        return Err(bad());
    }
    let mut path = PathBuf::new();
    for part in name.split('/') {
        if !portable(part) {
            return Err(bad());
        }
        path.push(part);
        let meta = root.symlink_metadata(&path).map_err(|_| bad())?;
        if meta.is_symlink() || !(meta.is_dir() || meta.is_file()) {
            return Err(bad());
        }
    }
    let file = root.open(path).map_err(|_| bad())?.into_std();
    let length = checked_length(&file, limit)?;
    let mut bytes = Vec::with_capacity(length as usize);
    (&file)
        .take(length + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| bad())?;
    if bytes.len() as u64 != length || checked_length(&file, limit)? != length {
        return Err(bad());
    }
    Ok(bytes)
}

pub fn open(path: &Path) -> Result<(String, Option<Catalog>)> {
    let root = Dir::open_ambient_dir(path, ambient_authority()).map_err(|_| bad())?;
    let bytes = read(&root, "cryless.json", 65536)?;
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(bad());
    }
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    if !valid_id(&manifest.id) {
        return Err(bad());
    }
    let entries = match (manifest.schema, manifest.assets) {
        (1, None) => return Ok((manifest.id, None)),
        (2, Some(entries)) if entries.len() <= 256 => entries,
        _ => return Err(bad()),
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
            return Err(bad());
        }
        let bytes = read(&root, &item.path, remaining.min(FILE_LIMIT))?;
        remaining -= bytes.len() as u64;
        catalog.insert(
            item.id,
            Asset {
                version: item.version,
                bytes,
            },
        );
    }
    Ok((manifest.id, Some(catalog)))
}

pub fn summary(catalog: &Catalog) -> Vec<Value> {
    catalog
        .iter()
        .map(|(id, a)| json!({"id":id,"version":a.version,"bytes":a.bytes.len()}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_ambiguous_paths() {
        for bad in [
            "", ".", "..", "C:", "aux.txt", "COM1", "a.", "a:b", "a\\b", "a b", "~1",
        ] {
            assert!(!portable(bad), "{bad}");
        }
    }
}
