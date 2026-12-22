//! On-screen text declared by a program, drawn with the embedded 8x8 font.
use font8x8::UnicodeFonts;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MAX_TEXTS: usize = 32;
pub const MAX_CHARS: usize = 64;
const MAX_SIZE: u8 = 8;

/// One line. Every condition present has to hold for it to show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub text: String,
    /// Center of the line, as fractions of the frame from the top left.
    pub position: [f32; 2],
    #[serde(default = "size")]
    pub size: u8,
    #[serde(default = "white")]
    pub color: [u8; 3],
    /// First tick it shows on.
    #[serde(default)]
    pub from: u64,
    /// First tick it no longer shows on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<String>,
    /// Without it the line leaves the screen when the run ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<crate::actions::Outcome>,
    /// Shows only after an action has saved this name, in this run or before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
}

fn size() -> u8 {
    2
}
fn white() -> [u8; 3] {
    [255; 3]
}

/// Eight rows, bit 0 on the left. Printable ASCII and Latin-1 only.
pub fn glyph(c: char) -> Option<[u8; 8]> {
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

/// Shared by the overlay and by the text description of a run.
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

/// Names the line and field an author has to fix.
pub(crate) fn check(
    texts: &[Text],
    sensors: &std::collections::BTreeSet<String>,
    saves: &std::collections::BTreeSet<&str>,
) -> Result<(), Value> {
    let fail = |field: String, cause: String| {
        json!({"code":"invalid_text","cause":cause,"field":field,
            "action":"See docs/referencia/cenas.md"})
    };
    if texts.len() > MAX_TEXTS {
        return Err(fail(
            "state.program.texts".into(),
            format!("At most {MAX_TEXTS} texts"),
        ));
    }
    for (i, line) in texts.iter().enumerate() {
        let fail =
            |name: &str, cause: String| fail(format!("state.program.texts[{i}].{name}"), cause);
        let length = line.text.chars().count();
        if !(1..=MAX_CHARS).contains(&length) {
            return Err(fail(
                "text",
                format!("{length} characters; a line takes 1 to {MAX_CHARS}"),
            ));
        }
        if let Some(c) = line.text.chars().find(|&c| glyph(c).is_none()) {
            return Err(fail(
                "text",
                format!("Unsupported character U+{:04X}", u32::from(c)),
            ));
        }
        if !line.position.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(fail("position", "Use fractions from 0 to 1".into()));
        }
        if !(1..=MAX_SIZE).contains(&line.size) {
            return Err(fail("size", format!("Use 1 to {MAX_SIZE}")));
        }
        if line.until.is_some_and(|until| until <= line.from) {
            return Err(fail("until", "Must come after from".into()));
        }
        if line.signal.as_ref().is_some_and(|s| !sensors.contains(s)) {
            return Err(fail("signal", "Not declared in program.sensors".into()));
        }
        if line.saved.as_deref().is_some_and(|s| !saves.contains(s)) {
            return Err(fail("saved", "No action saves this name".into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(patch: Value) -> Text {
        let mut doc = json!({"text":"Olá","position":[0.5,0.5]});
        doc.as_object_mut()
            .unwrap()
            .extend(patch.as_object().unwrap().clone());
        serde_json::from_value(doc).unwrap()
    }

    #[test]
    fn portuguese_is_drawable_and_bad_lines_are_named() {
        let sensors = ["open".to_owned()].into();
        for c in "ÀÁÂÃÇÉÊÍÓÔÕÚÜàáâãçéêíóôõúü!?0123456789".chars() {
            assert!(glyph(c).is_some_and(|rows| rows != [0; 8]), "{c}");
        }
        let good = line(json!({"text":"Ação concluída".repeat(4), "signal":"open"}));
        assert!(check(&[good], &sensors, &Default::default()).is_ok());
        for (patch, field) in [
            (json!({"text":""}), "text"),
            (json!({"text":"a".repeat(MAX_CHARS + 1)}), "text"),
            (json!({"text":"fim 🎉"}), "text"),
            (json!({"text":"a\nb"}), "text"),
            (json!({"position":[1.5, 0]}), "position"),
            (json!({"size":0}), "size"),
            (json!({"from":10,"until":10}), "until"),
            (json!({"signal":"missing"}), "signal"),
            (json!({"saved":"never"}), "saved"),
        ] {
            let failure = check(
                &[line(json!({})), line(patch.clone())],
                &sensors,
                &Default::default(),
            )
            .unwrap_err();
            assert_eq!(failure["code"], "invalid_text");
            assert_eq!(
                failure["field"],
                format!("state.program.texts[1].{field}"),
                "{patch}"
            );
        }
        assert!(
            check(
                &vec![line(json!({})); MAX_TEXTS + 1],
                &sensors,
                &Default::default()
            )
            .is_err()
        );
    }
}
