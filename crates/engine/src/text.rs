//! On-screen text, laid out and painted by egui with its own font.

use egui::{Color32, Context, FontId, FullOutput, LayerId, Pos2, RawInput, Rect, vec2};
use serde::{Deserialize, Serialize};

/// One line over the scene. Spawn it, change it with `set`, despawn it to hide it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    /// Center of the line, as fractions of the frame from the top left.
    pub position: [f32; 2],
    /// Letters are 16 times this high, on a screen 540 high whatever its pixels.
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

/// Larger letters would not fit the texture that holds them.
const MAX_FONT: f32 = 200.0;

/// Where one line lands in a frame, in pixels from the top left.
pub(crate) struct Placed {
    pub rect: [i32; 4],
    /// The declared size did not fit the frame.
    pub shrunk: bool,
    /// The first letter that the font does not have.
    pub missing: Option<char>,
}

/// Lets a context draw the letters of a font of the game, those that the ones before
/// it lack. Again with the same one does nothing.
fn add(context: &Context, font: &'static [u8]) {
    use egui::epaint::text::{FontData, FontInsert, FontPriority, InsertFontFamily};
    let families = [egui::FontFamily::Proportional, egui::FontFamily::Monospace];
    let families = families.map(|family| InsertFontFamily {
        family,
        priority: FontPriority::Lowest,
    });
    context.add_font(FontInsert::new(
        &format!("game {:p}", font.as_ptr()),
        FontData::from_static(font),
        families.into(),
    ));
}

impl crate::World {
    /// A font of the game, from the bytes of a TTF or OTF file, normally
    /// `include_bytes!`, for the letters that the engine's own lacks, in `Text` and in
    /// menus: another alphabet, symbols, icons. Call it in `setup`. A file that is not
    /// a font stops the game.
    pub fn add_font(&mut self, font: &'static [u8]) {
        self.fonts.push(font);
        add(self.parts.ui.context(), font);
    }
}

/// Lays out the lines of a frame, for the renderer and for `describe`.
pub(crate) fn paint(
    context: &Context,
    fonts: &[&'static [u8]],
    lines: &[Text],
    (width, height): (u32, u32),
) -> (Vec<Placed>, FullOutput) {
    let scale = height.max(1) as f32 / crate::ui::HEIGHT;
    let screen = crate::ui::screen((width, height));
    let mut input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
        ..RawInput::default()
    };
    for viewport in input.viewports.values_mut() {
        viewport.native_pixels_per_point = Some(scale);
    }
    fonts.iter().for_each(|font| add(context, font));
    context.begin_pass(input);
    let painter = context.layer_painter(LayerId::background());
    let placed = lines
        .iter()
        .map(|line| {
            let wanted = 16.0 * f32::from(line.size);
            let [r, g, b] = line.color.map(|v| (v * 255.0) as u8);
            let ink = Color32::from_rgb(r, g, b);
            let lay = |size: f32| {
                let font = FontId::proportional(size);
                painter.layout_no_wrap(line.text.clone(), font, Color32::PLACEHOLDER)
            };
            let mut size = wanted.min(MAX_FONT);
            let mut galley = lay(size);
            // Room for the shadow keeps a line at the edge whole.
            let room = screen.x * 0.95;
            if galley.size().x > room {
                size *= room / galley.size().x;
                galley = lay(size);
            }
            let extent = galley.size();
            let shadow = size / 16.0;
            let [x, y] = line.position;
            let start = vec2(x * screen.x, y * screen.y) - extent * 0.5;
            let start = start
                .min(screen - extent - vec2(shadow, shadow))
                .max(vec2(0.0, 0.0))
                .to_pos2();
            // A dark copy keeps any color readable.
            painter.galley_with_override_text_color(
                start + vec2(shadow, shadow),
                galley.clone(),
                Color32::BLACK,
            );
            painter.galley(start, galley, ink);
            let font = FontId::proportional(size);
            let missing = context.fonts_mut(|fonts| {
                line.text
                    .chars()
                    .find(|c| c.is_control() || !fonts.has_glyph(&font, *c))
            });
            let rect = [start.x, start.y, extent.x, extent.y];
            Placed {
                rect: rect.map(|v| (v * scale).round() as i32),
                shrunk: size < wanted,
                missing,
            }
        })
        .collect();
    (placed, context.end_pass())
}

thread_local! {
    /// Only measures: `describe` must not depend on a step or on a renderer.
    static MEASURE: Context = Context::default();
}

/// Where each line lands, without drawing it.
pub(crate) fn place(lines: &[Text], fonts: &[&'static [u8]], frame: (u32, u32)) -> Vec<Placed> {
    MEASURE.with(|context| {
        let (placed, mut output) = paint(context, fonts, lines, frame);
        // egui panics when texture changes are dropped by accident.
        output.textures_delta.clear();
        placed
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_of_the_game_is_taken_once_and_text_still_lands() {
        let all = egui::FontDefinitions::default();
        let std::borrow::Cow::Borrowed(font) = all.font_data.values().next().unwrap().font else {
            panic!("the font of egui is not borrowed");
        };
        let mut w = crate::World::default();
        w.add_font(font);
        let line = Text::new("a", [0.5, 0.5]);
        for _ in 0..2 {
            let [placed] = &place(std::slice::from_ref(&line), &w.fonts, (640, 480))[..] else {
                panic!()
            };
            assert!(placed.missing.is_none() && placed.rect[2] > 0);
        }
    }

    #[test]
    fn a_long_line_at_a_corner_stays_inside_the_frame() {
        for position in [[0., 0.], [1., 1.]] {
            let line = Text {
                size: 255,
                ..Text::new("W".repeat(64), position)
            };
            let [placed] = &place(&[line], &[], (640, 480))[..] else {
                panic!()
            };
            let [x, y, w, h] = placed.rect;
            assert!(placed.shrunk && placed.missing.is_none());
            assert!(w > 0 && x >= 0 && y >= 0 && x + w <= 640 && y + h <= 480);
        }
    }

    #[test]
    fn letters_the_font_lacks_are_told() {
        let line = Text::new("olá ção 漢", [0.5, 0.5]);
        assert_eq!(place(&[line], &[], (640, 480))[0].missing, Some('漢'));
    }
}
