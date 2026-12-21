//! One immutable GPU table per run; instances carry only a stable material index.
use super::*;
use crate::runtime::{
    Finish,
    materials::{Layer, Space},
};
use std::collections::BTreeMap;
pub(super) const STRIDE: usize = 416;
pub(super) fn indices(state: &State) -> BTreeMap<String, u32> {
    state
        .environment
        .iter()
        .flat_map(|e| e.palette.keys())
        .enumerate()
        .map(|(i, key)| (key.clone(), i as u32 + 4))
        .collect()
}
pub(super) fn index(
    indices: &BTreeMap<String, u32>,
    state: &State,
    obj: &Object,
    style: f32,
) -> u32 {
    state
        .environment
        .as_ref()
        .and_then(|e| e.assignments.get(&obj.id))
        .map_or_else(
            || match style as u32 {
                9 => 1,
                10 => 2,
                11 => 3,
                _ => 0,
            },
            |key| indices[key],
        )
}
fn rgba(rgb: [u8; 3], a: f32) -> [f32; 4] {
    [
        rgb[0] as f32 / 255.,
        rgb[1] as f32 / 255.,
        rgb[2] as f32 / 255.,
        a,
    ]
}
fn space(space: Space) -> f32 {
    match space {
        Space::Uv => 0.,
        Space::WorldXz => 1.,
        Space::WorldVertical => 2.,
    }
}
fn layer(layer: &Layer) -> [[f32; 4]; 6] {
    let mut rows = [[0.; 4]; 6];
    match *layer {
        Layer::Checker { scale, factor } => {
            rows[0] = [0., scale[0], scale[1], 0.];
            rows[4][3] = 1.;
            rows[5][0] = factor;
        }
        Layer::Band {
            space: s,
            axis,
            center,
            half_width,
            mirrored,
            rgb,
        } => {
            rows[0] = [space(s), 1., 1., 0.];
            rows[3] = rgba(rgb, 0.);
            rows[4][3] = 2.;
            rows[5] = [axis as f32, center, half_width, f32::from(mirrored)];
        }
        Layer::Rect {
            space: s,
            scale,
            repeat,
            min,
            max,
            clip,
            normal_y_max,
            gap_x,
            rgb,
            gradient_to,
            unlit,
        } => {
            rows[0] = [
                space(s),
                scale[0],
                scale[1],
                u32::from(repeat[0]) as f32 + 2. * u32::from(repeat[1]) as f32,
            ];
            rows[1] = [min[0], min[1], max[0], max[1]];
            let [lo, hi] = clip.unwrap_or([[-1.0e20; 2], [1.0e20; 2]]);
            rows[2] = [lo[0], lo[1], hi[0], hi[1]];
            rows[3] = rgba(rgb, f32::from(unlit));
            rows[4] = rgba(gradient_to.unwrap_or(rgb), 3.);
            rows[5] = [normal_y_max, gap_x, f32::from(gradient_to.is_some()), 0.];
        }
        Layer::Side {
            axis,
            threshold,
            positive_rgb,
            negative_rgb,
        } => {
            rows[3] = rgba(positive_rgb, 0.);
            rows[4] = rgba(negative_rgb, 4.);
            rows[5] = [axis as f32, threshold, 0., 0.];
        }
        Layer::Edges {
            space: s,
            scale,
            lower_y,
            uv_margin,
            factor,
            affect_unlit,
        } => {
            rows[0] = [space(s), scale[0], scale[1], 0.];
            rows[4][3] = 5.;
            rows[5] = [lower_y, uv_margin, factor, f32::from(affect_unlit)];
        }
        Layer::Grid {
            space: s,
            scale,
            absolute,
            width,
            rgb,
        } => {
            rows[0] = [space(s), scale[0], scale[1], 0.];
            rows[3] = rgba(rgb, 0.);
            rows[4][3] = 6.;
            rows[5] = [
                width[0],
                width[1],
                f32::from(absolute[0]),
                f32::from(absolute[1]),
            ];
        }
    }
    rows
}
fn append(bytes: &mut Vec<u8>, finish: &Finish) {
    let mut layers = vec![];
    if finish.checker {
        layers.push(Layer::Checker {
            scale: [8.; 2],
            factor: 0.6,
        });
    }
    layers.extend(finish.layers.clone());
    for value in rgba(finish.rgb, f32::from(finish.unlit)) {
        bytes.extend(value.to_le_bytes());
    }
    for value in [
        u32::from(finish.cast),
        u32::from(finish.receive),
        layers.len() as u32,
        0,
    ] {
        bytes.extend(value.to_le_bytes());
    }
    for i in 0..4 {
        for row in layers.get(i).map_or([[0.; 4]; 6], layer) {
            for value in row {
                bytes.extend(value.to_le_bytes());
            }
        }
    }
}
pub(super) fn bytes(state: &State) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(
        STRIDE * (4 + state.environment.as_ref().map_or(0, |e| e.palette.len())),
    );
    append(
        &mut bytes,
        &Finish {
            rgb: [255; 3],
            checker: false,
            cast: true,
            receive: true,
            unlit: false,
            layers: vec![],
        },
    );
    for style in [9, 10, 11] {
        append(
            &mut bytes,
            &crate::runtime::materials::legacy(style).unwrap(),
        );
    }
    if let Some(env) = &state.environment {
        for finish in env.palette.values() {
            append(&mut bytes, finish);
        }
    }
    bytes
}
pub(super) fn buffer(device: &Device, queue: &Queue, state: &State) -> Result<Buffer> {
    let bytes = bytes(state);
    if bytes.len() as u64
        > device
            .limits()
            .max_storage_buffer_binding_size
            .min(device.limits().max_buffer_size)
    {
        return Err(error(
            "graphics_limit",
            "Material table exceeds device limits",
            "Reduce local material definitions",
        ));
    }
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("local materials"),
        size: bytes.len() as u64,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&buffer, 0, &bytes);
    Ok(buffer)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_material_table_has_fixed_stride_and_valid_legacy_data() {
        let state = crate::runtime::Runtime::orbit().state;
        assert_eq!(bytes(&state).len(), 4 * STRIDE);
        for style in [9, 10, 11] {
            let m = crate::runtime::materials::legacy(style).unwrap();
            assert!(m.layers.len() <= 4 && m.layers.iter().all(Layer::valid));
        }
    }
}
