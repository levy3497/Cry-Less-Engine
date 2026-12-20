use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize)]
pub struct Rig {
    pub joints: Vec<usize>,
    pub bind: Vec<[f32; 16]>,
    pub target: usize,
    pub keys: Vec<(f32, [f32; 4])>,
    #[serde(skip)]
    pub hierarchy: Vec<(usize, Option<usize>, Mat4)>,
}

impl Rig {
    pub fn valid(&self) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.joints.len() == self.bind.len()
            && self.joints.contains(&self.target)
            && self
                .joints
                .iter()
                .all(|j| seen.insert(j) && self.hierarchy.iter().any(|(n, _, _)| n == j))
            && self
                .bind
                .iter()
                .all(|m| Mat4::from_cols_array(m).inverse().is_finite())
            && self.keys.len() >= 2
            && self.keys[0].0 == 0.
            && self.keys.windows(2).all(|k| k[0].0 < k[1].0)
            && self.keys.iter().all(|(t, q)| {
                t.is_finite() && (Quat::from_array(*q).length_squared() - 1.).abs() < 0.0001
            })
    }
    fn palette(&self, time: f32) -> Vec<Mat4> {
        let i = self
            .keys
            .partition_point(|k| k.0 < time)
            .clamp(1, self.keys.len() - 1);
        let (a, u) = self.keys[i - 1];
        let (b, v) = self.keys[i];
        let rotation = Quat::from_array(u).normalize().slerp(
            Quat::from_array(v).normalize(),
            ((time - a) / (b - a)).clamp(0., 1.),
        );
        let mut world = vec![Mat4::IDENTITY; self.hierarchy.len()];
        for &(n, parent, mut local) in &self.hierarchy {
            if n == self.target {
                let (scale, _, translation) = local.to_scale_rotation_translation();
                local = Mat4::from_scale_rotation_translation(scale, rotation, translation);
            }
            world[n] = parent.map_or(local, |p| world[p] * local);
        }
        self.joints
            .iter()
            .zip(&self.bind)
            .map(|(&j, b)| world[j] * Mat4::from_cols_array(b))
            .collect()
    }
}
impl crate::model::Primitive {
    pub fn pose(&self, t: f32) -> Option<Vec<[f32; 8]>> {
        let matrices = self.rig.as_ref()?.palette(t);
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
                v[4..7].copy_from_slice(&normal.try_normalize()?.to_array());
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
            target: 1,
            keys: vec![
                (0., Quat::IDENTITY.to_array()),
                (
                    1.,
                    Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
                ),
            ],
            hierarchy: vec![
                (0, None, Mat4::IDENTITY),
                (1, Some(0), Mat4::from_translation(Vec3::Y)),
            ],
        };
        assert!(r.valid());
        let tip = |t| r.palette(t)[1].transform_point3(2. * Vec3::Y);
        let first = tip(0.);
        assert!(tip(0.5).abs_diff_eq(Vec3::new(-0.70710677, 1.7071068, 0.), 0.00001));
        assert!(tip(1.).abs_diff_eq(Vec3::new(-1., 1., 0.), 0.00001));
        assert_eq!(first, tip(0.));
        r.keys[1].0 = 0.;
        assert!(!r.valid());
    }
}
