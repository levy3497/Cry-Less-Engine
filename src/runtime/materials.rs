//! Bounded local material data, independent of object names and meshes.
use serde::{Deserialize, Serialize};
pub const MAX_MATERIALS: usize = 4096;
pub const MAX_LAYERS: usize = 4;
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    #[default]
    Uv,
    WorldXz,
    WorldVertical,
}
fn unit() -> [f32; 2] {
    [1.; 2]
}
fn normal_limit() -> f32 {
    2.
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Layer {
    Checker {
        scale: [f32; 2],
        factor: f32,
    },
    Band {
        space: Space,
        axis: u8,
        center: f32,
        half_width: f32,
        #[serde(default)]
        mirrored: bool,
        rgb: [u8; 3],
    },
    Rect {
        space: Space,
        #[serde(default = "unit")]
        scale: [f32; 2],
        #[serde(default)]
        repeat: [bool; 2],
        min: [f32; 2],
        max: [f32; 2],
        #[serde(default)]
        clip: Option<[[f32; 2]; 2]>,
        #[serde(default = "normal_limit")]
        normal_y_max: f32,
        #[serde(default)]
        gap_x: f32,
        rgb: [u8; 3],
        #[serde(default)]
        gradient_to: Option<[u8; 3]>,
        #[serde(default)]
        unlit: bool,
    },
    Side {
        axis: u8,
        threshold: f32,
        positive_rgb: [u8; 3],
        negative_rgb: [u8; 3],
    },
    Edges {
        space: Space,
        scale: [f32; 2],
        lower_y: f32,
        uv_margin: f32,
        factor: f32,
        #[serde(default)]
        affect_unlit: bool,
    },
    Grid {
        space: Space,
        scale: [f32; 2],
        #[serde(default)]
        absolute: [bool; 2],
        width: [f32; 2],
        rgb: [u8; 3],
    },
}
fn bounded(v: f32, lo: f32, hi: f32) -> bool {
    (lo..=hi).contains(&v)
}
fn scale(v: [f32; 2]) -> bool {
    v.into_iter().all(|x| bounded(x, 0.001, 1000.))
}
fn rect(min: [f32; 2], max: [f32; 2]) -> bool {
    (0..2).all(|i| {
        bounded(min[i], -1000., 1000.) && bounded(max[i], -1000., 1000.) && min[i] < max[i]
    })
}
impl Layer {
    pub fn valid(&self) -> bool {
        match *self {
            Self::Checker { scale: s, factor } => scale(s) && bounded(factor, 0., 1.),
            Self::Band {
                axis,
                center,
                half_width,
                ..
            } => axis < 2 && bounded(center, -1000., 1000.) && bounded(half_width, 0.001, 1000.),
            Self::Rect {
                scale: s,
                min,
                max,
                clip,
                normal_y_max,
                gap_x,
                ..
            } => {
                scale(s)
                    && rect(min, max)
                    && clip.is_none_or(|[a, b]| rect(a, b))
                    && bounded(normal_y_max, 0., 2.)
                    && bounded(gap_x, 0., 1000.)
            }
            Self::Side {
                axis, threshold, ..
            } => axis < 3 && bounded(threshold, -1000., 1000.),
            Self::Edges {
                scale: s,
                lower_y,
                uv_margin,
                factor,
                ..
            } => {
                scale(s)
                    && bounded(lower_y, 0., 1.)
                    && bounded(uv_margin, 0., 0.5)
                    && bounded(factor, 0., 1.)
            }
            Self::Grid {
                scale: s, width, ..
            } => scale(s) && width.into_iter().all(|v| bounded(v, 0., 1.)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_data_reject_nonfinite_parameters_and_unknown_programs() {
        assert!(
            !Layer::Checker {
                scale: [f32::NAN, 1.],
                factor: 0.5
            }
            .valid()
        );
        assert!(
            !Layer::Band {
                space: Space::Uv,
                axis: 9,
                center: 0.,
                half_width: 0.1,
                mirrored: false,
                rgb: [1; 3]
            }
            .valid()
        );
        assert!(
            serde_json::from_str::<Layer>(
                r#"{"type":"checker","scale":[1,1],"factor":0.5,"code":"arbitrary"}"#
            )
            .is_err()
        );
        let mut state = super::super::Runtime::orbit().state;
        let finish = super::super::Finish {
            rgb: [0; 3],
            checker: true,
            cast: true,
            receive: true,
            unlit: false,
            layers: vec![
                Layer::Checker {
                    scale: [1.; 2],
                    factor: 0.5
                };
                MAX_LAYERS
            ],
        };
        state.environment = Some(Box::new(super::super::Environment {
            floor: true,
            palette: std::collections::BTreeMap::from([("too-many".into(), finish)]),
            assignments: Default::default(),
            derived: Default::default(),
        }));
        assert_eq!(state.validate().unwrap_err()["code"], "invalid_material");
    }
}
