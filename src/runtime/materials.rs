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

// Explicit compatibility conversion. New projects can author these same data.
pub fn legacy(style: u32) -> Option<super::Finish> {
    use Layer::*;
    use Space::*;
    let (rgb, layers) = match style {
        9 => (
            [41, 57, 79],
            vec![
                Band {
                    space: WorldXz,
                    axis: 0,
                    center: 1.96,
                    half_width: 0.034,
                    mirrored: true,
                    rgb: [255, 171, 46],
                },
                Rect {
                    space: WorldXz,
                    scale: [2., 1.],
                    repeat: [true, false],
                    min: [0., -3.12],
                    max: [0.58, -1.68],
                    clip: Some([[-1.78, -3.12], [1.78, -1.68]]),
                    normal_y_max: 2.,
                    gap_x: 0.,
                    rgb: [209, 224, 232],
                    gradient_to: None,
                    unlit: false,
                },
            ],
        ),
        10 => (
            [140, 153, 163],
            vec![Grid {
                space: WorldXz,
                scale: [1.4, 1.],
                absolute: [true, false],
                width: [0.018; 2],
                rgb: [69, 87, 99],
            }],
        ),
        11 => (
            [94, 163, 173],
            vec![
                Side {
                    axis: 0,
                    threshold: 0.,
                    positive_rgb: [232, 130, 79],
                    negative_rgb: [94, 163, 173],
                },
                Rect {
                    space: WorldVertical,
                    scale: [1., 0.8],
                    repeat: [true; 2],
                    min: [0.16, 0.25],
                    max: [0.84, 0.85],
                    clip: None,
                    normal_y_max: 0.5,
                    gap_x: 0.,
                    rgb: [16, 38, 60],
                    gradient_to: None,
                    unlit: false,
                },
                Rect {
                    space: WorldVertical,
                    scale: [1., 0.8],
                    repeat: [true; 2],
                    min: [0.16, 0.3],
                    max: [0.84, 0.8],
                    clip: None,
                    normal_y_max: 0.5,
                    gap_x: 0.022,
                    rgb: [33, 71, 99],
                    gradient_to: Some([115, 181, 199]),
                    unlit: true,
                },
                Edges {
                    space: WorldVertical,
                    scale: [1., 0.8],
                    lower_y: 0.055,
                    uv_margin: 0.025,
                    factor: 0.65,
                    affect_unlit: false,
                },
            ],
        ),
        _ => return None,
    };
    Some(super::Finish {
        rgb,
        checker: false,
        cast: true,
        receive: true,
        unlit: false,
        layers,
    })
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
        let mut finish = legacy(11).unwrap();
        finish.checker = true;
        state.environment = Some(Box::new(super::super::Environment {
            floor: true,
            palette: std::collections::BTreeMap::from([("too-many".into(), finish)]),
            assignments: Default::default(),
        }));
        assert_eq!(state.validate().unwrap_err()["code"], "invalid_material");
    }
}
