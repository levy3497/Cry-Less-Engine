use super::*;
use crate::runtime::{Mesh, Object, budget};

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

impl Session {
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
                    .map(|object| {
                        let mut object = object.clone();
                        if object.from_model {
                            object.mesh = None;
                        }
                        object
                    })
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
    offset: usize,
    limit: usize,
    mesh: Option<String>,
    #[serde(default)]
    catalog: bool,
}
