use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Deserialize)]
pub struct Rig {
    pub joints: Vec<usize>,
    pub bind: Vec<[f32; 16]>,
    pub clips: Vec<Clip>,
    #[serde(skip)]
    pub hierarchy: Vec<(usize, Option<usize>, Mat4)>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct Clip {
    pub name: Option<String>,
    tracks: Vec<Track>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct Track {
    target: usize,
    times: Vec<f32>,
    #[serde(flatten)]
    channel: Channel,
}

#[derive(Clone, PartialEq, Deserialize)]
#[serde(tag = "path", content = "values", rename_all = "snake_case")]
enum Channel {
    Rotation(Vec<[f32; 4]>),
    Translation(Vec<[f32; 3]>),
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ClipId {
    Index(usize),
    Name(String),
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackMode {
    Once,
    Loop,
    #[default]
    PingPong,
    Rest,
}

impl PlaybackMode {
    pub fn is_default(&self) -> bool {
        *self == Self::PingPong
    }
    pub fn time(self, elapsed: f64, duration: f32) -> f32 {
        let duration = f64::from(duration);
        if duration == 0. {
            return 0.;
        }
        match self {
            Self::Once => elapsed.min(duration) as f32,
            Self::Loop => elapsed.rem_euclid(duration) as f32,
            Self::PingPong => {
                (duration - (elapsed.rem_euclid(2. * duration) - duration).abs()) as f32
            }
            Self::Rest => 0.,
        }
    }
}

impl Track {
    fn valid(&self) -> bool {
        let count = match &self.channel {
            Channel::Rotation(v) => v
                .iter()
                .all(|q| (Quat::from_array(*q).length_squared() - 1.).abs() < 0.0001)
                .then_some(v.len()),
            Channel::Translation(v) => v
                .iter()
                .flatten()
                .all(|x| (-1000. ..=1000.).contains(x))
                .then_some(v.len()),
        };
        count == Some(self.times.len())
            && (1..=4096).contains(&self.times.len())
            && self.times.iter().all(|t| (0. ..=3600.).contains(t))
            && self.times.windows(2).all(|w| w[0] < w[1])
    }

    fn sample(&self, time: f32) -> (usize, usize, f32) {
        let b = self.times.partition_point(|t| *t < time);
        let last = self.times.len() - 1;
        if b == 0 || b > last {
            let edge = b.min(last);
            return (edge, edge, 0.);
        }
        let a = b - 1;
        (
            a,
            b,
            (time - self.times[a]) / (self.times[b] - self.times[a]),
        )
    }
}

impl Clip {
    pub fn duration(&self) -> f32 {
        self.tracks
            .iter()
            .map(|track| *track.times.last().unwrap())
            .fold(0., f32::max)
    }
}

impl Rig {
    pub fn clip_index(&self, id: &ClipId) -> Option<usize> {
        match id {
            ClipId::Index(index) => (*index < self.clips.len()).then_some(*index),
            ClipId::Name(name) => self
                .clips
                .iter()
                .position(|clip| clip.name.as_ref() == Some(name)),
        }
    }

    pub fn key_count(&self) -> usize {
        self.clips
            .iter()
            .flat_map(|clip| &clip.tracks)
            .map(|track| track.times.len())
            .sum()
    }

    pub fn valid(&self) -> bool {
        let mut joints = HashSet::new();
        let mut names = HashSet::new();
        (1..=128).contains(&self.joints.len())
            && self.joints.len() == self.bind.len()
            && self
                .joints
                .iter()
                .all(|j| joints.insert(j) && *j < self.hierarchy.len())
            && self
                .bind
                .iter()
                .all(|m| Mat4::from_cols_array(m).inverse().is_finite())
            && (1..=16).contains(&self.clips.len())
            && self.key_count() <= 8192
            && self.clips.iter().all(|clip| {
                let mut targets = HashSet::new();
                clip.name.as_ref().is_none_or(|name| {
                    (1..=64).contains(&name.len())
                        && !name.chars().any(char::is_control)
                        && names.insert(name)
                }) && (1..=64).contains(&clip.tracks.len())
                    && clip.tracks.iter().all(|track| {
                        let kind = std::mem::discriminant(&track.channel);
                        joints.contains(&track.target)
                            && targets.insert((track.target, kind))
                            && track.valid()
                    })
            })
    }

    fn palette(&self, clip: Option<usize>, time: f32) -> Vec<Mat4> {
        let mut overrides = vec![(None, None); self.hierarchy.len()];
        if let Some(index) = clip {
            for track in &self.clips[index].tracks {
                let (a, b, t) = track.sample(time);
                let (rotation, translation) = &mut overrides[track.target];
                match &track.channel {
                    Channel::Rotation(v) => {
                        *rotation = Some(
                            Quat::from_array(v[a])
                                .normalize()
                                .slerp(Quat::from_array(v[b]).normalize(), t),
                        )
                    }
                    Channel::Translation(v) => {
                        *translation = Some(Vec3::from_array(v[a]).lerp(Vec3::from_array(v[b]), t))
                    }
                }
            }
        }
        let mut world = vec![Mat4::IDENTITY; self.hierarchy.len()];
        for &(node, parent, mut local) in &self.hierarchy {
            let (rotation, translation) = overrides[node];
            if rotation.is_some() || translation.is_some() {
                let (scale, r, t) = local.to_scale_rotation_translation();
                local = Mat4::from_scale_rotation_translation(
                    scale,
                    rotation.unwrap_or(r),
                    translation.unwrap_or(t),
                );
            }
            world[node] = parent.map_or(local, |p| world[p] * local);
        }
        self.joints
            .iter()
            .zip(&self.bind)
            .map(|(&j, b)| world[j] * Mat4::from_cols_array(b))
            .collect()
    }
}

impl crate::model::Primitive {
    pub fn pose(&self, clip: Option<usize>, t: f32) -> Option<Vec<[f32; 8]>> {
        let matrices = self.rig.as_ref()?.palette(clip, t);
        let normals: Vec<_> = matrices.iter().map(|m| m.inverse().transpose()).collect();
        self.vertices
            .iter()
            .zip(&self.influences)
            .map(|(&mut_v, (j, w))| {
                let mut v = mut_v;
                let mut pos = Vec3::ZERO;
                let mut normal = Vec3::ZERO;
                for i in 0..4 {
                    let slot = j[i] as usize;
                    pos += matrices[slot].transform_point3(Vec3::from_slice(&v)) * w[i];
                    normal += normals[slot].transform_vector3(Vec3::from_slice(&v[4..])) * w[i];
                }
                if !pos.is_finite() {
                    return None;
                }
                v[..3].copy_from_slice(&pos.to_array());
                // Opposing influences can cancel. Use the strongest
                // influence as a stable normal at that exact sample.
                let unit = normal.try_normalize().or_else(|| {
                    let i = (0..4).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap();
                    normals[j[i] as usize]
                        .transform_vector3(Vec3::from_slice(&v[4..]))
                        .try_normalize()
                })?;
                v[4..7].copy_from_slice(&unit.to_array());
                Some(v)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_linear_poses() {
        let mut r = Rig {
            joints: vec![0, 1],
            bind: vec![
                Mat4::IDENTITY.to_cols_array(),
                Mat4::from_translation(-Vec3::Y).to_cols_array(),
            ],
            clips: vec![
                Clip {
                    name: Some("turn".into()),
                    tracks: vec![Track {
                        target: 1,
                        times: vec![0., 1.],
                        channel: Channel::Rotation(vec![
                            Quat::IDENTITY.to_array(),
                            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
                        ]),
                    }],
                },
                Clip {
                    name: Some("reach".into()),
                    tracks: vec![
                        Track {
                            target: 0,
                            times: vec![0., 1.],
                            channel: Channel::Translation(vec![[0.; 3], [4., 0., 0.]]),
                        },
                        Track {
                            target: 1,
                            times: vec![0., 1.],
                            channel: Channel::Translation(vec![[0., 1., 0.], [0., 3., 0.]]),
                        },
                    ],
                },
            ],
            hierarchy: vec![
                (0, None, Mat4::IDENTITY),
                (1, Some(0), Mat4::from_translation(Vec3::Y)),
            ],
        };
        assert!(r.valid());
        let tip = |t| r.palette(Some(0), t)[1].transform_point3(2. * Vec3::Y);
        let first = tip(0.);
        assert!(tip(0.5).abs_diff_eq(Vec3::new(-0.70710677, 1.7071068, 0.), 0.00001));
        assert!(tip(1.).abs_diff_eq(Vec3::new(-1., 1., 0.), 0.00001));
        assert_eq!(first, tip(0.));
        assert_eq!(r.clip_index(&ClipId::Name("reach".into())), Some(1));
        assert_eq!(
            r.palette(Some(1), 0.5)[1].transform_point3(2. * Vec3::Y),
            Vec3::new(2., 3., 0.)
        );
        assert_eq!(
            r.palette(None, 0.5)[1].transform_point3(2. * Vec3::Y),
            2. * Vec3::Y
        );
        assert_eq!(PlaybackMode::Once.time(1.75, 1.), 1.);
        assert_eq!(PlaybackMode::Loop.time(1.75, 1.), 0.75);
        assert_eq!(PlaybackMode::PingPong.time(1.75, 1.), 0.25);
        r.clips[0].tracks[0].times[1] = 0.;
        assert!(!r.valid());
    }
}
