//! Texture levels, so distant surfaces do not shimmer.

use crate::model::Image;
use std::sync::LazyLock;

/// sRGB transfer functions on 0..1.
pub(crate) fn decode(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
pub(crate) fn encode(v: f32) -> f32 {
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }
}

/// The light of each stored value, and the light from which a mean is stored as
/// the next one: `mips` then needs no `powf` for each texel.
static TABLES: LazyLock<([f32; 256], [f32; 255])> = LazyLock::new(|| {
    (
        std::array::from_fn(|v| decode(v as f32 / 255.)),
        std::array::from_fn(|v| decode((v as f32 + 0.5) / 255.)),
    )
});

// shortcut: a 2x2 box filter drops the last row or column of an odd level; use a
// weighted filter if art with odd sizes shows it.
/// Smaller copies down to one texel. Colors are averaged as light; alpha is not.
pub(crate) fn mips(texture: &Image) -> (u32, Vec<u8>) {
    let (light_of, next_from) = &*TABLES;
    let (mut width, mut height) = (texture.width as usize, texture.height as usize);
    let mut chain = texture.rgba.clone();
    let (mut start, mut levels) = (0, 1);
    while width > 1 || height > 1 {
        let (w, h) = ((width / 2).max(1), (height / 2).max(1));
        let next = chain.len();
        for y in 0..h {
            for x in 0..w {
                for channel in 0..4 {
                    let four: [u8; 4] = std::array::from_fn(|i| {
                        let sx = (2 * x + (i & 1)).min(width - 1);
                        let sy = (2 * y + (i >> 1)).min(height - 1);
                        chain[start + (sy * width + sx) * 4 + channel]
                    });
                    chain.push(if channel < 3 {
                        let light: f32 = four.iter().map(|&v| light_of[v as usize]).sum();
                        next_from.partition_point(|&from| from <= light / 4.) as u8
                    } else {
                        ((four.iter().map(|&v| u32::from(v)).sum::<u32>() + 2) / 4) as u8
                    });
                }
            }
        }
        (width, height, start) = (w, h, next);
        levels += 1;
    }
    (levels, chain)
}

/// The first level of `mips` that a GPU with textures of at most `most` texels takes:
/// its size, how many levels it skips and where its texels start.
pub(crate) fn fitting(width: u32, height: u32, most: u32) -> (u32, u32, u32, usize) {
    let (mut width, mut height, mut skipped, mut start) = (width, height, 0, 0);
    while width.max(height) > most.max(1) {
        start += width as usize * height as usize * 4;
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
        skipped += 1;
    }
    (width, height, skipped, start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mips_average_down_to_one_texel() {
        let image = Image {
            width: 2,
            height: 1,
            rgba: vec![0, 0, 0, 0, 255, 255, 255, 255],
        };
        let (levels, chain) = mips(&image);
        assert_eq!((levels, chain.len()), (2, 12));
        // Half the light is brighter than half the value.
        assert_eq!(chain[8..], [188, 188, 188, 128]);
    }

    #[test]
    fn a_flat_color_keeps_its_value_in_the_smaller_copies() {
        for v in 0..=255 {
            let image = Image {
                width: 2,
                height: 2,
                rgba: [v; 16].to_vec(),
            };
            assert_eq!(mips(&image).1[16..], [v; 4]);
        }
    }

    #[test]
    fn a_texture_too_large_starts_at_a_smaller_level() {
        assert_eq!(fitting(8, 2, 8), (8, 2, 0, 0));
        assert_eq!(fitting(8, 2, 3), (2, 1, 2, (8 * 2 + 4) * 4));
    }
}
