use super::*;
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

pub struct Limits {
    pub bytes: usize,
    pub triangles: usize,
}
pub fn limits() -> &'static Limits {
    static SETTINGS: OnceLock<Limits> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        fn config(name: &str, default: usize, max: usize) -> usize {
            match std::env::var_os(name) {
                None => default,
                Some(s) => s
                    .to_str()
                    .and_then(|v| v.parse().ok())
                    .filter(|n| (1..=max).contains(n))
                    .unwrap_or(0),
            }
        }
        Limits {
            bytes: config("CRYLESS_SCENE_MIB", 128, 512) << 20,
            triangles: config("CRYLESS_TRIANGLES", 4_000_000, 32_000_000),
        }
    })
}

// Conservative admission weights for resident data, lookup tables and upload staging.
// They are independent of wire encoding and are not an OS allocation limit.
pub fn charge(objects: usize, meshes: usize, faces: usize) -> usize {
    objects
        .saturating_mul(512)
        .saturating_add(meshes.saturating_mul(512))
        .saturating_add(faces.saturating_mul(256))
}
pub fn check(bytes: usize, triangles: usize) -> Result<()> {
    let l = limits();
    if bytes > l.bytes || triangles > l.triangles || l.bytes == 0 || l.triangles == 0 {
        return Err(
            json!({"code":"asset_limit","cause":"Scene resource budget exceeded or invalid operator configuration","action":"Reduce geometry or unload a batch. Check CRYLESS_SCENE_MIB and CRYLESS_TRIANGLES","estimated_bytes":bytes,"max_bytes":l.bytes,"triangles":triangles,"max_triangles":l.triangles}),
        );
    }
    Ok(())
}

pub const MAX_POSED_VERTICES: usize = 250_000;

pub struct Index {
    ids: HashSet<String>,
    meshes: HashMap<String, (usize, usize, usize)>,
    posed_vertices: usize,
    pub bytes: usize,
    pub triangles: usize,
}
impl Index {
    pub fn build(state: &State) -> Result<Self> {
        let mut rigs = HashSet::new();
        let clip_bytes = state
            .meshes
            .iter()
            .filter_map(|mesh| mesh.primitive.as_ref()?.rig.as_ref())
            .filter(|rig| rigs.insert(std::sync::Arc::as_ptr(rig)))
            .fold(0usize, |total, rig| {
                total.saturating_add(rig.key_count() * 32)
            });
        let mut index = Self {
            ids: HashSet::with_capacity(state.objects.len()),
            meshes: state
                .meshes
                .iter()
                .map(|m| {
                    let extra = m
                        .primitive
                        .as_ref()
                        .and_then(|p| {
                            p.rig.as_ref().map(|r| {
                                p.vertices.len() * 128
                                    + m.triangles.len() * 64
                                    + r.hierarchy.len() * 64
                            })
                        })
                        .unwrap_or(0);
                    let posed = m
                        .primitive
                        .as_ref()
                        .filter(|p| p.rig.is_some())
                        .map_or(0, |p| p.vertices.len());
                    (m.id.clone(), (m.triangles.len(), extra, posed))
                })
                .collect(),
            bytes: charge(0, state.meshes.len(), state.faces())
                .saturating_add(clip_bytes)
                .saturating_add(state.physics.as_ref().map_or(0, |p| {
                    (1usize << 20).saturating_add(p.colliders.len().saturating_mul(4096))
                }))
                .saturating_add(
                    state
                        .environment
                        .as_ref()
                        .map_or(0, |e| e.palette.len().saturating_mul(2048)),
                ),
            triangles: 0,
            posed_vertices: 0,
        };
        index.admit(&state.objects)?;
        Ok(index)
    }
    // Validate the entire batch before committing any ID or accounting change.
    pub fn admit(&mut self, objects: &[Object]) -> Result<()> {
        let mut bytes = self.bytes.saturating_add(charge(objects.len(), 0, 0));
        check(bytes, self.triangles)?;
        let mut triangles = self.triangles;
        let mut posed_vertices = self.posed_vertices;
        let mut added = HashSet::with_capacity(objects.len());
        for object in objects {
            let (count, extra, posed) = match &object.mesh {
                None => (12, 0, 0),
                Some(id) => *self.meshes.get(id).ok_or_else(|| {
                    asset_error("asset_not_found", id, "Object references an undefined mesh")
                })?,
            };
            bytes = bytes.saturating_add(extra);
            triangles = triangles.saturating_add(count);
            posed_vertices = posed_vertices.saturating_add(posed);
            if !valid_id(&object.id)
                || self.ids.contains(&object.id)
                || !added.insert(object.id.as_str())
            {
                return Err(invalid("invalid_id", "Object IDs must be valid and unique"));
            }
            validate_transform(&object.transform)?;
        }
        check(bytes, triangles)?;
        if posed_vertices > MAX_POSED_VERTICES {
            return Err(crate::scene::error(
                "asset_limit",
                "Scene deformation budget exceeded",
                "Reduce the vertices of skinned instances",
            ));
        }
        self.ids.extend(added.into_iter().map(str::to_owned));
        self.bytes = bytes;
        self.triangles = triangles;
        self.posed_vertices = posed_vertices;
        Ok(())
    }

    pub fn remove(&mut self, object: &Object) {
        self.ids.remove(&object.id);
        let (count, extra, posed) = object
            .mesh
            .as_ref()
            .map_or((12, 0, 0), |id| self.meshes[id]);
        self.bytes -= charge(1, 0, 0) + extra;
        self.triangles -= count;
        self.posed_vertices -= posed;
    }
}
pub(super) fn validate_transform(t: &Transform) -> Result<()> {
    if !bounded(t.position, -1000., 1000.)
        || !bounded(t.rotation_degrees, -360., 360.)
        || !bounded(t.scale, 0.001, 100.)
    {
        return Err(invalid(
            "invalid_transform",
            "Check position, rotation and positive scale bounds",
        ));
    }
    Ok(())
}
