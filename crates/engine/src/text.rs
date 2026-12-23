//! On-screen text, drawn with the embedded 8x8 font.

use font8x8::UnicodeFonts;
use serde::{Deserialize, Serialize};

/// One line over the scene. Spawn it, change it with `set`, despawn it to hide it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    /// Center of the line, as fractions of the frame from the top left.
    pub position: [f32; 2],
    pub size: u8,
    pub color: [f32; 3],
}

impl Text {
    pub fn new(text: impl Into<String>, position: [f32; 2]) -> Self {
        Self {
            text: text.into(),
            position,
            size: 2,
            color: [1.0; 3],
        }
    }
}

/// Eight rows, bit 0 on the left. Printable ASCII and Latin-1 only.
pub(crate) fn glyph(c: char) -> Option<[u8; 8]> {
    if c.is_control() {
        return None;
    }
    accented(c)
        .or_else(|| font8x8::BASIC_FONTS.get(c))
        .or_else(|| font8x8::LATIN_FONTS.get(c))
}

/// The font draws these marks as flat bars, so they are composed here: the
/// plain letter below two rows of accent.
fn accented(c: char) -> Option<[u8; 8]> {
    const ACUTE: [u8; 2] = [0x30, 0x0c];
    const GRAVE: [u8; 2] = [0x06, 0x18];
    const CIRCUMFLEX: [u8; 2] = [0x0c, 0x12];
    const TILDE: [u8; 2] = [0x2c, 0x1a];
    let (letter, mark) = match c {
        'á' => ('a', ACUTE),
        'é' => ('e', ACUTE),
        'í' => ('i', ACUTE),
        'ó' => ('o', ACUTE),
        'ú' => ('u', ACUTE),
        'à' => ('a', GRAVE),
        'â' => ('a', CIRCUMFLEX),
        'ê' => ('e', CIRCUMFLEX),
        'ô' => ('o', CIRCUMFLEX),
        'ã' => ('a', TILDE),
        'õ' => ('o', TILDE),
        _ => return None,
    };
    let mut rows = font8x8::BASIC_FONTS.get(letter)?;
    rows[..2].copy_from_slice(&mark);
    Some(rows)
}

/// Where one line lands in a frame, in pixels from the top left.
pub(crate) struct Placed {
    pub origin: [i32; 2],
    pub extent: [i32; 2],
    /// Side of one font pixel.
    pub unit: i32,
    /// The declared size did not fit the frame width.
    pub shrunk: bool,
}

/// Shared by the overlay and by `describe`.
pub(crate) fn place(line: &Text, width: u32, height: u32) -> Placed {
    let (width, height) = (width as i32, height as i32);
    let length = line.text.chars().count() as i32;
    // Font pixels scale with the frame, and shrink so the line still fits.
    let wanted = ((height + 120) / 240).max(1) * i32::from(line.size);
    let unit = wanted.min((width / (length * 8 + 1)).max(1));
    let extent = [length * 8 * unit, 8 * unit];
    let origin = std::array::from_fn(|i| {
        let frame = [width, height][i];
        let start = (line.position[i] * frame as f32) as i32 - extent[i] / 2;
        // Room for the shadow keeps a line at the edge whole.
        start.min(frame - extent[i] - unit).max(0)
    });
    Placed {
        origin,
        extent,
        unit,
        shrunk: unit < wanted,
    }
}
