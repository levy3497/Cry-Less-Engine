//! Binary glTF models: loaded from bytes compiled into the game, posed on the CPU.

use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Draws a loaded model instead of the object's `Shape`. Get one from
/// `World::load_model`; `play` picks a clip, and the engine advances `time`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Model {
    pub asset: usize,
    pub clip: Option<String>,
    /// Seconds into the clip.
    pub time: f32,
    pub speed: f32,
    pub looping: bool,
    pub scale: f32,
    /// From `Pos` to the model's origin, usually its feet.
    pub offset: [f32; 3],
}

impl Model {
    pub(crate) fn new(asset: usize) -> Self {
        Self {
            asset,
            clip: None,
            time: 0.0,
            speed: 1.0,
            looping: true,
            scale: 1.0,
            offset: [0.0; 3],
        }
    }

    /// Starts a clip from its beginning. A clip without a name is its number: "0".
    pub fn play(mut self, clip: &str) -> Self {
        self.clip = Some(clip.to_owned());
        self.time = 0.0;
        self
    }
}

/// Turns a model around the vertical axis; 0 keeps it as authored.
// shortcut: colliders stay axis aligned, so this only changes what is drawn.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Yaw(pub f32);

#[derive(Clone, Copy)]
pub(crate) struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
    pub color: [f32; 4],
    joints: [u16; 4],
    weights: [f32; 4],
}

pub(crate) struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub(crate) struct Part {
    node: usize,
    skin: Option<usize>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    /// Index into `Asset::images`.
    pub image: Option<usize>,
}

enum Values {
    Translation(Vec<Vec3>),
    Rotation(Vec<Quat>),
    Scale(Vec<Vec3>),
}

struct Track {
    node: usize,
    step: bool,
    times: Vec<f32>,
    values: Values,
}

pub(crate) struct Clip {
    pub name: String,
    pub duration: f32,
    tracks: Vec<Track>,
}

pub(crate) struct Asset {
    /// Parents come before children.
    order: Vec<(usize, Option<usize>)>,
    rest: Vec<(Vec3, Quat, Vec3)>,
    /// Joint nodes and their inverse bind matrices.
    skins: Vec<Vec<(usize, Mat4)>>,
    pub parts: Vec<Part>,
    pub images: Vec<Image>,
    pub clips: Vec<Clip>,
}

/// glTF colors are linear; the engine writes colors as they should look.
fn srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

pub(crate) fn load(bytes: &[u8]) -> Result<Arc<Asset>, String> {
    let (doc, buffers, images) = gltf::import_slice(bytes).map_err(|e| e.to_string())?;
    let data = |b: gltf::Buffer| buffers.get(b.index()).map(|d| d.0.as_slice());

    let mut order = vec![];
    let mut stack: Vec<_> = doc
        .nodes()
        .filter(|n| {
            !doc.nodes()
                .any(|p| p.children().any(|c| c.index() == n.index()))
        })
        .map(|n| (n, None))
        .collect();
    while let Some((node, parent)) = stack.pop() {
        order.push((node.index(), parent));
        stack.extend(node.children().map(|c| (c, Some(node.index()))));
        if order.len() > doc.nodes().len() {
            return Err("the node tree has a cycle".into());
        }
    }
    let rest = doc
        .nodes()
        .map(|n| {
            let (t, r, s) = n.transform().decomposed();
            (Vec3::from(t), Quat::from_array(r), Vec3::from(s))
        })
        .collect();
    let skins: Vec<Vec<(usize, Mat4)>> = doc
        .skins()
        .map(|skin| {
            let mut binds = skin
                .reader(data)
                .read_inverse_bind_matrices()
                .into_iter()
                .flatten();
            skin.joints()
                .map(|j| {
                    let bind = binds.next().map(|m| Mat4::from_cols_array_2d(&m));
                    (j.index(), bind.unwrap_or(Mat4::IDENTITY))
                })
                .collect()
        })
        .collect();

    let mut parts = vec![];
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let skin = node.skin().map(|s| s.index());
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles {
                return Err("only triangle meshes are supported".into());
            }
            let reader = primitive.reader(data);
            let positions: Vec<Vec3> = reader
                .read_positions()
                .ok_or("a mesh has no positions")?
                .map(Vec3::from)
                .collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..positions.len() as u32).collect(),
            };
            if indices.iter().any(|&i| i as usize >= positions.len()) {
                return Err("a mesh index is out of range".into());
            }
            let material = primitive.material().pbr_metallic_roughness();
            let [r, g, b, a] = material.base_color_factor();
            let mut vertices: Vec<Vertex> = positions
                .iter()
                .map(|&position| Vertex {
                    position,
                    normal: Vec3::ZERO,
                    uv: [0.0; 2],
                    color: [r, g, b, a],
                    joints: [0; 4],
                    weights: [0.0; 4],
                })
                .collect();
            if let Some(normals) = reader.read_normals() {
                for (v, n) in vertices.iter_mut().zip(normals) {
                    v.normal = n.into();
                }
            } else {
                for t in indices.as_chunks::<3>().0 {
                    let [a, b, c] = [0, 1, 2].map(|i| positions[t[i] as usize]);
                    for &i in t {
                        vertices[i as usize].normal += (b - a).cross(c - a);
                    }
                }
            }
            if let Some(uvs) = reader.read_tex_coords(0) {
                for (v, uv) in vertices.iter_mut().zip(uvs.into_f32()) {
                    v.uv = uv;
                }
            }
            if let Some(colors) = reader.read_colors(0) {
                for (v, c) in vertices.iter_mut().zip(colors.into_rgba_f32()) {
                    v.color = std::array::from_fn(|i| v.color[i] * c[i]);
                }
            }
            for v in &mut vertices {
                let [r, g, b, a] = v.color;
                v.color = [srgb(r), srgb(g), srgb(b), a];
            }
            if let Some(skin) = skin {
                let (Some(joints), Some(weights)) = (reader.read_joints(0), reader.read_weights(0))
                else {
                    return Err("a skinned mesh has no joints and weights".into());
                };
                let both = joints.into_u16().zip(weights.into_f32());
                for (v, (joints, weights)) in vertices.iter_mut().zip(both) {
                    if joints.iter().any(|&j| j as usize >= skins[skin].len()) {
                        return Err("a joint index is out of range".into());
                    }
                    let sum: f32 = weights.iter().sum();
                    v.joints = joints;
                    v.weights = weights.map(|w| w / sum.max(f32::EPSILON));
                }
            }
            parts.push(Part {
                node: node.index(),
                skin,
                vertices,
                indices,
                image: material
                    .base_color_texture()
                    .map(|t| t.texture().source().index()),
            });
        }
    }
    if parts.is_empty() {
        return Err("the file has no mesh".into());
    }

    let images = images
        .into_iter()
        .map(|image| {
            use gltf::image::Format;
            let rgba = match image.format {
                Format::R8G8B8A8 => image.pixels,
                Format::R8G8B8 => image
                    .pixels
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .flat_map(|p| [p[0], p[1], p[2], 255])
                    .collect(),
                other => return Err(format!("texture format {other:?}; use 8-bit PNG or JPEG")),
            };
            Ok(Image {
                width: image.width,
                height: image.height,
                rgba,
            })
        })
        .collect::<Result<_, String>>()?;

    let mut clips = vec![];
    for (number, animation) in doc.animations().enumerate() {
        let mut tracks = vec![];
        let mut duration = 0.0f32;
        for channel in animation.channels() {
            use gltf::animation::Interpolation;
            use gltf::animation::util::ReadOutputs;
            let reader = channel.reader(data);
            let times: Vec<f32> = reader.read_inputs().ok_or("a clip has no times")?.collect();
            let interpolation = channel.sampler().interpolation();
            // shortcut: cubic splines play as straight lines between their keys.
            let (stride, skip) = match interpolation {
                Interpolation::CubicSpline => (3, 1),
                _ => (1, 0),
            };
            fn pick<T>(all: impl Iterator<Item = T>, skip: usize, stride: usize) -> Vec<T> {
                all.skip(skip).step_by(stride).collect()
            }
            let values = match reader.read_outputs().ok_or("a clip has no values")? {
                ReadOutputs::Translations(v) => {
                    Values::Translation(pick(v.map(Vec3::from), skip, stride))
                }
                ReadOutputs::Rotations(v) => Values::Rotation(pick(
                    v.into_f32().map(|q| Quat::from_array(q).normalize()),
                    skip,
                    stride,
                )),
                ReadOutputs::Scales(v) => Values::Scale(pick(v.map(Vec3::from), skip, stride)),
                ReadOutputs::MorphTargetWeights(_) => continue,
            };
            let count = match &values {
                Values::Translation(v) | Values::Scale(v) => v.len(),
                Values::Rotation(v) => v.len(),
            };
            if times.is_empty() || count != times.len() {
                return Err("a clip has a different number of times and values".into());
            }
            duration = duration.max(times[times.len() - 1]);
            tracks.push(Track {
                node: channel.target().node().index(),
                step: interpolation == Interpolation::Step,
                times,
                values,
            });
        }
        clips.push(Clip {
            name: animation
                .name()
                .map_or_else(|| number.to_string(), str::to_owned),
            duration,
            tracks,
        });
    }

    Ok(Arc::new(Asset {
        order,
        rest,
        skins,
        parts,
        images,
        clips,
    }))
}

impl Asset {
    pub fn clip(&self, name: &str) -> Option<&Clip> {
        self.clips.iter().find(|c| c.name == name)
    }

    /// The triangles of every part at `time`, in model space.
    pub fn pose(&self, clip: Option<&str>, time: f32) -> Vec<Vec<Vertex>> {
        let mut local = self.rest.clone();
        for track in clip
            .and_then(|c| self.clip(c))
            .into_iter()
            .flat_map(|c| &c.tracks)
        {
            let after = track.times.partition_point(|t| *t <= time);
            let a = after.saturating_sub(1);
            let b = after.min(track.times.len() - 1);
            let span = track.times[b] - track.times[a];
            let mix = if track.step || span <= 0.0 {
                0.0
            } else {
                ((time - track.times[a]) / span).clamp(0.0, 1.0)
            };
            let (t, r, s) = &mut local[track.node];
            match &track.values {
                Values::Translation(v) => *t = v[a].lerp(v[b], mix),
                Values::Rotation(v) => *r = v[a].slerp(v[b], mix),
                Values::Scale(v) => *s = v[a].lerp(v[b], mix),
            }
        }
        let mut global = vec![Mat4::IDENTITY; local.len()];
        for &(node, parent) in &self.order {
            let (t, r, s) = local[node];
            let parent = parent.map_or(Mat4::IDENTITY, |p| global[p]);
            global[node] = parent * Mat4::from_scale_rotation_translation(s, r, t);
        }
        self.parts
            .iter()
            .map(|part| {
                let joints: Option<Vec<Mat4>> = part.skin.map(|skin| {
                    self.skins[skin]
                        .iter()
                        .map(|&(node, bind)| global[node] * bind)
                        .collect()
                });
                part.indices
                    .iter()
                    .map(|&i| {
                        let mut v = part.vertices[i as usize];
                        let matrix = match &joints {
                            Some(joints) => (0..4).fold(Mat4::ZERO, |sum, i| {
                                sum + joints[v.joints[i] as usize] * v.weights[i]
                            }),
                            None => global[part.node],
                        };
                        v.position = matrix.transform_point3(v.position);
                        v.normal = matrix.transform_vector3(v.normal).normalize_or_zero();
                        v
                    })
                    .collect()
            })
            .collect()
    }
}
