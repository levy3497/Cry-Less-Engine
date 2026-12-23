use super::*;
use crate::runtime::{Mesh, Object, Operation, budget};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Batch {
    pub project_id: String,
    pub scene_id: String,
    pub expected_revision: String,
    #[serde(default, deserialize_with = "records")]
    objects: Vec<Object>,
    #[serde(default, deserialize_with = "crate::runtime::shapes::meshes")]
    meshes: Vec<Mesh>,
    #[serde(default)]
    extend: bool,
    keep_objects: Option<usize>,
    keep_meshes: Option<usize>,
}

// Writes f32 values as they were given; json!() alone would widen 0.1 to
// 0.10000000149011612. Parts a model supplies are left out.
fn stored(object: &Object) -> Value {
    let mut object = object.clone();
    if object.from_model {
        object.mesh = None;
    }
    let text = serde_json::to_string(&object).expect("validated object");
    serde_json::from_str(&text).expect("serialized object")
}

impl Session {
    /// Applies an edit and answers only with what it touched.
    pub(super) fn edit(&mut self, ops: Vec<Operation>) -> Result<Value> {
        let before = self.live.state.as_ref().unwrap();
        let mut ids: Vec<String> = Vec::new();
        let mut camera = false;
        for op in &ops {
            let id = match op {
                Operation::Add { object } => &object.id,
                Operation::Remove { id } | Operation::Transform { id, .. } => id,
                Operation::Camera { .. } => {
                    camera = true;
                    continue;
                }
            };
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        let next = before.edited(ops)?;
        let (mut changed, mut removed) = (Vec::new(), Vec::new());
        for id in ids {
            match next.objects.iter().find(|o| o.id == id) {
                Some(object) => changed.push(stored(object)),
                None if before.objects.iter().any(|o| o.id == id) => removed.push(id),
                None => {}
            }
        }
        let mut data = json!({"project_id":self.project,"scene_id":next.id,
            "changed":changed,"removed":removed});
        if camera {
            data["camera"] = json!(next.camera);
        }
        self.install(next);
        data["revision"] = json!(self.revision);
        Ok(data)
    }

    pub(super) fn batch(&mut self, b: Batch) -> Result<Value> {
        self.check_stopped(&b.project_id, &b.scene_id)?;
        self.check_revision(&b.scene_id, &b.expected_revision)?;
        let state = self.live.state.as_mut().unwrap();
        let resizing = b.keep_objects.is_some() || b.keep_meshes.is_some();
        if b.keep_objects.is_some_and(|n| n > state.objects.len())
            || b.keep_meshes.is_some_and(|n| n > state.meshes.len())
            || (b.extend && b.meshes.is_empty())
            || (!resizing && b.objects.is_empty() && b.meshes.is_empty())
        {
            return Err(invalid());
        }
        if state
            .program
            .as_ref()
            .is_some_and(|p| b.objects.iter().any(|o| p.sensors.contains(&o.id)))
        {
            return Err(crate::diagnostic::EngineError::InvalidProgram.into());
        }
        if !resizing
            && b.meshes.is_empty()
            && b.objects.iter().all(|o| {
                o.model.is_none()
                    && !matches!(
                        o.material,
                        Some(
                            crate::runtime::Material::FurShell | crate::runtime::Material::FurCards
                        )
                    )
            })
        {
            if self.index.is_none() {
                self.index = Some(budget::Index::build(state)?);
            }
            self.index.as_mut().unwrap().admit(&b.objects)?;
            state.objects.extend(b.objects);
        } else {
            if !state.resources.is_empty()
                && (b.keep_meshes.is_some()
                    || b.extend
                        && b.meshes
                            .iter()
                            .any(|m| state.resources.iter().any(|r| r.mesh == m.id)))
            {
                return Err(invalid());
            }
            if state.source_asset.is_some() && (!b.meshes.is_empty() || b.keep_meshes.is_some()) {
                return Err(error(
                    "immutable_asset",
                    "Imported geometry belongs to its catalog entry",
                    "Use an independent scene to build meshes",
                ));
            }
            let mut next = state.clone();
            if let Some(n) = b.keep_objects {
                next.objects.truncate(n);
            }
            if let Some(n) = b.keep_meshes {
                next.meshes.truncate(n);
            }
            if b.extend {
                let slots: std::collections::HashMap<_, _> = next
                    .meshes
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (m.id.clone(), i))
                    .collect();
                for m in b.meshes {
                    let i = slots.get(&m.id).ok_or_else(|| {
                        error("asset_not_found", "Unknown mesh", "Create the mesh first")
                    })?;
                    if m.triangles.is_empty() {
                        return Err(invalid());
                    }
                    next.meshes[*i].shape = None;
                    next.meshes[*i].triangles.extend(m.triangles);
                }
            } else {
                // Keep the same inline-then-bound ordering as snapshot resolution.
                let slot = next.meshes.len() - next.resources.len();
                next.meshes.splice(slot..slot, b.meshes);
            }
            next.objects.extend(b.objects);
            next.expand()?;
            next.validate()?;
            self.index = Some(budget::Index::build(&next)?);
            *state = next;
        }
        self.generation += 1;
        self.revision = format!("{}-{:x}", self.instance, self.generation);
        let index = self.index.as_ref().unwrap();
        Ok(
            json!({"scene_id":state.id,"revision":self.revision,"objects":state.objects.len(),"meshes":state.meshes.len(),"estimated_bytes":index.bytes,"triangles":index.triangles}),
        )
    }

    pub(super) fn page(&self, page: Page) -> Result<Value> {
        let Page {
            project_id,
            expected_revision: revision,
            offset,
            limit,
            mesh,
            catalog,
            ids,
            run_id,
        } = page;
        self.check(&project_id)?;
        let state = if let Some(id) = &run_id {
            self.check_run(id)?;
            self.live.rendered_state()
        } else {
            self.live.state.as_ref()
        }
        .ok_or_else(invalid)?;
        if let Some(r) = revision {
            self.check_revision(&state.id, &r)?;
        }
        if let Some(ids) = ids {
            if offset.is_some() || limit.is_some() || mesh.is_some() || catalog {
                return Err(invalid());
            }
            if !(1..=128).contains(&ids.len()) {
                return Err(invalid());
            }
            let objects = ids
                .iter()
                .map(|id| {
                    state
                        .objects
                        .iter()
                        .find(|o| &o.id == id)
                        .map(stored)
                        .ok_or_else(|| {
                            let mut e = error(
                                "not_found",
                                "Object ID does not exist",
                                "Page the objects to find IDs",
                            );
                            e["object_id"] = json!(id);
                            e
                        })
                })
                .collect::<Result<Vec<_>>>()?;
            let mut data = json!({"revision":self.revision,"scene_id":state.id,"objects":objects});
            if let Some(id) = run_id {
                data["run_id"] = json!(id);
                data["frame"] = json!(self.live.frame);
            }
            return Ok(data);
        }
        let (Some(offset), Some(limit)) = (offset, limit) else {
            return Err(invalid());
        };
        if !(1..=128).contains(&limit) || catalog && mesh.is_some() {
            return Err(invalid());
        }
        let mut data = json!({"revision":self.revision,"scene_id":state.id,"offset":offset,"camera":state.camera,"sun":state.sun});
        if let Some(id) = run_id {
            data["run_id"] = json!(id);
            data["frame"] = json!(self.live.frame);
        }
        let total = if let Some(id) = mesh {
            let m =
                state.meshes.iter().find(|m| m.id == id).ok_or_else(|| {
                    error("asset_not_found", "Unknown mesh", "Read the mesh catalog")
                })?;
            data["triangles"] = json!(
                m.triangles
                    .iter()
                    .skip(offset)
                    .take(limit)
                    .collect::<Vec<_>>()
            );
            m.triangles.len()
        } else if catalog {
            data["meshes"] = json!(state.asset_page(self.live.renderer.is_some(), offset, limit));
            state.meshes.len()
        } else {
            data["objects"] = json!(
                state
                    .objects
                    .iter()
                    .skip(offset)
                    .take(limit)
                    .map(stored)
                    .collect::<Vec<_>>()
            );
            state.objects.len()
        };
        if offset > total {
            return Err(invalid());
        }
        data["total"] = json!(total);
        data["next"] = json!((offset + limit < total).then_some(offset + limit));
        Ok(data)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Page {
    project_id: String,
    run_id: Option<String>,
    expected_revision: Option<String>,
    offset: Option<usize>,
    limit: Option<usize>,
    ids: Option<Vec<String>>,
    mesh: Option<String>,
    #[serde(default)]
    catalog: bool,
}
