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
    /// materials and `metal` mirrors the sky.
    pub exposure: f32,
    /// With `exposure`, the image adapts to how much light is seen, as an eye does
    /// in about a second: dark places get lighter and bright ones darker, up to 8
    /// times, and `exposure` multiplies the result. 1 adapts fully, 0.5 half way,
    /// 0 off. Images taken by a tool or a test are already adapted. Needs the
    /// `effects` feature.
    pub auto_exposure: f32,
    /// With `exposure`, what lights surfaces from below, as `ambient` does from
    /// above. Both are what smooth surfaces mirror.
    pub ground: [f32; 3],
    /// Shade where surfaces meet, as in corners and under what rests on the
    /// floor: 1 is normal, 0 has none.
    pub contact: f32,
    /// How far from the eye what is seen is sharp, in metres; nearer and farther
    /// blur. 0 has everything sharp.
    pub focus: f32,
    /// How soft the edges of the sun's shadows are: 1 is normal, 0 leaves them hard.
    pub soft: f32,
    /// How many `Probes` a window makes again at each frame when what they see
    /// changes, showing the old light meanwhile; each is made three times, once
    /// for each bounce. 0 makes all at once, which stops the game for a moment.
    pub probes_per_frame: f32,
    /// With `Probes`, smooth surfaces inside the box mirror what is seen from
    /// its middle, not the sky; `reflections` covers it where the screen can.
    pub local_reflections: bool,
    /// A better way to find the shade of `contact`, which reaches 1.5 metres
    /// and is darker in corners than on what only stands near.
    pub horizon_contact: bool,
    /// How far from the camera `contact` still shades, in metres; it fades out
    /// over the last quarter. 0 is everywhere. For distant walls and hills that
    /// it blotches.
    pub contact_far: f32,
    /// Sharper shadows of the sun near the eye, from one more map. With `soft`,
    /// their edges also open with the distance to what casts them.
    pub fine_shadows: bool,
    /// How much what stands over a place takes of the light from all around:
    /// darker under roofs, trees and beside walls. 1 is normal, 0 none. Up to 40
    /// metres around the eye; it is drawn again only when something there moves.
    pub sky_shade: f32,
    /// How much smooth surfaces mirror what is on the screen: 1 is as they would,
    /// 0 none. `Material::roughness` says which are smooth; a matte one mirrors
    /// nothing. What is off the screen or hidden is not mirrored. Needs the
    /// `effects` feature.
    pub reflections: f32,
    /// Light that goes from one surface to the next, with its color: a lit red
    /// wall reddens the floor beside it. 1 is normal, 0 none. It reaches 2 m and
    /// only comes from what is on the screen. Needs the `effects` feature.
    pub bounce: f32,
    /// Edges that keep still while things move: the scene is drawn larger and
    /// made smaller for the screen. 1 draws twice the pixels each way, four
    /// times the work; 0.5 draws 1.5 times; 0 off. Needs the `effects` feature.
    pub antialias: f32,
    /// MSAA: the edges of objects are sampled 4 times each pixel. Cheaper than
    /// `antialias`, and does nothing to what is inside a surface.
    pub msaa: bool,
    /// TAA: each frame is sampled a little to the side and mixed with the ones
    /// before. Smooths edges and fine detail; what moves by itself may trail.
    /// Needs the `effects` feature.
    pub taa: bool,
    /// SMAA: edges of the finished image are found and smoothed along their
    /// length, keeping more detail than `smooth`, which it replaces. Needs the
    /// `effects` feature.
    pub smaa: bool,
    /// Color correction of the finished image, 0 leaves it as it is. -1 takes
    /// all color away, 1 doubles it. Needs the `effects` feature, like the four
    /// below.
    pub saturation: f32,
    /// -1 flat gray, 1 doubles the distance from the middle gray.
    pub contrast: f32,
    /// -1 bluish, 1 orange.
    pub warmth: f32,
    /// Sunlight seen in the air, cut into beams by what shades it, and a glow
    /// around lamps. 1 is a light mist; 0 none. Only in front of objects, not
    /// against the background.
    pub shafts: f32,
    /// Mist that hangs low and drifts, thinner the higher it is, over things and
    /// over the sky. 1 is a morning mist, 0 none. See-through things are not
    /// behind it. Needs the `effects` feature, like `clouds`.
    pub mist: f32,
    /// How high `mist` reaches, in metres over y = 0: 0 is 4.
    pub mist_height: f32,
    /// How many times `mist` is sampled between the eye and each pixel, up to
    /// 64: 0 is 24. Its cost grows with it; fewer give a grainier mist.
    pub mist_steps: f32,
    /// How much of the sky clouds cover, from 0 to 1; they drift and take the
    /// color of `sun_color` and `ambient`. Only seen by a camera that looks up,
    /// not in mirrors nor in the light of the sky.
    pub clouds: f32,
    /// What moves across the screen because the camera moved in the last step is
    /// smeared that way. 1 is the whole movement; 0 off. Objects that move by
    /// themselves stay sharp.
    pub motion_blur: f32,
    /// A sky made by the air under the sun of `sun`: blue at noon, red at sunset,
    /// dark at night. 1 is a normal sky, 0 none. It takes the place of
    /// `background` and, with `exposure`, lights the scene as a panorama does. A
    /// panorama set by the game wins over it. Needs the `effects` feature.
    pub atmosphere: f32,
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
            auto_exposure: 0.0,
            ground: [0.16, 0.13, 0.1],
            contact: 0.0,
            focus: 0.0,
            soft: 0.0,
            probes_per_frame: 0.0,
            local_reflections: false,
            horizon_contact: false,
            contact_far: 0.0,
            fine_shadows: false,
            sky_shade: 0.0,
            reflections: 0.0,
            bounce: 0.0,
            antialias: 0.0,
            msaa: false,
            taa: false,
            smaa: false,
            saturation: 0.0,
            contrast: 0.0,
            warmth: 0.0,
            shafts: 0.0,
            mist: 0.0,
            mist_height: 0.0,
            mist_steps: 0.0,
            clouds: 0.0,
            motion_blur: 0.0,
            atmosphere: 0.0,
        }
    }

    pub(crate) fn mist_samples(&self) -> u32 {
        if self.mist_steps >= 1.0 {
            self.mist_steps.min(64.0) as u32
        } else {
            24
        }
    }

    pub(crate) fn toward_sun(&self) -> glam::Vec3 {
        glam::Vec3::from(self.sun).normalize_or(glam::Vec3::Y)
    }
}

impl crate::World {
    /// A picture for whatever takes one, from the bytes of a PNG, normally
    /// `include_bytes!`. Saves keep the handle, not the picture: load the same
    /// ones in the same order in `setup`.
    pub fn load_image(&mut self, png: &[u8]) -> Picture {
        match decode(png) {
            Ok(image) => self.pictures.push(std::sync::Arc::new(image)),
            Err(error) => panic!("cannot load the image: {error}"),
        }
        Picture(self.pictures.len() - 1)
    }

    /// A picture that moves, for whatever takes one: water, a screen, a portal, fire.
    /// The PNG has its drawings in equal columns and rows, from the top left; they
    /// show one after the other, `per_second` of them, again and again. All that show
    /// it are at the same drawing, but for `Particles`, where each begins its own.
    pub fn load_sheet(
        &mut self,
        png: &[u8],
        [columns, rows]: [u32; 2],
        per_second: f32,
    ) -> Picture {
        let image = match decode(png) {
            Ok(image) => image,
            Err(error) => panic!("cannot load the image: {error}"),
        };
        let (width, height) = (image.width, image.height);
        let even = |all: u32, parts: u32| parts > 0 && all.is_multiple_of(parts);
        assert!(
            even(width, columns) && even(height, rows),
            "an image of {width} by {height} has no {columns} equal columns and {rows} rows"
        );
        let first = self.pictures.len();
        let (width, height) = (width / columns, height / rows);
        for row in 0..rows {
            for column in 0..columns {
                let line = |y: u32| {
                    let start = ((row * height + y) * image.width + column * width) as usize * 4;
                    &image.rgba[start..start + width as usize * 4]
                };
                let drawing = crate::model::Image {
                    width,
                    height,
                    rgba: (0..height).flat_map(line).copied().collect(),
                };
                self.pictures.push(std::sync::Arc::new(drawing));
            }
        }
        let count = self.pictures.len() - first;
        self.sheets.insert(first, (count, per_second));
        Picture(first)
    }

    /// Shows a picture close up as squares, not blended, as pixel art asks: on
    /// shapes, terrain and particles, all drawings of a sheet. Gives it back, as in
    /// `w.pixelated(w.load_image(png))`. Marks, beams and spotlights still blend.
    pub fn pixelated(&mut self, picture: Picture) -> Picture {
        let drawings = self.sheets.get(&picture.0).map_or(1, |sheet| sheet.0);
        self.pixelated.extend(picture.0..picture.0 + drawings);
        picture
    }

    /// The place in `pictures` of what a picture shows this long after it began.
    pub(crate) fn drawing(&self, picture: Picture, seconds: f64) -> usize {
        let Some(&(count, per_second)) = self.sheets.get(&picture.0) else {
            return picture.0;
        };
        picture.0 + (seconds * f64::from(per_second)).max(0.0) as usize % count
    }

    /// All that a picture may show, in `pictures`; empty when there is no such one.
    pub(crate) fn drawings(&self, picture: Picture) -> std::ops::Range<usize> {
        let count = self.sheets.get(&picture.0).map_or(1, |one| one.0);
        picture.0..(picture.0 + count).min(self.pictures.len()).max(picture.0)
    }

    /// A finish with what its pictures show at this moment of the game.
    pub(crate) fn finish_at(&self, mut finish: Material, seconds: f64) -> Material {
        if let Some(Pattern::Image { image, relief, .. }) = &mut finish.pattern {
            *image = Picture(self.drawing(*image, seconds));
            *relief = relief.map(|relief| Picture(self.drawing(relief, seconds)));
        }
        finish
    }

    /// Puts a picture all around the scene, behind everything, from the bytes of a
    /// PNG twice as wide as tall (an equirectangular panorama), normally
    /// `include_bytes!`. With `Sky::exposure` it also lights the surfaces and they
    /// mirror it, instead of `ambient` and `ground`. No bytes takes it away. Not
    /// part of a save. Needs the `effects` feature.
    pub fn set_panorama(&mut self, png: &[u8]) {
        self.panorama = (!png.is_empty()).then(|| match decode(png) {
            Ok(image) => std::sync::Arc::new(image),
            Err(error) => panic!("cannot load the panorama: {error}"),
        });
    }
}

/// A PNG as 8-bit red, green, blue and alpha.
pub(crate) fn decode(bytes: &[u8]) -> Result<crate::model::Image, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut data = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let info = reader.next_frame(&mut data).map_err(|e| e.to_string())?;
    let (width, height) = (info.width, info.height);
    if width.max(height) > 8192 {
        return Err("larger than 8192".into());
    }
    let data = &data[..info.buffer_size()];
    let rgba = data
        .chunks(info.color_type.samples())
        .flat_map(|p| match *p {
            [v] => [v, v, v, 255],
            [v, a] => [v, v, v, a],
            [r, g, b] => [r, g, b, 255],
            _ => [p[0], p[1], p[2], p[3]],
        })
        .collect();
    Ok(crate::model::Image {
        width,
        height,
        rgba,
    })
}

/// A lamp at the object's `Pos`. It fades to nothing at `range`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub color: [f32; 3],
    pub range: f32,
    /// What is between the lamp and a surface shades it; the object of the lamp
    /// itself does not. Only the first 16 such lamps cast one.
    pub shadow: bool,
}

/// Narrows the `Light` of the same object to a cone: a spotlight, a torch, the
/// headlight of a car.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// Which way it points, of any length, in the object's own directions: its
    /// `Rotation` turns it.
    pub way: [f32; 3],
    /// Degrees from one side of the cone to the other.
    pub cone: f32,
    /// How much of the cone fades toward its rim: 0 is a hard edge, 1 fades from the
    /// middle.
    pub edge: f32,
    /// Thrown by the light as a projector does, and as see-through as its alpha: a
    /// window, a logo, leaves, a film. It fills the cone; its top is toward the
    /// object's +Y, or +Z when it points straight up or down.
    #[serde(default)]
    pub image: Option<Picture>,
}

impl Default for Spot {
    fn default() -> Self {
        Self {
            way: [0.0, -1.0, 0.0],
            cone: 40.0,
            edge: 0.3,
            image: None,
        }
    }
}

impl Spot {
    /// For `narrowed` of `render.wgsl`: the way it points, as long as the light grows
    /// fast from the rim in, and what of it the rim has.
    pub(crate) fn aim(&self, turn: glam::Quat) -> [f32; 4] {
        let half = (self.cone.to_radians() / 2.0).clamp(0.001, std::f32::consts::PI);
        let rim = half.cos();
        let full = (half * (1.0 - self.edge.clamp(0.0, 1.0))).cos();
        let grows = 1.0 / (full - rim).max(0.0001);
        let way = glam::Vec3::from(self.way).normalize_or(glam::Vec3::NEG_Y);
        (turn * way * grows).extend(rim * grows).to_array()
    }

    /// For `thrown` of `render.wgsl`: which way the top of its image is, as long as
    /// the image is narrow.
    pub(crate) fn top(&self, turn: glam::Quat) -> glam::Vec3 {
        // A wider cone has no flat image across it: the rest repeats the border.
        let half = (self.cone.to_radians() / 2.0).clamp(0.001, 1.5);
        let way = glam::Vec3::from(self.way).normalize_or(glam::Vec3::NEG_Y);
        let up = match way.y.abs() > 0.99 {
            true => glam::Vec3::Z,
            false => glam::Vec3::Y,
        };
        turn * (up - way * up.dot(way)).normalize() / half.tan()
    }
}

/// A box of light probes around the object's `Pos`: points that see what stands
/// still around them, its colors, lamps and the sky. Surfaces inside take that in
/// place of `ambient` and `ground`, so a room is dark but for what gets in, and a
/// red wall reddens what is near it, on screen or not. Only the first one counts.
/// What has a `Walker`, a `Body` or a playing clip is lit but not seen by them.
/// Needs `Sky::exposure` and the `effects` feature.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Probes {
    /// Width, height and length of the box, in metres.
    pub size: [f32; 3],
    /// Metres between two probes; widened when the box would have more than 256.
    pub spacing: f32,
}

impl Default for Probes {
    fn default() -> Self {
        Self {
            size: [10.0, 4.0, 10.0],
            spacing: 2.0,
        }
    }
}

/// A mark painted on whatever surfaces are inside its box: blood, a bullet hole,
/// a sign, a shadow blob. The object needs a `Pos`; `Rotation` turns the box,
/// `Color` tints the mark and `Opacity` fades it. It looks down its own Y, onto
/// floors, with the top of the picture toward +Z; a `Rotation` of -90 on X puts
/// it upright on a wall that faces -Z, and then Y turns it to other walls.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Decal {
    /// From `World::load_image`, cut where it is see-through. Without one, a disk.
    pub image: Option<Picture>,
    /// Width, how far it reaches into the surface and length, in metres.
    pub size: [f32; 3],
}

impl Default for Decal {
    fn default() -> Self {
        Self {
            image: None,
            size: [1.0; 3],
        }
    }
}

/// The finish of a `Shape` or `Model`. Without one a surface is matte. On a
/// `Model`, what is left out stays as its file says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// From 0, a sharp highlight, to 1, none. `None` is what the file of a `Model`
    /// says with `Sky::exposure`, and 1 otherwise.
    pub roughness: Option<f32>,
    /// Seen even in the dark. It lights nothing else: add a `Light` for that. With
    /// `Pattern::Image` it shines through the picture: a screen, a sign, lava.
    pub glow: [f32; 3],
    pub pattern: Option<Pattern>,
    /// From 0, not a metal, to 1, a metal. Seen with `Sky::exposure`. `None` is what
    /// the file of a `Model` says, and 0 otherwise.
    pub metal: Option<f32>,
    /// Glass that bends what is behind it: above 0 and up to 1. `Opacity` is then
    /// how much of the surface itself shows, 0.15 without one. Bent with the
    /// `effects` feature; only solid things are seen through it.
    pub refraction: f32,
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
    /// A picture of the game, one every `size` metres across each face, tinted by
    /// `Color` (white leaves it as it is). On a `Shape` or `Terrain`, not a
    /// `Model`. `relief` is a normal map: light answers its bumps.
    Image {
        image: Picture,
        size: f32,
        relief: Option<Picture>,
    },
}

/// A picture of `World::load_image`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture(pub usize);

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of this many pixels a side, from their colors.
    fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
        let mut image = vec![];
        let mut encoder = png::Encoder::new(&mut image, width, height);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(rgb).unwrap();
        writer.finish().unwrap();
        image
    }

    #[test]
    fn a_sheet_is_cut_into_drawings_that_follow_each_other() {
        let mut w = crate::World::default();
        let still = w.load_image(&png(1, 1, &[9; 3]));
        // Two columns and two rows of drawings two pixels wide.
        let texels: Vec<u8> = (0..8).flat_map(|v| [v; 3]).collect();
        let sheet = w.load_sheet(&png(4, 2, &texels), [2, 2], 10.0);
        let after = w.load_image(&png(1, 1, &[9; 3]));
        let reds = |i: usize| [w.pictures[i].rgba[0], w.pictures[i].rgba[4]];
        assert_eq!(
            w.drawings(sheet).map(reds).collect::<Vec<_>>(),
            [[0, 1], [2, 3], [4, 5], [6, 7]]
        );
        let shown = |seconds: f64| w.drawing(sheet, seconds) - sheet.0;
        assert_eq!([0.0, 0.11, 0.39, 0.41, 1.01].map(shown), [0, 1, 3, 0, 2]);
        // The others keep still, and one that was not loaded shows nothing.
        assert_eq!(
            (w.drawing(still, 9.0), w.drawings(after)),
            (still.0, after.0..after.0 + 1)
        );
        assert!(w.drawings(Picture(99)).is_empty());
        assert!(w.pixelated.is_empty());
        assert_eq!(w.pixelated(sheet), sheet);
        assert!(w.pixelated.iter().copied().eq(w.drawings(sheet)));
        let relief = Some(sheet);
        let pattern = Some(Pattern::Image {
            image: sheet,
            size: 1.0,
            relief,
        });
        let finish = w.finish_at(
            Material {
                pattern,
                ..Default::default()
            },
            0.11,
        );
        let next = Picture(sheet.0 + 1);
        let shows = Pattern::Image {
            image: next,
            size: 1.0,
            relief: Some(next),
        };
        assert_eq!(finish.pattern, Some(shows));
    }

    #[test]
    #[should_panic(expected = "has no 3 equal columns")]
    fn a_sheet_that_does_not_divide_is_told() {
        crate::World::default().load_sheet(&png(4, 1, &[0; 12]), [3, 1], 10.0);
    }
}
