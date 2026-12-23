//! Base color texture: one embedded PNG, expanded to RGBA8.
use std::io::Cursor;

/// Largest width or height. 1024x1024 RGBA is the 4 MiB pixel budget.
pub const MAX_SIZE: u32 = 1024;
/// Textures of one model, all sharing the pixel budget of the largest one.
pub const MAX_COUNT: usize = 8;
pub const MAX_BYTES: usize = 4 << 20;
const BAD: &str = "Truncated or corrupt PNG texture";

pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn png(bytes: &[u8]) -> Result<Image, &'static str> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Texture is not a PNG; only PNG is supported");
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().map_err(|_| BAD)?;
    // Checked before any pixel buffer is allocated.
    if header.width > MAX_SIZE || header.height > MAX_SIZE {
        return Err("Texture is larger than 1024x1024");
    }
    if header.bit_depth == png::BitDepth::Sixteen {
        return Err("16-bit PNG textures are not supported");
    }
    let mut reader = decoder.read_info().map_err(|_| BAD)?;
    let mut data = vec![0; reader.output_buffer_size().ok_or(BAD)?];
    let info = reader.next_frame(&mut data).map_err(|_| BAD)?;
    reader.finish().map_err(|_| BAD)?;
    data.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    // Only cutout materials read the alpha; the others draw every texel.
    let rgba = data
        .chunks_exact(channels)
        .flat_map(|p| match channels {
            1 => [p[0], p[0], p[0], 255],
            2 => [p[0], p[0], p[0], p[1]],
            3 => [p[0], p[1], p[2], 255],
            _ => [p[0], p[1], p[2], p[3]],
        })
        .collect();
    Ok(Image {
        width: info.width,
        height: info.height,
        rgba,
    })
}
