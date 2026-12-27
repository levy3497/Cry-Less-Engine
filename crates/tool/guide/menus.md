## Menus

Menus are from [`egui`](https://docs.rs/egui/0.38.1) (feature `ui`), rebuilt every step inside a `tick`: `egui::Area::new(..).show(&w.ui(), ..)`.

- `describe` lists the widgets of the last step in `ui`: `{"role":"Button","label":"Play","rect":[x,y,width,height]}`, in pixels of `frame`. Typed text, a checked box and a slider number come in `value`; the text of a `Label` too. `disabled` marks what does not accept clicks.
- A new window takes one or two steps; only `click` already waits.
- The screen is always 540 points high.
- Letters that the default font lacks (another alphabet, symbols, icons): `w.add_font(include_bytes!("../resources/font.ttf"))` in `setup`, for `Text` and menus. For another look of the whole menu, set the fonts of `egui` itself.
- The game also receives the keys and the mouse. Before using them, ask whether the menu wants them, after showing the menu in the same step: `ui.is_pointer_over_egui() || ui.egui_is_using_pointer()` for the mouse and `ui.egui_wants_keyboard_input()` for the keyboard.
- A captured cursor does not reach menus, and the click after Esc captures it again. Call `w.capture_cursor(false)` while the menu is open.

## Pause and menus

The look of the menu belongs to the game. Before the code, decide in a comment: what material this world is made of, where the menu sits on screen and how the chosen item is seen. "A gray window in the middle" is not an answer, and a column of buttons is also only one of the shapes. Use `egui::Area`, which has no frame, draw each item and check with a `shot`:

```rust
use cryless::egui::{self, Painter, Rect, Response, Sense, Ui, Vec2, WidgetInfo, Role};

/// An item without a look: `draw` receives the area and whether it is chosen.
fn item(ui: &mut Ui, name: &str, size: Vec2, draw: impl FnOnce(&Painter, Rect, bool)) -> Response {
    let (area, r) = ui.allocate_exact_size(size, Sense::click());
    draw(ui.painter(), area, r.hovered() || r.has_focus());
    // Without this, `describe`, `click` and tests do not see the item.
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    r
}

fn pause_menu(w: &mut cryless::World, size: Vec2) {
    if w.just_pressed("escape") {
        w.pause(!w.paused());
    }
    if !w.paused() {
        return;
    }
    egui::Area::new(egui::Id::unique("pause")).show(&w.ui(), |ui| {
        if item(ui, "Continue", size, |p, area, on| {
            // Your drawing: `Painter` shapes, text, colors of the world.
        })
        .clicked()
        {
            w.pause(false);
        }
    });
}
```

## Your own font

The font is part of the look: do not leave the default. Put a `.ttf` or `.otf` in `resources/` and register it in `setup`:

```rust
use cryless::egui::{FontData, FontDefinitions, FontFamily, FontId};

/// In `setup`: `font(w, include_bytes!("../resources/title.ttf"))`.
fn font(w: &mut cryless::World, file: &'static [u8]) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("title".into(), FontData::from_static(file).into());
    fonts.families.insert(FontFamily::Name("title".into()), vec!["title".into()]);
    w.ui().set_fonts(fonts);
}

/// Use it in the `Painter` (`p.text`) or in `RichText::font`.
fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("title".into()))
}
```

- Use only a freely licensed font (OFL, for example) and put the license in a `LICENSE-font.txt` file of the project, which goes in the package. **Do not copy system fonts.** If there is no font in the project, ask the owner for one, suggesting which fits.
- Check that it has the accents of the game's language.
- The `Text` component always uses the default font: text in your font is drawn in `egui`.
