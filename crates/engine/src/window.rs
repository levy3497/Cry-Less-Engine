//! Playing with a window, a keyboard and a mouse, at the same fixed 60 Hz.

use crate::Game;
#[cfg(feature = "sound")]
use crate::audio::Speakers;
use crate::between::Between;
use crate::input::{Cursor, CursorImage, Input};
use crate::render::{Gathered, Renderer};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{CursorGrabMode, CustomCursor, Fullscreen, Window, WindowId};

/// At most this many steps are caught up in one frame.
const MAX_CATCH_UP: u32 = 8;
const STEP: f64 = 1.0 / 60.0;
/// Touchpads scroll in pixels; about this many make a wheel notch.
const NOTCH: f64 = 40.0;

/// What draws in the window. It goes to the thread that draws, and back.
struct Canvas {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    depth: wgpu::TextureView,
    /// The next image of the window, when it was asked for ahead.
    next: Option<wgpu::CurrentSurfaceTexture>,
}

/// A frame that needs nothing more from the game.
struct Job {
    canvas: Canvas,
    gathered: Gathered,
    encoder: wgpu::CommandEncoder,
    frame: wgpu::SurfaceTexture,
}

impl Job {
    fn run(self) -> Canvas {
        let Self {
            mut canvas,
            gathered,
            mut encoder,
            frame,
        } = self;
        let view = frame.texture.create_view(&Default::default());
        let Canvas {
            renderer, depth, ..
        } = &mut canvas;
        renderer.paint(gathered, &view, depth, &mut encoder);
        renderer.queue.submit([encoder.finish()]);
        renderer.queue.present(frame);
        canvas
    }
}

/// The thread that draws one frame while the game takes its next step, with
/// `World::multithread`. It sees only the job, so the game plays the same.
struct Painter {
    jobs: Sender<Job>,
    done: Receiver<Canvas>,
}

impl Painter {
    fn new() -> Self {
        let (jobs, asked) = channel::<Job>();
        let (give, done) = channel();
        std::thread::spawn(move || {
            for job in asked {
                let mut canvas = job.run();
                // Here, so that the wait for the display does not hold the game.
                canvas.next = Some(canvas.surface.get_current_texture());
                if give.send(canvas).is_err() {
                    return;
                }
            }
        });
        Self { jobs, done }
    }
}

struct Screen {
    instance: wgpu::Instance,
    window: Arc<Window>,
    /// None while the painter has it.
    canvas: Option<Canvas>,
    painter: Option<Painter>,
    /// Of the canvas, in pixels.
    size: (u32, u32),
    /// What the renderer had drawn when the last frame began.
    draws: usize,
    captured: bool,
    shape: Cursor,
    image: Option<Arc<CursorImage>>,
    fullscreen: bool,
    /// Why the GPU is gone, once it is.
    lost: Arc<OnceLock<String>>,
}

impl Screen {
    fn new(
        events: &ActiveEventLoop,
        title: &str,
        size: Option<(u32, u32)>,
    ) -> Result<Self, String> {
        let mut attributes = Window::default_attributes().with_title(title);
        if let Some((width, height)) = size {
            attributes = attributes.with_inner_size(LogicalSize::new(width, height));
        }
        let window = events
            .create_window(attributes)
            .map(Arc::new)
            .map_err(|e| format!("cannot open a window: {e}"))?;
        let mut descriptor =
            wgpu::InstanceDescriptor::new_with_display_handle(Box::new(window.clone()));
        // Checking every GPU call costs frame time: only when WGPU_VALIDATION=1 asks.
        descriptor
            .flags
            .remove(wgpu::InstanceFlags::VALIDATION | wgpu::InstanceFlags::DEBUG);
        descriptor.flags = descriptor.flags.with_env();
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("cannot draw in the window: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            // A laptop with two GPUs otherwise may draw on the weak one.
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| format!("no GPU adapter: {e}"))?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the GPU cannot draw in this window")?;
        // Colors are written as authored, without sRGB conversion.
        config.format = config.format.remove_srgb_suffix();
        config.present_mode = wgpu::PresentMode::AutoVsync;
        let mut renderer =
            Renderer::new(&adapter, config.format).map_err(|e| format!("no GPU device: {e}"))?;
        renderer.live = true;
        let lost = Arc::new(OnceLock::new());
        let report = lost.clone();
        renderer
            .device
            .set_device_lost_callback(move |reason, message| {
                let _ = report.set(format!("the GPU was lost ({reason:?}): {message}"));
            });
        surface.configure(&renderer.device, &config);
        let depth = renderer.depth(config.width, config.height);
        let size = (config.width, config.height);
        Ok(Self {
            instance,
            window,
            canvas: Some(Canvas {
                surface,
                config,
                renderer,
                depth,
                next: None,
            }),
            painter: None,
            size,
            draws: 0,
            captured: false,
            shape: Cursor::default(),
            image: None,
            fullscreen: false,
            lost,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        // Without it the next `draw` tells why.
        let Ok(mut canvas) = self.back() else { return };
        // An image of the old size may not be held.
        canvas.next = None;
        canvas.config.width = width;
        canvas.config.height = height;
        canvas
            .surface
            .configure(&canvas.renderer.device, &canvas.config);
        canvas.depth = canvas.renderer.depth(width, height);
        self.canvas = Some(canvas);
        self.size = (width, height);
    }

    /// Takes the canvas, once the painter is done with the last frame.
    fn back(&mut self) -> Result<Canvas, String> {
        if let Some(canvas) = self.canvas.take() {
            return Ok(canvas);
        }
        let canvas = self.painter.as_ref().and_then(|p| p.done.recv().ok());
        canvas.ok_or_else(|| "the thread that draws stopped".into())
    }

    /// Makes the window follow what the game and the player asked for.
    fn follow(&mut self, events: &ActiveEventLoop, input: &Input) {
        if input.fullscreen != self.fullscreen {
            self.fullscreen = input.fullscreen;
            let mode = self.fullscreen.then_some(Fullscreen::Borderless(None));
            self.window.set_fullscreen(mode);
        }
        let captured = input.captured();
        let image = input.image.as_ref().map(Arc::as_ptr);
        let changed = input.shape != self.shape || image != self.image.as_ref().map(Arc::as_ptr);
        if captured != self.captured || changed {
            self.shape = input.shape;
            self.image.clone_from(&input.image);
            self.set_cursor(events);
            let grabbed = if captured {
                // X11 cannot lock, only confine.
                self.window
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
            } else {
                self.window.set_cursor_grab(CursorGrabMode::None)
            };
            // Refused while the window is not ready yet: try again next frame.
            if grabbed.is_ok() {
                let hidden = captured || self.shape == Cursor::Hidden;
                self.window.set_cursor_visible(!hidden);
                self.captured = captured;
            }
        }
    }

    fn set_cursor(&self, events: &ActiveEventLoop) {
        let own = self.image.as_ref().filter(|_| self.shape == Cursor::Image);
        let Some(image) = own else {
            return self.window.set_cursor(self.shape.icon());
        };
        let ([width, height], [x, y]) = (image.size, image.hot);
        match CustomCursor::from_rgba(image.rgba.clone(), width, height, x, y) {
            Ok(source) => self.window.set_cursor(events.create_custom_cursor(source)),
            Err(error) => eprintln!("cannot use the cursor image: {error}"),
        }
    }

    /// False when there was nothing to draw on, such as a minimized window.
    fn draw(&mut self, game: &mut Game) -> Result<bool, String> {
        if let Some(why) = self.lost.get() {
            return Err(why.clone());
        }
        let size = self.window.inner_size();
        if self.window.is_minimized() == Some(true) || size.width == 0 || size.height == 0 {
            return Ok(false);
        }
        let mut canvas = self.back()?;
        let Some(frame) = self.image(&mut canvas)? else {
            self.canvas = Some(canvas);
            return Ok(false);
        };
        let renderer = &mut canvas.renderer;
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        let gathered = renderer.gather(&game.world, self.size, &mut encoder);
        // The draws are of the frame before, the only one already painted.
        let stats = &mut game.world.stats;
        let draws = renderer.drawn();
        stats.draws = draws - std::mem::replace(&mut self.draws, draws);
        (stats.objects, stats.culled) = gathered.counts();
        let job = Job {
            canvas,
            gathered,
            encoder,
            frame,
        };
        if game.world.multithread {
            let painter = self.painter.get_or_insert_with(Painter::new);
            let sent = painter.jobs.send(job);
            sent.map_err(|_| "the thread that draws stopped")?;
        } else {
            self.canvas = Some(job.run());
        }
        Ok(true)
    }

    /// The image of the window to draw on, if it has one now.
    fn image(&self, canvas: &mut Canvas) -> Result<Option<wgpu::SurfaceTexture>, String> {
        let next = canvas.next.take();
        match next.unwrap_or_else(|| canvas.surface.get_current_texture()) {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => return Ok(Some(f)),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(None);
            }
            // Configure again and draw on the next frame.
            wgpu::CurrentSurfaceTexture::Outdated => {}
            // The window lost its surface but not the GPU: make another one.
            wgpu::CurrentSurfaceTexture::Lost => {
                canvas.surface = self
                    .instance
                    .create_surface(self.window.clone())
                    .map_err(|e| format!("cannot draw in the window: {e}"))?;
            }
            status => return Err(format!("the window cannot be drawn anymore: {status:?}")),
        }
        canvas
            .surface
            .configure(&canvas.renderer.device, &canvas.config);
        Ok(None)
    }
}

/// The painter holds a part of the window: it gives it back before the window closes.
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.back();
    }
}

/// The name games ask `pressed` for: "w", "space", "up".
fn key_name(key: &Key) -> Option<String> {
    Some(match key {
        Key::Character(c) => c.to_lowercase(),
        Key::Named(NamedKey::Space) => "space".into(),
        Key::Named(NamedKey::Enter) => "enter".into(),
        Key::Named(NamedKey::Shift) => "shift".into(),
        Key::Named(NamedKey::Control) => "control".into(),
        Key::Named(NamedKey::Escape) => "escape".into(),
        Key::Named(NamedKey::Alt) => "alt".into(),
        Key::Named(NamedKey::Insert) => "insert".into(),
        Key::Named(NamedKey::PageUp) => "pageup".into(),
        Key::Named(NamedKey::PageDown) => "pagedown".into(),
        Key::Named(NamedKey::F1) => "f1".into(),
        Key::Named(NamedKey::F2) => "f2".into(),
        Key::Named(NamedKey::F3) => "f3".into(),
        Key::Named(NamedKey::F4) => "f4".into(),
        Key::Named(NamedKey::F5) => "f5".into(),
        Key::Named(NamedKey::F6) => "f6".into(),
        Key::Named(NamedKey::F7) => "f7".into(),
        Key::Named(NamedKey::F8) => "f8".into(),
        Key::Named(NamedKey::F9) => "f9".into(),
        Key::Named(NamedKey::F10) => "f10".into(),
        Key::Named(NamedKey::F11) => "f11".into(),
        Key::Named(NamedKey::F12) => "f12".into(),
        Key::Named(NamedKey::Tab) => "tab".into(),
        Key::Named(NamedKey::Backspace) => "backspace".into(),
        Key::Named(NamedKey::Delete) => "delete".into(),
        Key::Named(NamedKey::Home) => "home".into(),
        Key::Named(NamedKey::End) => "end".into(),
        Key::Named(NamedKey::ArrowUp) => "up".into(),
        Key::Named(NamedKey::ArrowDown) => "down".into(),
        Key::Named(NamedKey::ArrowLeft) => "left".into(),
        Key::Named(NamedKey::ArrowRight) => "right".into(),
        _ => return None,
    })
}

fn button_name(button: MouseButton) -> Option<&'static str> {
    match button {
        MouseButton::Left => Some("mouse1"),
        MouseButton::Right => Some("mouse2"),
        MouseButton::Middle => Some("mouse3"),
        MouseButton::Back => Some("mouse4"),
        MouseButton::Forward => Some("mouse5"),
        _ => None,
    }
}

/// The name of a letter or digit by where it is on the keyboard, the same in
/// every layout: "at:w" is left of "at:e" on a French keyboard too.
fn place_name(key: PhysicalKey) -> Option<String> {
    let PhysicalKey::Code(code) = key else {
        return None;
    };
    let code = format!("{code:?}");
    let short = code.strip_prefix("Key").or(code.strip_prefix("Digit"))?;
    (short.len() == 1).then(|| format!("at:{}", short.to_ascii_lowercase()))
}

/// The keys that are down, by where they are on the keyboard: with Shift, say,
/// the release of "1" arrives as "!".
#[derive(Default)]
struct Keys(HashMap<PhysicalKey, String>);

impl Keys {
    fn down(&mut self, key: PhysicalKey, name: &str) {
        self.0.insert(key, name.to_owned());
    }

    /// The name to release, unless another key still holds it.
    fn up(&mut self, key: PhysicalKey) -> Option<String> {
        let name = self.0.remove(&key)?;
        (!self.0.values().any(|held| *held == name)).then_some(name)
    }
}

struct App {
    game: Game,
    keys: Keys,
    screen: Option<Screen>,
    #[cfg(feature = "sound")]
    speakers: Speakers,
    last: Instant,
    owed: f64,
    /// Whether a frame was asked for already.
    opened: bool,
    between: Between,
    /// Presented so far.
    frames: u64,
    #[cfg(feature = "gamepad")]
    pads: crate::gamepad::Pads,
    error: Option<String>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let title = self.game.title.as_deref().unwrap_or("Cry Less Engine");
        match Screen::new(events, title, self.game.size) {
            Ok(screen) => {
                self.game.world.input.frame = Some(screen.size);
                screen.window.request_redraw();
                self.screen = Some(screen);
                self.last = Instant::now();
            }
            Err(error) => {
                self.error = Some(error);
                events.exit();
            }
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(screen) = &mut self.screen else {
            return;
        };
        let input = &mut self.game.world.input;
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(size) => {
                screen.resize(size.width, size.height);
                input.frame = Some(screen.size);
            }
            // Keys released while unfocused would otherwise stay held.
            WindowEvent::Focused(false) => {
                self.keys.0.clear();
                input.lose_focus();
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                if event.state == ElementState::Released {
                    if let Some(name) = self.keys.up(event.physical_key) {
                        input.release(&name);
                    }
                    if let Some(name) = place_name(event.physical_key) {
                        input.release(&name);
                    }
                    return;
                }
                if let Some(text) = event.text.as_ref().filter(|_| !is_synthetic) {
                    input.type_text(text);
                }
                // Without Shift and the like, so that Shift and "1" is still "1".
                if let Some(name) = key_name(&event.key_without_modifiers()) {
                    if !event.repeat {
                        self.keys.down(event.physical_key, &name);
                    }
                    // Synthetic: already down when the window got focus.
                    if is_synthetic {
                        input.hold(name);
                    } else if event.repeat {
                        input.tell_ui(&name, true);
                    } else {
                        input.press(name);
                    }
                }
                if let Some(name) = place_name(event.physical_key).filter(|_| !event.repeat) {
                    if is_synthetic {
                        input.hold(name);
                    } else {
                        input.press(name);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(name) = button_name(button) {
                    match state {
                        ElementState::Pressed => input.press(name.into()),
                        ElementState::Released => input.release(name),
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (width, height) = screen.size;
                input.move_to([
                    position.x as f32 / width as f32,
                    position.y as f32 / height as f32,
                ]);
            }
            WindowEvent::MouseWheel { delta, .. } => input.scroll(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => (p.y / NOTCH) as f32,
            }),
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                self.game.world.stats.seconds = now.duration_since(self.last).as_secs_f32();
                self.owed += now.duration_since(self.last).as_secs_f64();
                self.owed = self.owed.min(f64::from(MAX_CATCH_UP) * STEP);
                self.last = now;
                #[cfg(feature = "gamepad")]
                self.pads
                    .read(&mut self.game.world.input, screen.window.has_focus());
                // One empty frame first, so that the player sees the game opened.
                if !std::mem::replace(&mut self.opened, true) && !self.game.late.is_empty() {
                    self.owed = 0.0;
                }
                while self.owed >= STEP && !self.game.world.quit {
                    // Only the last step of the frame is drawn between.
                    if self.owed < 2.0 * STEP {
                        self.between.remember(&mut self.game.world);
                    }
                    self.game.step();
                    self.owed -= STEP;
                }
                if self.game.world.quit {
                    return events.exit();
                }
                // While making the game, a file saved on disk shows at once.
                if cfg!(debug_assertions) && self.frames.is_multiple_of(60) {
                    for error in self.game.world.reload_files().1 {
                        eprintln!("cannot reload {error}");
                    }
                }
                #[cfg(feature = "gamepad")]
                self.pads.shake(match self.game.world.paused() {
                    true => 0.0,
                    false => self.game.world.input.rumble(),
                });
                #[cfg(feature = "sound")]
                self.speakers.follow(&self.game.world);
                screen.follow(events, &self.game.world.input);
                let far = (self.owed / STEP).clamp(0.0, 1.0) as f32;
                self.between.apply(&mut self.game.world, far);
                let drawn = screen.draw(&mut self.game);
                self.between.undo(&mut self.game.world);
                match drawn {
                    Ok(true) => self.frames += 1,
                    // No display to pace the loop: wait, instead of spinning.
                    Ok(false) => std::thread::sleep(Duration::from_secs_f64(STEP)),
                    Err(error) => {
                        self.error = Some(error);
                        events.exit();
                    }
                }
                let limit = self.game.world.frame_limit();
                if limit > 0 {
                    let frame = Duration::from_secs_f64(1.0 / f64::from(limit));
                    std::thread::sleep(frame.saturating_sub(now.elapsed()));
                }
                screen.window.request_redraw();
            }
            _ => {}
        }
    }

    /// Raw motion: goes on when the cursor is held or at the edge of the screen.
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event {
            self.game.world.input.move_by([x as f32, y as f32]);
        }
    }
}

/// How many frames were shown, once the window closes.
pub(crate) fn play(game: Game) -> Result<u64, String> {
    let events = EventLoop::new().map_err(|e| format!("no window system: {e}"))?;
    let mut app = App {
        game,
        screen: None,
        keys: Keys::default(),
        #[cfg(feature = "sound")]
        speakers: Speakers::open(),
        last: Instant::now(),
        owed: 0.0,
        opened: false,
        between: Between::default(),
        frames: 0,
        #[cfg(feature = "gamepad")]
        pads: crate::gamepad::Pads::open(),
        error: None,
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    crate::save::keep_options(&mut app.game, true);
    app.error.map_or(Ok(app.frames), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::keyboard::KeyCode;

    #[test]
    fn keys_that_edit_text_have_names() {
        use NamedKey::*;
        let names = [Tab, Backspace, Delete, Home, End].map(|k| key_name(&Key::Named(k)));
        let expected = ["tab", "backspace", "delete", "home", "end"];
        assert_eq!(names, expected.map(|n| Some(n.to_owned())));
    }

    #[test]
    fn a_key_released_under_another_name_does_not_stay_down() {
        let mut keys = Keys::default();
        let [one, left, right] =
            [KeyCode::Digit1, KeyCode::ShiftLeft, KeyCode::ShiftRight].map(PhysicalKey::Code);
        keys.down(one, "1");
        keys.down(left, "shift");
        keys.down(right, "shift");
        assert_eq!(keys.up(one).as_deref(), Some("1"));
        assert_eq!(keys.up(left), None, "the other Shift is still down");
        assert_eq!(keys.up(right).as_deref(), Some("shift"));
        assert_eq!(keys.up(right), None);
    }
}
