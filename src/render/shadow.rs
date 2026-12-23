use super::*;

// Include a rotation-invariant sphere for each scaled mesh and its floor projection.
pub(super) fn bounds(state: &State) -> [u8; 16] {
    bounds_animated(state, &[])
}

pub(super) fn bounds_animated(state: &State, tracks: &[PoseTrack]) -> [u8; 16] {
    let mut poses = tracks.iter().peekable();
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let direction = state.sun.as_ref().unwrap().direction;
    let length = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let dir = direction.map(|x| x / length(direction));
    let slots = state
        .meshes
        .iter()
        .map(|m| (&m.id, m))
        .collect::<std::collections::HashMap<_, _>>();
    for (index, obj) in state.objects.iter().enumerate() {
        let t = &obj.transform;
        let posed = poses.next_if(|track| track.object == index);
        let radius = if let Some(track) = posed {
            track.radius.get() * t.scale.into_iter().fold(0., f32::max)
        } else {
            match &obj.mesh {
                None => length(t.scale),
                Some(id) => slots[id]
                    .triangles
                    .iter()
                    .flatten()
                    .map(|v| length(std::array::from_fn(|i| v[i] * t.scale[i])))
                    .fold(0., f32::max),
            }
        };
        let distance = if dir[1] < -0.001 {
            ((t.position[1] + 1. + radius) / -dir[1]).max(0.)
        } else {
            0.
        };
        for i in 0..3 {
            let start = t.position[i];
            let end = start + dir[i] * distance;
            lo[i] = lo[i].min(start.min(end) - radius);
            hi[i] = hi[i].max(start.max(end) + radius);
        }
    }
    if state.objects.is_empty() {
        return vector([0.; 3], 1.);
    }
    let center = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
    let radius = length(std::array::from_fn(|i| hi[i] - lo[i])) * 0.51;
    vector(center, radius.max(0.01))
}

pub(super) struct Shadow {
    pub(super) view: TextureView,
    pass: Option<(RenderPipeline, BindGroup)>,
}

impl Shadow {
    pub(super) fn new(
        device: &Device,
        module: &ShaderModule,
        uniform: &Buffer,
        positions: &Buffer,
        materials: &Buffer,
        texels: &Buffer,
        enabled: bool,
    ) -> Result<Self> {
        let size = if enabled { 1024 } else { 1 };
        let format = TextureFormat::Depth32Float;
        let view = texture(
            device,
            Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            format,
            TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        if !enabled {
            return Ok(Self { view, pass: None });
        }
        let scope = device.push_error_scope(ErrorFilter::Validation);
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("sun depth"),
            layout: None,
            vertex: VertexState {
                module,
                entry_point: Some("depth_vs"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module,
                entry_point: Some("depth_fs"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            primitive: Default::default(),
            depth_stencil: Some(DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: DepthBiasState {
                    constant: 2,
                    slope_scale: 1.,
                    clamp: 0.,
                },
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            return Err(error("pipeline", e, "Check sun depth shader"));
        }
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("sun depth"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 6,
                    resource: texels.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 5,
                    resource: materials.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: positions.as_entire_binding(),
                },
            ],
        });
        Ok(Self {
            view,
            pass: Some((pipeline, group)),
        })
    }

    pub(super) fn encode(&self, enc: &mut CommandEncoder, geometry: &Geometry, coats: &[Coat]) {
        let Some((pipeline, group)) = &self.pass else {
            return;
        };
        let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        for (range, instance) in &geometry.draws {
            let mut vertices = range.clone();
            if instance.start == 0 {
                vertices.start = vertices.start.max(3);
            }
            if !vertices.is_empty() {
                geometry.draw(&mut pass, vertices, instance.clone());
            }
        }
        for coat in coats.iter().filter(|c| c.layers > 0) {
            let layer = if coat.cards { 4 } else { coat.layers.min(2) };
            let inst =
                instance_id(geometry.count, coat.object, layer).expect("validated coat slot");
            if coat.cards {
                pass.draw(
                    coat.vertices.start * 6..coat.vertices.end * 6,
                    inst..inst + 1,
                );
            } else {
                geometry.draw(&mut pass, coat.indices.clone(), inst..inst + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_volume_includes_current_skin_pose() {
        let bytes = include_bytes!("../../examples/projects/clips/assets/triangles.glb");
        let (mut state, _) =
            crate::model::build("clips", crate::import::decode_fixture(bytes)).unwrap();
        state.sun = Some(crate::runtime::Sun {
            direction: [0., -1., 0.],
            color: [1.; 3],
            intensity: 1.,
            shadows: true,
        });
        let mesh = state.meshes[0].primitive.as_ref().unwrap();
        let vertices = mesh.pose(Some(1), 1.).unwrap();
        let radius = vertices
            .iter()
            .map(|v| glam::Vec3::from_slice(v).length())
            .fold(0., f32::max);
        let track = PoseTrack {
            object: 0,
            id: "body".into(),
            radius: radius.into(),
            source: mesh.clone(),
            offset: 0,
            tag: 1.,
            phase: 0,
            rate: 1.,
            clip: 1,
            mode: crate::animation::PlaybackMode::Once,
        };
        let posed = bounds_animated(&state, &[track]);
        let rest = bounds(&state);
        let light_radius = |v: [u8; 16]| f32::from_le_bytes(v[12..].try_into().unwrap());
        assert!(light_radius(posed) > light_radius(rest));
    }
}
