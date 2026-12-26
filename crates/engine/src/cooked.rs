//! Textures compressed ahead of the game, a quarter of their size on the GPU. A
//! cooked model is the GLB itself with them after its end, so other tools still
//! open it, and the engine falls back to it on a GPU that cannot read them.

use crate::model::Image;

/// What closes a cooked file, after the length of what was added.
const MAGIC: &[u8; 8] = b"CLETEX01";

/// One image of a model, compressed.
#[derive(Debug, PartialEq)]
pub(crate) struct Cooked<'a> {
    pub width: u32,
    pub height: u32,
    /// Whether anything in it is see-through, which the blocks no longer say cheaply.
    pub clear: bool,
    /// BC7 blocks: every level, the largest first.
    pub blocks: &'a [u8],
}

/// How many bytes each level of a `width` by `height` image takes, down to one texel.
pub(crate) fn levels(width: u32, height: u32) -> impl Iterator<Item = (u32, u32, usize)> {
    let count = u32::BITS - width.max(height).max(1).leading_zeros();
    (0..count).map(move |level| {
        let [w, h] = [width, height].map(|v| (v >> level).max(1));
        (w, h, w.div_ceil(4) as usize * h.div_ceil(4) as usize * 16)
    })
}

/// The GLB of a file and, when it was cooked, its compressed images.
pub(crate) fn split(file: &[u8]) -> Result<(&[u8], Option<Vec<Cooked<'_>>>), String> {
    let Some(rest) = file.strip_suffix(MAGIC) else {
        return Ok((file, None));
    };
    let damaged = || "the cooked textures are damaged; cook the file again".to_owned();
    let (rest, length) = rest.split_last_chunk::<8>().ok_or_else(damaged)?;
    let start = usize::try_from(u64::from_le_bytes(*length))
        .ok()
        .and_then(|length| rest.len().checked_sub(length))
        .ok_or_else(damaged)?;
    let (glb, mut added) = rest.split_at(start);
    let mut images = vec![];
    while !added.is_empty() {
        let (head, after) = added.split_first_chunk::<9>().ok_or_else(damaged)?;
        let number = |at: usize| u32::from_le_bytes(std::array::from_fn(|i| head[at + i]));
        let (width, height, clear) = (number(0), number(4), head[8] != 0);
        let square = [width, height]
            .iter()
            .all(|&v| v > 0 && v % 4 == 0 && v <= 1 << 16);
        if !square {
            return Err(damaged());
        }
        let size: usize = levels(width, height).map(|level| level.2).sum();
        let (blocks, after) = after.split_at_checked(size).ok_or_else(damaged)?;
        images.push(Cooked {
            width,
            height,
            clear,
            blocks,
        });
        added = after;
    }
    Ok((glb, Some(images)))
}

/// `glb` with `images` after it.
pub(crate) fn join(glb: &[u8], images: &[Image]) -> Vec<u8> {
    let mut file = glb.to_vec();
    for image in images {
        let image = squared(image);
        let clear = image.rgba.iter().skip(3).step_by(4).any(|&a| a < 255);
        file.extend(image.width.to_le_bytes());
        file.extend(image.height.to_le_bytes());
        file.push(u8::from(clear));
        file.extend(compress(&image));
    }
    let length = (file.len() - glb.len()) as u64;
    file.extend(length.to_le_bytes());
    file.extend(MAGIC);
    file
}

/// Blocks are of 4 by 4: other sizes are stretched to the next multiple.
fn squared(image: &Image) -> Image {
    let [width, height] = [image.width, image.height].map(|v| v.max(1).next_multiple_of(4));
    let rgba = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let from = |v: u32, its: u32, all: u32| {
                (u64::from(v) * u64::from(its) / u64::from(all)) as usize
            };
            let at =
                from(y, image.height, height) * image.width as usize + from(x, image.width, width);
            std::array::from_fn::<u8, 4, _>(|c| image.rgba[at * 4 + c])
        })
        .collect();
    Image {
        width,
        height,
        rgba,
    }
}

/// Every level of an image, in blocks.
fn compress(image: &Image) -> Vec<u8> {
    let (_, chain) = crate::textures::mips(image);
    let mut start = 0;
    let mut blocks = vec![];
    for (width, height, _) in levels(image.width, image.height) {
        let (width, height) = (width as usize, height as usize);
        for y in (0..height).step_by(4) {
            for x in (0..width).step_by(4) {
                let texels = std::array::from_fn(|i| {
                    // A level smaller than a block repeats its edge.
                    let at = (y + i / 4).min(height - 1) * width + (x + i % 4).min(width - 1);
                    std::array::from_fn(|c| chain[start + at * 4 + c])
                });
                blocks.extend(block(texels));
            }
        }
        start += width * height * 4;
    }
    blocks
}

/// How much of the second end each of the 16 indices takes, out of 64.
const WEIGHTS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// Sixteen texels as one BC7 block of mode 6: two ends of 7 bits a channel and one
/// more shared by each end, and 4 bits for each texel between them.
// shortcut: one line of colors a block; art with two unrelated colors in 4 by 4
// loses some, and needs the two-part modes.
fn block(texels: [[u8; 4]; 16]) -> [u8; 16] {
    let colors = texels.map(|t| t.map(f32::from));
    let mean: [f32; 4] = std::array::from_fn(|c| colors.iter().map(|t| t[c]).sum::<f32>() / 16.0);
    let off = colors.map(|t| std::array::from_fn::<f32, 4, _>(|c| t[c] - mean[c]));
    let dot = |a: &[f32; 4], b: &[f32; 4]| (0..4).map(|c| a[c] * b[c]).sum::<f32>();
    // The way the colors spread most, found by going toward it a few times.
    let farthest = off.iter().max_by(|a, b| dot(a, a).total_cmp(&dot(b, b)));
    let mut way = *farthest.expect("16 texels");
    for _ in 0..4 {
        let next: [f32; 4] = std::array::from_fn(|c| off.iter().map(|t| t[c] * dot(t, &way)).sum());
        let length = dot(&next, &next).sqrt();
        if length > 0.0 {
            way = next.map(|v| v / length);
        }
    }
    let length = dot(&way, &way).max(f32::MIN_POSITIVE);
    let along = off.map(|t| dot(&t, &way) / length);
    let low = along.iter().copied().fold(0.0, f32::min);
    let high = along.iter().copied().fold(0.0, f32::max);
    // Each end with the shared bit that lands nearer.
    let mut ends = [low, high].map(|at| {
        let wanted: [f32; 4] = std::array::from_fn(|c| (mean[c] + way[c] * at).clamp(0.0, 255.0));
        [0u8, 1]
            .map(|bit| {
                let seven = wanted.map(|v| ((v - f32::from(bit)) / 2.0).round().clamp(0.0, 127.0));
                let lost: f32 = (0..4)
                    .map(|c| (seven[c] * 2.0 + f32::from(bit) - wanted[c]).powi(2))
                    .sum();
                (lost, seven.map(|v| v as u8), bit)
            })
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .expect("two bits")
    });
    let full = ends.map(|(_, seven, bit)| seven.map(|v| i32::from(v << 1 | bit)));
    let palette = WEIGHTS.map(|w| {
        std::array::from_fn::<i32, 4, _>(|c| ((64 - w) * full[0][c] + w * full[1][c] + 32) >> 6)
    });
    let mut indices = texels.map(|t| {
        let lost = |p: &[i32; 4]| (0..4).map(|c| (p[c] - i32::from(t[c])).pow(2)).sum::<i32>();
        let nearest = (0..16).min_by_key(|&i| lost(&palette[i]));
        nearest.expect("16 colors") as u8
    });
    // The first index is kept without its top bit, which must then be 0.
    if indices[0] >= 8 {
        ends.swap(0, 1);
        indices = indices.map(|i| 15 - i);
    }
    let mut bits = 0u128;
    let mut at = 0;
    let mut put = |value: u8, width: u32| {
        bits |= u128::from(value) << at;
        at += width;
    };
    // Six zeros and a one: mode 6.
    put(1 << 6, 7);
    for c in 0..4 {
        put(ends[0].1[c], 7);
        put(ends[1].1[c], 7);
    }
    put(ends[0].2, 1);
    put(ends[1].2, 1);
    for (i, index) in indices.into_iter().enumerate() {
        put(index, if i == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a GPU reads from a block of mode 6.
    fn read(block: [u8; 16]) -> [[u8; 4]; 16] {
        let bits = u128::from_le_bytes(block);
        let get = |at: u32, width: u32| ((bits >> at) & ((1 << width) - 1)) as i32;
        assert_eq!(get(0, 7), 64);
        let ends: [[i32; 4]; 2] = std::array::from_fn(|e| {
            std::array::from_fn(|c| get(7 + (c * 2 + e) as u32 * 7, 7) << 1 | get(63 + e as u32, 1))
        });
        std::array::from_fn(|i| {
            let (at, width) = match i {
                0 => (65, 3),
                _ => (68 + (i as u32 - 1) * 4, 4),
            };
            let w = WEIGHTS[get(at, width) as usize];
            std::array::from_fn(|c| (((64 - w) * ends[0][c] + w * ends[1][c] + 32) >> 6) as u8)
        })
    }

    #[test]
    fn a_block_keeps_its_colors() {
        let near = |texels: [[u8; 4]; 16], by: u8| {
            let made = read(block(texels));
            let close = |i: usize| (0..4).all(|c| made[i][c].abs_diff(texels[i][c]) <= by);
            assert!((0..16).all(close), "{texels:?} {made:?}");
        };
        near([[200, 30, 90, 255]; 16], 1);
        near([[0; 4]; 16], 1);
        // A ramp, both ways, so that both orders of the ends are met.
        let ramp: [[u8; 4]; 16] = std::array::from_fn(|i| {
            let v = i as u8 * 17;
            [v, 255 - v, v / 2, 255]
        });
        near(ramp, 6);
        let mut back = ramp;
        back.reverse();
        near(back, 6);
    }

    #[test]
    fn a_cooked_file_gives_back_what_it_took() {
        let image = Image {
            width: 6,
            height: 4,
            rgba: [[255, 0, 0, 128]; 24].concat(),
        };
        let file = join(b"glTF-file", &[image]);
        let (glb, images) = split(&file).unwrap();
        let images = images.unwrap();
        assert_eq!(glb, b"glTF-file");
        assert_eq!((images[0].width, images[0].height), (8, 4));
        assert!(images[0].clear);
        // 8x4, 4x2, 2x1 and 1x1: two blocks, then one each.
        assert_eq!(images[0].blocks.len(), 5 * 16);
        assert_eq!(split(b"glTF-file").unwrap(), (&b"glTF-file"[..], None));
        // Cut anywhere before its end, it is said to be damaged or is not cooked.
        let broken = [&file[..20], &file[file.len() - 16..]].concat();
        assert!(split(&broken).is_err());
    }
}
