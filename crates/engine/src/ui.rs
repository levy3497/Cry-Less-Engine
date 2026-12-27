//! Menus with egui. One egui pass runs inside each fixed step, around the ticks
//! of the game, so menus repeat with the input and work without a window.
//! `render/menus.rs` draws the last step.

use crate::World;
use egui::accesskit::{Node, NodeId, Role, Toggled};
use egui::{
    ClippedPrimitive, Context, Event, FullOutput, Key, Modifiers, PointerButton, RawInput, Rect,
    TexturesDelta,
};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::HashMap;

/// Height of the screen in egui points, whatever its size in pixels.
pub(crate) const HEIGHT: f32 = 540.0;

pub(crate) fn screen((width, height): (u32, u32)) -> egui::Vec2 {
    egui::vec2(HEIGHT * width as f32 / height.max(1) as f32, HEIGHT)
}

/// What the player did, waiting for the next step.
#[derive(Default)]
pub(crate) struct Events {
    now: Vec<Event>,
    /// For the step after the next one.
    late: Vec<Event>,
}

impl Events {
    pub fn push(&mut self, event: Event) {
        self.now.push(event);
    }

    /// Takes the pointer away, and lets go of what it held. egui forgets the
    /// pressed widget in the step without a pointer, so the release, one step
    /// later, is not a click.
    pub fn leave(&mut self, held: impl Iterator<Item = Event>) {
        self.now.push(Event::PointerGone);
        let before = self.late.len();
        self.late.extend(held);
        if self.late.len() > before {
            self.late.push(Event::PointerGone);
        }
    }

    pub fn take(&mut self) -> Vec<Event> {
        std::mem::replace(&mut self.now, std::mem::take(&mut self.late))
    }
}

/// A fraction of the screen in points.
pub(crate) fn point([x, y]: [f32; 2], frame: (u32, u32)) -> egui::Pos2 {
    let size = screen(frame);
    egui::pos2(x * size.x, y * size.y)
}

/// The event for a key or mouse button, by the name that `World::pressed` uses.
pub(crate) fn button(
    name: &str,
    pressed: bool,
    pos: egui::Pos2,
    modifiers: Modifiers,
) -> Option<Event> {
    let button = match name {
        "mouse1" => PointerButton::Primary,
        "mouse2" => PointerButton::Secondary,
        "mouse3" => PointerButton::Middle,
        "shift" | "control" => return Some(Event::ModifiersChanged(modifiers)),
        _ => {
            // egui says "Home" where games say "home".
            let mut letters = name.chars();
            let first = letters.next()?.to_uppercase();
            let title: String = first.chain(letters).collect();
            let key = Key::from_name(match title.as_str() {
                "Pageup" => "PageUp",
                "Pagedown" => "PageDown",
                other => other,
            })?;
            return Some(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
    };
    Some(Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    })
}

pub(crate) struct Ui {
    context: Context,
    /// Of the last step, without its texture changes.
    output: FullOutput,
    /// They add up until someone draws them.
    textures: RefCell<TexturesDelta>,
    /// egui needs a clock that never goes back, and loading a game takes `tick` back.
    steps: u64,
}

impl Default for Ui {
    fn default() -> Self {
        let context = Context::default();
        context.enable_accesskit();
        // The screen always has the same height in points.
        context.options_mut(|o| o.zoom_with_keyboard = false);
        Self {
            context,
            output: FullOutput::default(),
            textures: Default::default(),
            steps: 0,
        }
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        // egui panics when texture changes are dropped by accident.
        self.textures.get_mut().clear();
    }
}

impl Ui {
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// Before the ticks of the game.
    pub fn begin(&mut self, frame: (u32, u32), events: Vec<Event>) {
        self.steps += 1;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, screen(frame))),
            time: Some(self.steps as f64 / 60.0),
            events,
            ..RawInput::default()
        };
        for viewport in input.viewports.values_mut() {
            viewport.native_pixels_per_point = Some(frame.1 as f32 / HEIGHT);
        }
        self.context.begin_pass(input);
        // Without its root, egui says that the pointer is always over a menu.
        self.context.root_ui(|_| {});
    }

    /// After the ticks of the game.
    pub fn end(&mut self) {
        let mut output = self.context.end_pass();
        let new = std::mem::take(&mut output.textures_delta);
        self.textures.get_mut().append(new);
        self.output = output;
    }

    /// The texture changes since the last call. Only for who uploads them now:
    /// egui sends each one once.
    pub fn take_textures(&self) -> TexturesDelta {
        self.textures.take()
    }

    /// Triangles of the last step for a frame this many pixels high, and the
    /// pixels in a point.
    pub fn shapes(&self, height: u32) -> (Vec<ClippedPrimitive>, f32) {
        let scale = height as f32 / HEIGHT;
        let shapes = self.output.shapes.clone();
        // Before the first step egui has no fonts, and refuses.
        if shapes.is_empty() {
            return (vec![], scale);
        }
        (self.context.tessellate(shapes, scale), scale)
    }

    /// What the last step showed, in the order it was added, for a frame this
    /// many pixels high.
    pub fn describe(&self, height: u32) -> Vec<Value> {
        let Some(update) = &self.output.platform_output.accesskit_update else {
            return vec![];
        };
        let nodes: HashMap<NodeId, &Node> = update.nodes.iter().map(|(id, n)| (*id, n)).collect();
        let mut shown = vec![];
        let mut next: Vec<NodeId> = update.tree.iter().map(|tree| tree.root).collect();
        while let Some(id) = next.pop() {
            let Some(node) = nodes.get(&id) else { continue };
            next.extend(node.children().iter().rev());
            shown.extend(entry(node, &nodes, height as f32 / HEIGHT));
        }
        shown
    }
}

/// None for what only groups others, the pieces of a text and the edges that
/// resize a window.
fn entry(node: &Node, nodes: &HashMap<NodeId, &Node>, scale: f32) -> Option<Value> {
    let name = |id| nodes.get(id).and_then(|n| n.label().or(n.value()));
    let label = node
        .label()
        .or_else(|| node.labelled_by().iter().find_map(name));
    let value = match node.toggled() {
        Some(Toggled::Mixed) => Some(json!("mixed")),
        Some(toggled) => Some(json!(toggled == Toggled::True)),
        None => node
            .value()
            .map(|v| json!(v))
            .or_else(|| node.numeric_value().map(|v| json!(v))),
    };
    let role = node.role();
    let input = egui::accessibility::is_input(role);
    let part = matches!(role, Role::TextRun | Role::Splitter);
    if part || (label.is_none() && value.is_none() && !input) {
        return None;
    }
    let mut entry = Map::new();
    entry.insert("role".into(), json!(format!("{role:?}")));
    if let Some(label) = label {
        entry.insert("label".into(), json!(label));
    }
    if let Some(value) = value {
        entry.insert("value".into(), value);
    }
    if node.is_disabled() {
        entry.insert("disabled".into(), json!(true));
    }
    if let Some(r) = node.bounds() {
        let [x0, y0, x1, y1] =
            [r.x0, r.y0, r.x1, r.y1].map(|v| (v * f64::from(scale)).round() as i32);
        entry.insert("rect".into(), json!([x0, y0, x1 - x0, y1 - y0]));
    }
    Some(Value::Object(entry))
}

impl World {
    /// The menus of the game, made with egui's own widgets inside a tick:
    /// `egui::Area::new(id).show(&w.ui(), |ui| ..)`. Show
    /// them again in every step. The screen is always 540 points high.
    ///
    /// The game sees the keys and the mouse too. Before using them, ask whether a
    /// menu has the pointer, `ui.is_pointer_over_egui() || ui.egui_is_using_pointer()`,
    /// or the keyboard, `ui.egui_wants_keyboard_input()`. A captured cursor never
    /// reaches a menu.
    pub fn ui(&self) -> Context {
        self.parts.ui.context.clone()
    }
}

#[cfg(test)]
mod tests {
    /// The menu item of the guide: no look of its own, seen only by its `widget_info`.
    #[test]
    fn a_hand_drawn_item_is_seen_and_clicked() {
        fn game() -> crate::Game {
            crate::Game::new().tick(|w| {
                egui::Area::new(egui::Id::unique("a")).show(&w.ui(), |ui| {
                    let size = egui::vec2(200.0, 40.0);
                    let (_, r) = ui.allocate_exact_size(size, egui::Sense::click());
                    let kind = egui::Role::Button;
                    r.widget_info(|| egui::WidgetInfo::labeled(kind, true, "Continuar"));
                    if r.clicked() {
                        w.pause(true);
                    }
                });
            })
        }
        crate::play(game, |p| {
            p.click("Continuar");
            assert!(p.world().paused());
        });
    }

    use crate::*;

    #[test]
    fn a_game_may_bring_its_own_font() {
        fn width(own: bool) -> f64 {
            let mut g = Game::new()
                .setup(move |w| {
                    // Hack stands for the file of a game: it comes with egui.
                    let mut fonts = egui::FontDefinitions::default();
                    let family = egui::FontFamily::Name("game".into());
                    let name = if own { "Hack" } else { "Ubuntu-Light" };
                    fonts.families.insert(family, vec![name.into()]);
                    w.ui().set_fonts(fonts);
                })
                .tick(|w| {
                    egui::Area::new(egui::Id::unique("a")).show(&w.ui(), |ui| {
                        let family = egui::FontFamily::Name("game".into());
                        let text = egui::RichText::new("iiiiiiiiii").family(family);
                        ui.label(text);
                    });
                });
            g.handle(&serde_json::json!({"op": "step", "n": 2}));
            let seen = g.handle(&serde_json::json!({"op": "describe"}));
            seen["ui"][0]["rect"][2].as_f64().unwrap()
        }
        assert!(width(true) > width(false) * 1.5);
    }

    #[derive(Clone, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
    struct Menu {
        clicks: u32,
        shots: u32,
        name: String,
        scroll: f32,
        capture: bool,
    }

    fn show(w: &mut World) {
        let (id, mut menu) = w.each::<Menu>().remove(0);
        let ui = w.ui();
        egui::Window::new("Menu")
            .fixed_pos([100.0, 100.0])
            .show(&ui, |ui| {
                if ui.button("Jogar").clicked() {
                    menu.clicks += 1;
                }
                let label = ui.label("Nome");
                ui.text_edit_singleline(&mut menu.name)
                    .labelled_by(label.id);
                ui.add(egui::ProgressBar::new(0.25));
                ui.add_enabled(false, egui::Checkbox::new(&mut true, "Som"));
                let area = egui::ScrollArea::vertical().max_height(40.0);
                let area = area.show(ui, |ui| {
                    (0..20).for_each(|_| {
                        ui.allocate_space(egui::vec2(50.0, 20.0));
                    });
                });
                menu.scroll = area.state.clamped_offset().y;
            });
        // As the documentation of `World::ui` says.
        let busy = ui.is_pointer_over_egui() || ui.egui_is_using_pointer();
        if w.just_pressed("mouse1") && !busy {
            menu.shots += 1;
        }
        w.capture_cursor(menu.capture);
        w.set(id, menu);
    }

    /// With the menu already laid out.
    fn game() -> Game {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .register::<Menu>()
            .saves("menus")
            .setup(|w| {
                w.spawn((Name("menu".into()), Menu::default()));
            })
            .tick(show);
        step(&mut g, 3);
        g
    }

    fn send(g: &mut Game, request: Value) {
        let reply = g.handle(&request);
        assert!(reply["error"].is_null(), "{request}: {reply}");
    }

    fn step(g: &mut Game, n: u64) {
        send(g, json!({"op":"step","n":n}));
    }

    fn input(g: &mut Game, mut request: Value) {
        request["op"] = json!("input");
        send(g, request);
        step(g, 1);
    }

    fn menu(g: &Game) -> Menu {
        g.world.each::<Menu>().remove(0).1
    }

    /// A widget by its label, or by its role.
    fn find(g: &mut Game, name: &str) -> Value {
        let seen = g.handle(&json!({"op":"describe"}));
        let ui = seen["ui"].as_array().unwrap();
        let found = ui.iter().find(|e| e["label"] == name || e["role"] == name);
        found.unwrap_or_else(|| panic!("no {name}: {ui:?}")).clone()
    }

    /// The middle of a widget, as a fraction of the frame of `describe`.
    fn middle(g: &mut Game, name: &str) -> [f32; 2] {
        let [x, y, w, h]: [f32; 4] = serde_json::from_value(find(g, name)["rect"].take()).unwrap();
        assert!(x >= 0.0 && y >= 0.0 && w > 5.0 && h > 5.0);
        let at = [(x + w / 2.0) / 960.0, (y + h / 2.0) / 540.0];
        assert!(x + w <= 960.0 && y + h <= 540.0);
        at
    }

    fn click(g: &mut Game, at: [f32; 2]) {
        input(g, json!({"cursor": at, "held": ["mouse1"]}));
        input(g, json!({"held": []}));
    }

    #[test]
    fn describe_lists_the_widgets_in_order() {
        let mut g = game();
        let seen = g.handle(&json!({"op":"describe"}));
        let mut ui = seen["ui"].clone();
        for entry in ui.as_array_mut().unwrap() {
            let rect = entry.as_object_mut().unwrap().remove("rect");
            assert!(rect.is_some_and(|r| r[2].as_i64() > Some(0)), "{entry}");
        }
        assert_eq!(
            ui,
            json!([
                {"role":"Window","label":"Menu"},
                {"role":"Button","label":"Hide"},
                {"role":"Button","label":"Jogar"},
                {"role":"Label","value":"Nome"},
                {"role":"TextInput","label":"Nome","value":""},
                {"role":"ProgressIndicator","value":25.0},
                {"role":"CheckBox","label":"Som","value":true,"disabled":true},
            ])
        );
    }

    #[test]
    fn a_click_works_once_and_only_on_the_button() {
        let mut g = game();
        let at = middle(&mut g, "Jogar");
        // The cursor was never there before: it moves first, then presses.
        input(&mut g, json!({"held": ["mouse1"], "cursor": at}));
        assert_eq!(menu(&g).clicks, 0);
        input(&mut g, json!({"held": []}));
        assert_eq!((menu(&g).clicks, menu(&g).shots), (1, 0));
        step(&mut g, 5);
        click(&mut g, [0.9, 0.9]);
        step(&mut g, 5);
        assert_eq!((menu(&g).clicks, menu(&g).shots), (1, 1));
    }

    #[test]
    fn a_game_without_menus_keeps_the_pointer() {
        let mut g = Game::new().setup(|w| w.gravity = [0.0, -9.81, 0.0]);
        input(&mut g, json!({"cursor": [0.5, 0.5]}));
        step(&mut g, 2);
        assert!(!g.world.ui().is_pointer_over_egui());
        assert_eq!(g.handle(&json!({"op":"describe"}))["ui"], json!([]));
    }

    #[test]
    fn a_click_follows_the_size_of_the_window() {
        let mut g = game();
        let at = middle(&mut g, "Jogar");
        g.world.input.frame = Some((1600, 900));
        step(&mut g, 2);
        assert_eq!(g.world.ui().pixels_per_point(), 900.0 / 540.0);
        click(&mut g, at);
        assert_eq!(menu(&g).clicks, 1);
    }

    #[test]
    fn typing_reaches_the_field_that_was_clicked() {
        let mut g = game();
        input(&mut g, json!({"text": "x"}));
        assert!(!g.world.ui().egui_wants_keyboard_input());
        let at = middle(&mut g, "Nome");
        click(&mut g, at);
        assert!(g.world.ui().egui_wants_keyboard_input());
        input(&mut g, json!({"text": "ação"}));
        assert_eq!(menu(&g).name, "ação");
        step(&mut g, 1);
        assert_eq!(find(&mut g, "TextInput")["value"], "ação");
        input(&mut g, json!({"held": ["backspace"]}));
        assert_eq!(menu(&g).name, "açã");
        // The window repeats a key that stays down.
        g.world.input.tell_ui("backspace", true);
        step(&mut g, 1);
        assert_eq!(menu(&g).name, "aç");
        input(&mut g, json!({"held": ["home"]}));
        input(&mut g, json!({"held": ["delete"]}));
        assert_eq!(menu(&g).name, "ç");
        // Control and A select everything; the letter is not text.
        input(&mut g, json!({"held": ["control", "a"], "text": "a"}));
        input(&mut g, json!({"held": [], "text": "b"}));
        assert_eq!(menu(&g).name, "b");
        let bad = json!({"op":"input","held":["mouse1"],"text":"a\n"});
        assert!(g.handle(&bad)["error"].is_string());
        assert!(!g.world.pressed("mouse1"));
    }

    #[test]
    fn the_wheel_scrolls_what_is_under_the_cursor() {
        let mut g = game();
        let [x, y] = middle(&mut g, "Som");
        input(&mut g, json!({"cursor": [0.9, 0.9], "wheel": -1.0}));
        step(&mut g, 20);
        assert_eq!(menu(&g).scroll, 0.0);
        input(
            &mut g,
            json!({"cursor": [x, y + 40.0 / 540.0], "wheel": -1.0}),
        );
        step(&mut g, 20);
        assert!(menu(&g).scroll > 10.0);
    }

    #[test]
    fn losing_focus_is_not_a_click() {
        let mut g = game();
        let at = middle(&mut g, "Jogar");
        input(&mut g, json!({"cursor": at, "held": ["mouse1"]}));
        g.world.input.lose_focus();
        step(&mut g, 3);
        assert!(!g.world.ui().input(|i| i.pointer.any_down()));
        assert!(!g.world.ui().is_pointer_over_egui());
        assert_eq!(menu(&g).clicks, 0);
        click(&mut g, at);
        assert_eq!(menu(&g).clicks, 1);
    }

    #[test]
    fn a_captured_cursor_does_not_reach_the_menu() {
        let mut g = game();
        let at = middle(&mut g, "Jogar");
        let capture = |g: &mut Game, on| {
            let (id, menu) = g.world.each::<Menu>().remove(0);
            g.world.set(
                id,
                Menu {
                    capture: on,
                    ..menu
                },
            );
            step(g, 3);
        };
        input(&mut g, json!({"cursor": at}));
        assert!(g.world.ui().is_pointer_over_egui());
        capture(&mut g, true);
        assert!(!g.world.ui().is_pointer_over_egui());
        click(&mut g, at);
        // The click that captures it again after Esc is not for the menu either.
        input(&mut g, json!({"held": ["escape"]}));
        input(&mut g, json!({"held": [], "cursor": at}));
        assert!(g.world.ui().is_pointer_over_egui());
        click(&mut g, at);
        step(&mut g, 1);
        assert!(!g.world.ui().is_pointer_over_egui());
        assert_eq!(menu(&g).clicks, 0);
        capture(&mut g, false);
        click(&mut g, at);
        assert_eq!(menu(&g).clicks, 1);
    }

    /// Esc pauses a game with a captured cursor, and a button goes on.
    #[test]
    fn a_menu_works_while_the_game_is_paused() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                let ball = (
                    Pos([0.0, 50.0, 0.0]),
                    Shape::Sphere(0.5),
                    Collider::from(Shape::Sphere(0.5)),
                    Body {
                        friction: 0.5,
                        ..Body::new(10.0)
                    },
                );
                w.spawn(ball);
            })
            .tick(|w| {
                if w.just_pressed("escape") {
                    w.pause(true);
                }
                if w.paused() {
                    egui::Window::new("Pausa").show(&w.ui(), |ui| {
                        if ui.button("Continuar").clicked() {
                            w.pause(false);
                        }
                    });
                }
                w.capture_cursor(!w.paused());
            });
        let height = |g: &Game| g.world.each::<Pos>()[0].1.0[1];
        step(&mut g, 5);
        input(&mut g, json!({"held": ["escape"]}));
        input(&mut g, json!({"held": []}));
        step(&mut g, 3);
        let held = height(&g);
        let at = middle(&mut g, "Continuar");
        input(&mut g, json!({"cursor": at, "held": ["mouse1"]}));
        assert_eq!((g.world.paused(), height(&g)), (true, held));
        input(&mut g, json!({"held": []}));
        step(&mut g, 2);
        assert!(!g.world.paused() && g.world.cursor_captured());
        assert!(height(&g) < held);
    }

    #[test]
    fn a_menu_survives_loading_an_earlier_game() {
        let mut g = game();
        let at = middle(&mut g, "Jogar");
        g.world.save("slot");
        step(&mut g, 200);
        let time = |g: &Game| g.world.ui().input(|i| i.time);
        let before = time(&g);
        g.world.load("slot");
        step(&mut g, 1);
        assert_eq!((g.world.save_error(), g.world.tick()), (None, 4));
        step(&mut g, 1);
        assert!(time(&g) > before);
        click(&mut g, at);
        assert_eq!(menu(&g).clicks, 1);
        assert_eq!(find(&mut g, "Jogar")["role"], "Button");
    }

    #[test]
    fn menus_repeat_exactly_and_keep_the_textures_for_who_draws() {
        let play = || {
            let mut g = game();
            for name in ["Jogar", "Nome"] {
                let at = middle(&mut g, name);
                click(&mut g, at);
            }
            input(&mut g, json!({"text": "ação"}));
            let [x, y] = middle(&mut g, "Som");
            input(
                &mut g,
                json!({"cursor": [x, y + 40.0 / 540.0], "wheel": -2.0}),
            );
            // The scroll is still gliding.
            step(&mut g, 2);
            assert!(menu(&g).scroll > 0.0);
            let mut textures = g.world.parts.ui.take_textures();
            let fonts = textures.set.remove(&egui::TextureId::default()).unwrap();
            textures.clear();
            // The first change is the whole texture.
            assert!(fonts[0].is_whole());
            let seen = g.handle(&json!({"op":"describe"}));
            (seen, g.handle(&json!({"op":"query"})))
        };
        assert_eq!(play(), play());
    }
}
