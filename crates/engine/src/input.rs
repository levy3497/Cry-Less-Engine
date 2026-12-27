//! Keys and mouse. The window and the `input` request feed the same functions,
//! so a test through `Game::handle` covers what a player does.

#[cfg(feature = "ui")]
use crate::ui;
use crate::{FRAME, World, describe};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeSet;

/// How the mouse cursor looks over the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub enum Cursor {
    #[default]
    Arrow,
    Hand,
    Crosshair,
    Text,
    Move,
    Hidden,
    /// The image of `World::set_cursor_image`.
    Image,
}

impl Cursor {
    pub(crate) fn icon(self) -> winit::window::CursorIcon {
        use winit::window::CursorIcon as Icon;
        match self {
            Self::Arrow | Self::Hidden | Self::Image => Icon::Default,
            Self::Hand => Icon::Pointer,
            Self::Crosshair => Icon::Crosshair,
            Self::Text => Icon::Text,
            Self::Move => Icon::Move,
        }
    }
}

/// A cursor of the game's own.
pub(crate) struct CursorImage {
    /// As the game gave it, to tell when it changes.
    png: Vec<u8>,
    /// Four bytes a pixel, row by row.
    pub rgba: Vec<u8>,
    pub size: [u16; 2],
    /// The pixel that points.
    pub hot: [u16; 2],
}

/// The largest side of a cursor image; systems refuse or shrink larger ones.
const LARGEST: u32 = 256;

fn read_cursor(bytes: &[u8], hot: [u16; 2]) -> Result<CursorImage, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > LARGEST || height > LARGEST {
        return Err(format!("it is larger than {LARGEST} pixels"));
    }
    if u32::from(hot[0]) >= width || u32::from(hot[1]) >= height {
        return Err("the pixel that points is outside it".into());
    }
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("it is too large")?];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    pixels.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels,
        // Gray with its alpha.
        _ => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
    };
    Ok(CursorImage {
        png: bytes.to_vec(),
        rgba,
        size: [width as u16, height as u16],
        hot,
    })
}

#[derive(Default)]
pub(crate) struct Input {
    held: BTreeSet<String>,
    /// Pressed since the last step, even if already released.
    just: BTreeSet<String>,
    /// Let go since the last step.
    released: BTreeSet<String>,
    moved: [f32; 2],
    wheel: f32,
    cursor: Option<[f32; 2]>,
    pub shape: Cursor,
    pub image: Option<std::sync::Arc<CursorImage>>,
    /// Frames a second at most; 0 has no limit but the screen's.
    pub frame_limit: u32,
    /// Left and right sticks of the controller: right and up.
    pub sticks: [[f32; 2]; 2],
    /// The last thing the player touched was a controller.
    pad: bool,
    /// How strong the controller shakes, and for how many more steps.
    rumble: (f32, u32),
    /// The game wants the cursor captured.
    capture: bool,
    /// The player took it back, until the next click.
    freed: bool,
    pub fullscreen: bool,
    /// Window size in pixels; none without a window.
    pub frame: Option<(u32, u32)>,
    /// The same input, on its way to the menus.
    #[cfg(feature = "ui")]
    pub ui: ui::Events,
}

#[derive(Deserialize)]
struct Request {
    held: Option<BTreeSet<String>>,
    moved: Option<[f32; 2]>,
    cursor: Option<[f32; 2]>,
    wheel: Option<f32>,
    text: Option<String>,
    left_stick: Option<[f32; 2]>,
    right_stick: Option<[f32; 2]>,
}

impl Input {
    pub fn press(&mut self, name: String) {
        let captured = self.captured();
        match name.as_str() {
            "escape" => self.freed = self.capture,
            "f11" => self.fullscreen = !self.fullscreen,
            _ if name.starts_with("mouse") => self.freed = false,
            _ => {}
        }
        if self.captured() && !captured {
            self.leave_ui();
        }
        self.pad = name.starts_with("pad_");
        self.just.insert(name.clone());
        self.held.insert(name.clone());
        self.tell_ui(&name, true);
    }

    #[cfg(feature = "gamepad")]
    pub fn held_names(&self) -> Vec<String> {
        self.held.iter().cloned().collect()
    }

    /// Held without counting as pressed now.
    pub fn hold(&mut self, name: String) {
        self.held.insert(name);
    }

    pub fn release(&mut self, name: &str) {
        if self.held.remove(name) {
            self.released.insert(name.into());
            self.tell_ui(name, false);
        }
    }

    /// A key or button goes to the menus. Also for the repetition of a held key,
    /// which only they want.
    pub fn tell_ui(&mut self, name: &str, pressed: bool) {
        #[cfg(feature = "ui")]
        if !(name.starts_with("mouse") && self.captured()) {
            let event = ui::button(name, pressed, self.point(), self.modifiers());
            event.into_iter().for_each(|e| self.ui.push(e));
        }
    }

    fn leave_ui(&mut self) {
        #[cfg(feature = "ui")]
        {
            let (at, modifiers) = (self.point(), self.modifiers());
            let mouse = self.held.iter().filter(|name| name.starts_with("mouse"));
            self.ui
                .leave(mouse.filter_map(|name| ui::button(name, false, at, modifiers)));
        }
    }

    #[cfg(feature = "ui")]
    fn modifiers(&self) -> egui::Modifiers {
        let control = self.held.contains("control");
        egui::Modifiers {
            shift: self.held.contains("shift"),
            alt: self.held.contains("alt"),
            ctrl: control,
            command: control,
            ..Default::default()
        }
    }

    #[cfg(feature = "ui")]
    fn point(&self) -> egui::Pos2 {
        ui::point(self.cursor.unwrap_or([0.5; 2]), self.frame())
    }

    pub fn frame(&self) -> (u32, u32) {
        self.frame.unwrap_or(FRAME)
    }

    /// Typed text, for the field that has the keyboard. Enter, Backspace and the
    /// like, and shortcuts with Control, are keys and not text.
    pub fn type_text(&mut self, text: &str) {
        if !text.contains(char::is_control) && !self.held.contains("control") {
            #[cfg(feature = "ui")]
            self.ui.push(egui::Event::Text(text.into()));
        }
    }

    /// Releases would go to another window, so nothing stays held.
    pub fn lose_focus(&mut self) {
        self.leave_ui();
        #[cfg(feature = "ui")]
        self.ui.push(egui::Event::WindowFocused(false));
        self.released.append(&mut self.held);
        self.sticks = Default::default();
        self.freed = self.capture;
    }

    pub fn move_by(&mut self, [x, y]: [f32; 2]) {
        if x != 0.0 || y != 0.0 {
            self.pad = false;
        }
        // A freed cursor is on its way elsewhere and must not turn the camera.
        if !self.freed {
            self.moved = [self.moved[0] + x, self.moved[1] + y];
        }
    }

    pub fn move_to(&mut self, at: [f32; 2]) {
        if self.cursor != Some(at) {
            self.pad = false;
        }
        self.cursor = Some(at.map(|v| v.clamp(0.0, 1.0)));
        if !self.captured() {
            #[cfg(feature = "ui")]
            self.ui.push(egui::Event::PointerMoved(self.point()));
        }
    }

    pub fn scroll(&mut self, notches: f32) {
        self.wheel += notches;
        if notches != 0.0 && !self.captured() {
            #[cfg(feature = "ui")]
            self.ui.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, notches),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: self.modifiers(),
            });
        }
    }

    /// The strength of the shake now.
    pub fn rumble(&self) -> f32 {
        if self.rumble.1 > 0 {
            self.rumble.0
        } else {
            0.0
        }
    }

    pub fn captured(&self) -> bool {
        self.capture && !self.freed
    }

    /// A stick away from rest counts as touching the controller.
    pub fn touched_sticks(&mut self) {
        if self.sticks.as_flattened().iter().any(|v| v.abs() > 0.3) {
            self.pad = true;
        }
    }

    /// Forgets what belongs to a single step.
    pub fn end_step(&mut self) {
        self.just.clear();
        self.released.clear();
        self.moved = [0.0; 2];
        self.wheel = 0.0;
        self.rumble.1 = self.rumble.1.saturating_sub(1);
    }

    /// Applies an `input` request; what it leaves out stays as it was.
    pub fn request(&mut self, request: &Value) -> Result<(), String> {
        let r = Request::deserialize(request).map_err(|_| {
            "`held` must be a list of names, `moved` and `cursor` two numbers, `wheel` a number, `text` a text"
        })?;
        let numbers = r.moved.into_iter().flatten().chain(r.wheel);
        if numbers.into_iter().any(|v| !v.is_finite()) {
            return Err("`moved` and `wheel` are too large".into());
        }
        if r.cursor
            .is_some_and(|c| c.iter().any(|v| !(0.0..=1.0).contains(v)))
        {
            return Err("`cursor` must be fractions of the screen, 0 to 1".into());
        }
        let mut sticks = [r.left_stick, r.right_stick]
            .into_iter()
            .flatten()
            .flatten();
        if sticks.any(|v| !(-1.0..=1.0).contains(&v)) {
            return Err("`left_stick` and `right_stick` go from -1 to 1".into());
        }
        let text = r.text.unwrap_or_default();
        if text.contains(char::is_control) {
            return Err("`text` is only what is typed; hold \"enter\" or \"tab\" instead".into());
        }
        // The buttons act where the cursor goes, not where it was.
        if let Some(at) = r.cursor {
            self.move_to(at);
        }
        if let Some(mut held) = r.held {
            // As in the window, where a letter or digit goes also by its place.
            let places: Vec<_> = held
                .iter()
                .filter(|name| name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric()))
                .map(|name| format!("at:{}", name.to_ascii_lowercase()))
                .collect();
            held.extend(places);
            for name in self.held.difference(&held).cloned().collect::<Vec<_>>() {
                self.release(&name);
            }
            // First what changes the meaning of the others, such as in Control and A.
            let (first, then): (Vec<_>, Vec<_>) = held
                .into_iter()
                .partition(|name| name == "control" || name == "shift");
            for name in first.into_iter().chain(then) {
                if !self.held.contains(&name) {
                    self.press(name);
                }
            }
        }
        if !text.is_empty() {
            self.type_text(&text);
        }
        for (stick, at) in self.sticks.iter_mut().zip([r.left_stick, r.right_stick]) {
            *stick = at.unwrap_or(*stick);
        }
        self.touched_sticks();
        self.move_by(r.moved.unwrap_or_default());
        self.scroll(r.wheel.unwrap_or_default());
        Ok(())
    }
}

impl World {
    /// Whether a key ("w", "space", "up", "escape") or a mouse button is down:
    /// "mouse1" is left, "mouse2" right, "mouse3" middle, "mouse4" and "mouse5"
    /// the side ones. Letters and digits also go by their place on an American
    /// keyboard, as "at:w", which does not change with the layout. A press shorter than a
    /// step counts for one step.
    pub fn pressed(&self, name: &str) -> bool {
        self.input.held.contains(name) || self.just_pressed(name)
    }

    /// Where the left stick of the controller points, right and up, each from
    /// -1 to 1. Its buttons are names for `pressed`: "pad_south" (A on Xbox),
    /// "pad_east", "pad_west", "pad_north", "pad_up", "pad_down", "pad_left",
    /// "pad_right", "pad_l1", "pad_r1", "pad_l2", "pad_r2", "pad_l3", "pad_r3",
    /// "pad_start" and "pad_select". A window reads real controllers only with
    /// the `gamepad` feature.
    // shortcut: every controller counts as the same one; number them when a
    // game has two players on one screen.
    pub fn left_stick(&self) -> [f32; 2] {
        self.input.sticks[0]
    }

    pub fn right_stick(&self) -> [f32; 2] {
        self.input.sticks[1]
    }

    /// Shakes the controller, with a strength from 0 to 1, for some seconds. A
    /// new call takes the place of the last; 0 stops it.
    pub fn rumble(&mut self, strength: f32, seconds: f32) {
        let steps = (seconds * 60.0).ceil() as u32;
        self.input.rumble = (strength.clamp(0.0, 1.0), steps);
    }

    /// Whether it went down since the previous step.
    pub fn just_pressed(&self, name: &str) -> bool {
        self.input.just.contains(name)
    }

    /// Whether it was let go since the previous step, such as to shoot a bow.
    /// Losing the window lets go of everything.
    pub fn just_released(&self, name: &str) -> bool {
        self.input.released.contains(name)
    }

    /// Every name that went down since the previous step, for a screen where
    /// the player chooses their keys.
    pub fn presses(&self) -> Vec<String> {
        self.input.just.iter().cloned().collect()
    }

    /// Whether the player last used a controller, not the keyboard or mouse:
    /// which button names to show, and whether the cursor still aims.
    pub fn using_gamepad(&self) -> bool {
        self.input.pad
    }

    pub fn set_cursor_shape(&mut self, shape: Cursor) {
        self.input.shape = shape;
    }

    /// Shows a PNG of the game's own as the cursor, up to 256 pixels wide and
    /// tall. `hot` is the pixel that points, from the top left.
    /// `set_cursor_shape` goes back to the system's. It may be called on every
    /// step.
    #[track_caller]
    pub fn set_cursor_image(&mut self, png: &[u8], hot: [u16; 2]) {
        let same = self
            .input
            .image
            .as_ref()
            .is_some_and(|image| image.png == png && image.hot == hot);
        if !same {
            match read_cursor(png, hot) {
                Ok(image) => self.input.image = Some(image.into()),
                Err(error) => panic!("cannot use the cursor image: {error}"),
            }
        }
        self.input.shape = Cursor::Image;
    }

    /// Draws at most this many frames a second, such as 30 to spare a battery; 0,
    /// the start, follows the screen, which a limit never goes above. The game
    /// still runs 60 steps a second. Below 10 counts as 10.
    pub fn set_frame_limit(&mut self, fps: u32) {
        self.input.frame_limit = if fps == 0 { 0 } else { fps.max(10) };
    }

    pub fn frame_limit(&self) -> u32 {
        self.input.frame_limit
    }

    /// How far the mouse moved in this step, about in pixels: right and down.
    pub fn mouse_moved(&self) -> [f32; 2] {
        self.input.moved
    }

    /// Notches of the wheel in this step, positive away from the player.
    pub fn wheel(&self) -> f32 {
        self.input.wheel
    }

    /// The cursor as fractions of the screen from the top left. The center while
    /// captured or before the mouse is first seen.
    pub fn cursor(&self) -> [f32; 2] {
        let free = self.input.cursor.filter(|_| !self.cursor_captured());
        free.unwrap_or([0.5; 2])
    }

    /// Hides and holds the cursor, for a first person camera. Esc or losing focus
    /// frees it until the next click; pass false to give it back.
    pub fn capture_cursor(&mut self, on: bool) {
        let input = &mut self.input;
        let captured = input.captured();
        input.capture = on;
        input.freed &= on;
        if input.captured() && !captured {
            input.leave_ui();
        }
    }

    /// False also while the player has freed it, a good moment to pause.
    pub fn cursor_captured(&self) -> bool {
        self.input.captured()
    }

    /// Fills the screen or goes back to a window. F11 does the same, so call it
    /// when the player chooses and not in every step.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.input.fullscreen = on;
    }

    pub fn fullscreen(&self) -> bool {
        self.input.fullscreen
    }

    /// The ends of a line from the camera through a point of the screen, for
    /// `ray`: `let (from, to) = w.camera_ray(w.cursor());`.
    pub fn camera_ray(&self, at: [f32; 2]) -> ([f32; 3], [f32; 3]) {
        describe::View::new(self, self.input.frame()).ray(at)
    }

    /// Where a point of the world shows, as fractions of the screen; the other
    /// way of `camera_ray`. None when behind the camera or off the screen. For a
    /// label on an object, put your text there on each step.
    pub fn screen_point(&self, at: [f32; 3]) -> Option<[f32; 2]> {
        describe::View::new(self, self.input.frame()).point(at.into())
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    /// Writes what the game sees in each step into its own component.
    #[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
    struct Log(Vec<Value>);

    #[test]
    fn a_leaning_camera_turns_the_picture_the_other_way() {
        let mut w = World {
            camera: Camera::perspective(60.0),
            ..World::default()
        };
        (w.camera.eye, w.camera.target) = ([0.0, 0.0, 5.0], [0.0; 3]);
        let level = w.screen_point([1.0, 0.0, 0.0]).unwrap();
        assert!(level[0] > 0.5 && (level[1] - 0.5).abs() < 1e-5, "{level:?}");
        // Leaning a quarter turn to the right, what was on the right is on top.
        w.camera.roll = 90.0;
        let leaning = w.screen_point([1.0, 0.0, 0.0]).unwrap();
        assert!(
            leaning[1] < 0.5 && (leaning[0] - 0.5).abs() < 1e-5,
            "{leaning:?}"
        );
    }

    fn game() -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .register::<Log>()
            .setup(|w| {
                w.spawn((Name("log".into()), Log::default()));
            })
            .tick(|w| {
                let seen = json!({
                    "down": w.pressed("mouse1"),
                    "just": w.just_pressed("mouse1"),
                    "moved": w.mouse_moved(),
                    "wheel": w.wheel(),
                    "cursor": w.cursor(),
                });
                let (id, mut log) = w.each::<Log>().remove(0);
                log.0.push(seen);
                w.set(id, log);
            })
    }

    fn play(g: &mut Game, script: &[Value]) -> Value {
        for request in script {
            let reply = g.handle(request);
            assert!(reply["error"].is_null(), "{request}: {reply}");
        }
        g.handle(&json!({"op":"query","name":"log"}))["objects"][0]["Log"].take()
    }

    fn step(n: u64) -> Value {
        json!({"op":"step","n":n})
    }

    #[test]
    fn a_release_is_told_for_one_step() {
        let mut g = crate::Game::new();
        g.handle(&serde_json::json!({"op": "input", "held": ["at:w", "mouse4"]}));
        assert_eq!(g.world.presses(), ["at:w", "mouse4"]);
        g.handle(&serde_json::json!({"op": "step", "n": 1}));
        g.handle(&serde_json::json!({"op": "input", "held": ["mouse4"]}));
        assert!(g.world.just_released("at:w") && !g.world.just_released("mouse4"));
        g.handle(&serde_json::json!({"op": "step", "n": 1}));
        assert!(!g.world.just_released("at:w"));
        g.handle(&serde_json::json!({"op": "input", "held": ["w"]}));
        assert!(g.world.pressed("w") && g.world.pressed("at:w"));
    }

    #[test]
    fn mouse_input_lasts_one_step_and_repeats_exactly() {
        let script = [
            json!({"op":"input","held":["mouse1"],"moved":[3.0,-2.0],"cursor":[0.25,0.75],"wheel":1.0}),
            json!({"op":"input","moved":[1.0,0.0],"wheel":1.0}),
            step(2),
        ];
        let log = play(&mut game(), &script);
        let at = json!([0.25, 0.75]);
        assert_eq!(
            log,
            json!([
                {"down":true,"just":true,"moved":[4.0,-2.0],"wheel":2.0,"cursor":at},
                {"down":true,"just":false,"moved":[0.0,0.0],"wheel":0.0,"cursor":at},
            ])
        );
        assert_eq!(log, play(&mut game(), &script));
    }

    #[test]
    fn a_click_shorter_than_a_step_is_seen_once() {
        let log = play(
            &mut game(),
            &[
                json!({"op":"input","held":["mouse1"]}),
                json!({"op":"input","held":[]}),
                step(2),
            ],
        );
        assert_eq!(
            (&log[0]["down"], &log[0]["just"]),
            (&json!(true), &json!(true))
        );
        assert_eq!(
            (&log[1]["down"], &log[1]["just"]),
            (&json!(false), &json!(false))
        );
    }

    #[test]
    fn escape_and_focus_free_the_cursor_until_a_click() {
        let window = |g: &mut Game| g.handle(&json!({"op":"query"}))["window"].take();
        let held = |g: &mut Game, name: &str| {
            g.handle(&json!({"op":"input","held":[name]}));
        };
        // Asking again in every step must not undo Esc.
        let mut g = game().tick(|w| w.capture_cursor(!w.pressed("m")));
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], true);
        g.handle(&json!({"op":"input","cursor":[0.0,0.0]}));
        assert_eq!(g.world.cursor(), [0.5; 2]);

        held(&mut g, "escape");
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], false);
        assert_eq!(g.world.cursor(), [0.0; 2]);
        g.handle(&json!({"op":"input","moved":[9.0,9.0]}));
        assert_eq!(g.world.mouse_moved(), [0.0; 2]);
        held(&mut g, "mouse1");
        assert_eq!(window(&mut g)["captured"], true);

        g.world.input.lose_focus();
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], false);
        assert!(!g.world.pressed("mouse1"));
        held(&mut g, "mouse1");
        assert_eq!(window(&mut g)["captured"], true);

        held(&mut g, "m");
        g.handle(&step(1));
        assert_eq!(window(&mut g)["captured"], false);
    }

    #[test]
    fn a_cursor_image_and_a_frame_limit_are_kept() {
        let mut png = vec![];
        let mut encoder = png::Encoder::new(&mut png, 2, 1);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0, 255]).unwrap();
        writer.finish().unwrap();
        let mut w = World::default();
        w.set_cursor_image(&png, [1, 0]);
        let first = w.input.image.clone().unwrap();
        assert_eq!(first.rgba, [0, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!((first.size, w.input.shape), ([2, 1], Cursor::Image));
        w.set_cursor_shape(Cursor::Hand);
        w.set_cursor_image(&png, [1, 0]);
        assert!(std::sync::Arc::ptr_eq(
            &first,
            w.input.image.as_ref().unwrap()
        ));
        assert_eq!(w.input.shape, Cursor::Image);
        assert!(crate::input::read_cursor(&png, [2, 0]).is_err());

        w.set_frame_limit(1);
        assert_eq!(w.frame_limit(), 10);
        w.set_frame_limit(0);
        assert_eq!(w.frame_limit(), 0);
    }

    #[test]
    fn the_last_device_is_known_and_a_point_maps_back_to_its_ray() {
        let mut g = game();
        let mut after = |request: Value| {
            g.handle(&request);
            g.world.using_gamepad()
        };
        assert!(after(json!({"op":"input","held":["pad_south"]})));
        assert!(!after(json!({"op":"input","held":["w"]})));
        assert!(after(
            json!({"op":"input","held":[],"left_stick":[1.0, 0.0]})
        ));
        assert!(!after(
            json!({"op":"input","moved":[1.0, 0.0],"left_stick":[0.0, 0.0]})
        ));

        let mut g = game();
        g.handle(&json!({"op": "step", "n": 1}));
        (g.world.camera.eye, g.world.camera.target) = ([0.0, 5.0, 5.0], [0.0; 3]);
        g.world.camera.fov_degrees = 60.0;
        let at = g.world.screen_point([1.0, 0.0, -1.0]).unwrap();
        let (from, to) = g.world.camera_ray(at);
        let (from, to) = (glam::Vec3::from(from), glam::Vec3::from(to));
        let toward = (to - from).normalize();
        let point = glam::Vec3::new(1.0, 0.0, -1.0) - from;
        assert!(point.cross(toward).length() < 0.001);
        assert_eq!(g.world.screen_point([0.0, 5.0, 9.0]), None, "behind");
    }

    #[test]
    fn a_controller_has_buttons_sticks_and_a_shake_that_ends() {
        let mut g = crate::Game::empty();
        let request = serde_json::json!(
            {"op": "input", "held": ["pad_south"], "left_stick": [0.5, -1.0]});
        assert!(g.handle(&request)["error"].is_null());
        assert!(g.world.just_pressed("pad_south"));
        assert_eq!(g.world.left_stick(), [0.5, -1.0]);
        assert_eq!(g.world.right_stick(), [0.0, 0.0]);
        let bad = serde_json::json!({"op": "input", "right_stick": [2.0, 0.0]});
        assert!(g.handle(&bad)["error"].is_string());

        g.world.rumble(2.0, 0.05);
        let shake = |g: &mut crate::Game| {
            g.handle(&serde_json::json!({"op": "query"}))["window"]["rumble"].clone()
        };
        assert_eq!(shake(&mut g), 1.0);
        g.handle(&serde_json::json!({"op": "step", "n": 2}));
        assert_eq!(shake(&mut g), 1.0);
        g.handle(&serde_json::json!({"op": "step", "n": 1}));
        assert_eq!(shake(&mut g), 0.0);

        g.world.input.lose_focus();
        assert_eq!(g.world.left_stick(), [0.0, 0.0]);
        assert!(g.world.just_released("pad_south"));
    }

    #[test]
    fn f11_toggles_fullscreen_once_per_press() {
        let mut g = game();
        for (held, expected) in [("f11", true), ("f11", true), ("w", true), ("f11", false)] {
            g.handle(&json!({"op":"input","held":[held]}));
            let reply = g.handle(&json!({"op":"query"}));
            assert_eq!(reply["window"]["fullscreen"], expected);
        }
    }

    #[test]
    fn a_click_finds_the_object_that_describe_places_there() {
        let mut g = Game::new()
            .setup(crate::lit)
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .setup(|w| {
                for (name, x) in [("left", 3.0), ("right", -3.0)] {
                    let shape = Shape::Box([1.0; 3]);
                    w.spawn((
                        Name(name.into()),
                        Pos([x, 1.0, 2.0]),
                        shape,
                        Collider::from(shape),
                        Solid,
                    ));
                }
            })
            .tick(|w| {
                let (from, to) = w.camera_ray(w.cursor());
                if w.just_pressed("mouse1")
                    && let Some(hit) = w.ray(from, to, None)
                {
                    w.despawn(hit.id);
                }
            });
        // Colliders exist after the first step.
        g.handle(&step(1));
        let seen = g.handle(&json!({"op":"describe"}));
        let right = &seen["objects"][1];
        assert_eq!(right["name"], "right");
        let rect: [f32; 4] = serde_json::from_value(right["rect"].clone()).unwrap();
        let at = [
            (rect[0] + rect[2] / 2.0) / FRAME.0 as f32,
            (rect[1] + rect[3] / 2.0) / FRAME.1 as f32,
        ];
        let names = |g: &mut Game| {
            let reply = g.handle(&json!({"op":"query"}));
            let objects = reply["objects"].as_array().unwrap().clone();
            objects
                .into_iter()
                .map(|mut o| o["Name"].take())
                .collect::<Vec<_>>()
        };
        g.handle(&json!({"op":"input","held":["mouse1"],"cursor":[0.5,0.01]}));
        g.handle(&step(1));
        assert_eq!(names(&mut g), ["left", "right"]);
        g.handle(&json!({"op":"input","held":[]}));
        g.handle(&json!({"op":"input","held":["mouse1"],"cursor":at}));
        g.handle(&step(1));
        assert_eq!(names(&mut g), ["left"]);
    }

    #[test]
    fn bad_mouse_input_changes_nothing() {
        let mut g = game();
        for bad in [
            json!({"op":"input","held":["mouse1"],"moved":[1.0]}),
            json!({"op":"input","held":["mouse1"],"moved":[1e300, 0.0]}),
            json!({"op":"input","held":["mouse1"],"cursor":[1.5, 0.0]}),
            json!({"op":"input","held":["mouse1"],"wheel":"up"}),
        ] {
            assert!(g.handle(&bad)["error"].is_string(), "{bad}");
        }
        assert!(!g.world.pressed("mouse1"));
    }
}
