//! What lights the scene and how surfaces answer to light. Colors are red, green
//! and blue; those of lights may go above 1 for a stronger light.

use serde::{Deserialize, Serialize};

/// The light that reaches everything, in `World::sky`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sky {
    /// Direction from the ground toward the sun, of any length.
    pub sun: [f32; 3],
    /// Black turns the sun off.
    pub sun_color: [f32; 3],
    pub ambient: [f32; 3],
    pub background: [f32; 3],
    /// Adds light as light adds up in the world: softer shades, and lamps that
    /// overlap without burning out. Off, colors are added as they are written, which
    /// is darker in the middle; the same lamps look weaker there.
    pub linear: bool,
    pub fog: Fog,
    /// How strong the glow around the brightest parts is; 0 has none.
    pub bloom: f32,
    /// Smooths the jagged edges of the image.
    pub smooth: bool,
    /// Above 0 turns on the realistic look, and 1 is a normal exposure: light may
    /// go past white and a tone curve brings it back, surfaces answer as physical
    /// materials, `metal` mirrors the sky and models show their normal maps.
    pub exposure: f32,
    /// With `exposure`, what lights surfaces from below, as `ambient` does from
    /// above. Both are what smooth surfaces mirror.
    pub ground: [f32; 3],
    /// Shade where surfaces meet, as in corners and under what rests on the
    /// floor: 1 is normal, 0 has none.
    pub contact: f32,
    /// How far from the eye what is seen is sharp, in metres; nearer and farther
    /// blur. 0 has everything sharp.
    pub focus: f32,
}

/// What is far fades into `color`: none of it up to `start` metres from the eye,
/// all of it from `end`. Off while `end` is 0. The background is not touched: give
/// it the same color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fog {
    pub color: [f32; 3],
    pub start: f32,
    pub end: f32,
}

impl Sky {
    /// A sun, a soft ambient light and a dark blue background. A new world is black.
    pub fn day() -> Self {
        Self {
            sun: [0.4, 1.0, -0.3],
            sun_color: [0.65; 3],
            ambient: [0.35; 3],
            background: [0.08, 0.1, 0.14],
            linear: false,
            fog: Fog::default(),
            bloom: 0.0,
            smooth: false,
            exposure: 0.0,
            ground: [0.16, 0.13, 0.1],
            contact: 0.0,
            focus: 0.0,
        }
    }

    pub(crate) fn toward_sun(&self) -> glam::Vec3 {
        glam::Vec3::from(self.sun).normalize_or(glam::Vec3::Y)
    }
}

/// A lamp at the object's `Pos`. It fades to nothing at `range` and casts no shadow.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub color: [f32; 3],
    pub range: f32,
}

/// The finish of a `Shape` or `Model`. Without one a surface is matte.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// From 0, a sharp highlight, to 1, none.
    pub roughness: f32,
    /// Seen even in the dark. It lights nothing else: add a `Light` for that.
    pub glow: [f32; 3],
    pub pattern: Option<Pattern>,
    /// From 0, not a metal, to 1, a metal. Seen with `Sky::exposure`.
    pub metal: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            roughness: 1.0,
            glow: [0.0; 3],
            pattern: None,
            metal: 0.0,
        }
    }
}

/// Drawn over the object's color, in metres from its center, and moves with it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pattern {
    /// Every other square of side `size` has `color`.
    Checker { size: f32, color: [f32; 3] },
    /// Lines `width` wide, one every `size`, across each axis of a face. A width
    /// of 0 leaves that axis without lines, which makes stripes.
    Grid {
        size: [f32; 2],
        width: [f32; 2],
        color: [f32; 3],
    },
}
