//! Playing with a window, a keyboard and a mouse, at the same fixed 60 Hz.

use crate::Game;
use crate::audio::Speakers;
use crate::input::Input;
use crate::render::Renderer;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

/// At most this many steps are caught up in one frame.
const MAX_CATCH_UP: u32 = 8;
const STEP: f64 = 1.0 / 60.0;
/// Touchpads scroll in pixels; about this many make a wheel notch.
const NOTCH: f64 = 40.0;

struct Screen {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    depth: wgpu::TextureView,
    captured: bool,
    fullscreen: bool,
}

impl Screen {
    fn new(events: &ActiveEventLoop, title: &str) -> Result<Self, String> {
        let window = events
            .create_window(Window::default_attributes().with_title(title))
            .map(Arc::new)
            .map_err(|e| format!("cannot open a window: {e}"))?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(window.clone()),
        ));
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| format!("cannot draw in the window: {e}"))?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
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
        let renderer =
            Renderer::new(&adapter, config.format).map_err(|e| format!("no GPU device: {e}"))?;
        surface.configure(&renderer.device, &config);
        let depth = renderer.depth(config.width, config.height);
        Ok(Self {
            window,
            surface,
            config,
            renderer,
            depth,
            captured: false,
            fullscreen: false,
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.renderer.device, &self.config);
        self.depth = self.renderer.depth(width, height);
    }

    /// Makes the window follow what the game and the player asked for.
    fn follow(&mut self, input: &Input) {
        if input.fullscreen != self.fullscreen {
            self.fullscreen = input.fullscreen;
            let mode = self.fullscreen.then_some(Fullscreen::Borderless(None));
            self.window.set_fullscreen(mode);
        }
        let captured = input.captured();
        if captured != self.captured {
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
                self.window.set_cursor_visible(!captured);
                self.captured = captured;
            }
        }
    }

    fn draw(&mut self, game: &Game) {
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            // Outdated or lost: configure again and draw on the next frame.
            _ => {
                self.surface.configure(&self.renderer.device, &self.config);
                return;
            }
        };
        let mut encoder = self
            .renderer
            .device
            .create_command_encoder(&Default::default());
        self.renderer.draw(
            &game.world,
            &frame.texture.create_view(&Default::default()),
            &self.depth,
            (self.config.width, self.config.height),
            &mut encoder,
        );
        self.renderer.queue.submit([encoder.finish()]);
        self.renderer.queue.present(frame);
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
        Key::Named(NamedKey::F11) => "f11".into(),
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
        _ => None,
    }
}

struct App {
    game: Game,
    screen: Option<Screen>,
    speakers: Speakers,
    last: Instant,
    owed: f64,
    error: Option<String>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        match Screen::new(events, "Cry Less Engine") {
            Ok(screen) => {
                self.game.world.input.frame = Some((screen.config.width, screen.config.height));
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
                input.frame = Some((screen.config.width, screen.config.height));
            }
            // Keys released while unfocused would otherwise stay held.
            WindowEvent::Focused(false) => input.lose_focus(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let Some(name) = key_name(&event.logical_key) else {
                    return;
                };
                match event.state {
                    ElementState::Released => input.release(&name),
                    // Already down when the window got focus.
                    ElementState::Pressed if is_synthetic => input.hold(name),
                    ElementState::Pressed if event.repeat => {}
                    // The first Esc frees a captured cursor, the next one leaves.
                    ElementState::Pressed if name == "escape" && !input.captured() => events.exit(),
                    ElementState::Pressed => input.press(name),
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
                let (width, height) = (screen.config.width, screen.config.height);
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
                self.owed += now.duration_since(self.last).as_secs_f64();
                self.owed = self.owed.min(f64::from(MAX_CATCH_UP) * STEP);
                self.last = now;
                while self.owed >= STEP {
                    self.game.step();
                    self.owed -= STEP;
                }
                self.speakers.follow(&self.game.world);
                screen.follow(&self.game.world.input);
                screen.draw(&self.game);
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

pub(crate) fn play(game: Game) -> Result<(), String> {
    let events = EventLoop::new().map_err(|e| format!("no window system: {e}"))?;
    let mut app = App {
        game,
        screen: None,
        speakers: Speakers::open(),
        last: Instant::now(),
        owed: 0.0,
        error: None,
    };
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}
