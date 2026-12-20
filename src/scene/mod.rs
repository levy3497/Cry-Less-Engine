use crate::game::{self, Game, Keyboard};
use crate::{
    render::{Renderer, Resolution},
    runtime::{Camera, Runtime, State},
};
use serde_json::{Value, json};
use std::{
    ffi::OsString,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::keyboard::{Key, NamedKey, PhysicalKey};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Fullscreen, Window, WindowId},
};

pub(crate) type Result<T> = std::result::Result<T, Value>;

pub(crate) fn error(code: &str, cause: impl ToString, action: &str) -> Value {
    json!({"code":code,"cause":cause.to_string(),"action":action})
}

// Keep f32 fields typed through the final JSON writer. json!(state) would
// first widen every coordinate to f64 and expand its decimal representation.
#[derive(serde::Serialize)]
struct Projection<'a> {
    projection: &'static str,
    #[serde(flatten)]
    camera: &'a Camera,
}

#[derive(serde::Serialize)]
struct Data<'a> {
    #[serde(flatten)]
    fields: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<&'a State>,
    #[serde(skip_serializing_if = "Option::is_none")]
    camera: Option<Projection<'a>>,
}

pub(crate) enum Snapshot {
    Omit,
    Scene,
    Rendered,
}

impl<'a> Data<'a> {
    fn new(fields: Value, state: Option<&'a State>, snapshot: Snapshot) -> Self {
        let state = state.filter(|_| !matches!(snapshot, Snapshot::Omit));
        let camera = state
            .filter(|_| matches!(snapshot, Snapshot::Rendered))
            .map(|s| Projection {
                projection: "perspective",
                camera: &s.camera,
            });
        Self {
            fields,
            state,
            camera,
        }
    }
}

pub(crate) fn success(
    envelope: Value,
    fields: Value,
    state: Option<&State>,
    snapshot: Snapshot,
) -> String {
    #[derive(serde::Serialize)]
    struct Reply<'a> {
        #[serde(flatten)]
        envelope: Value,
        data: Data<'a>,
    }
    serde_json::to_string(&Reply {
        envelope,
        data: Data::new(fields, state, snapshot),
    })
    .expect("validated scene response")
}

#[derive(Default)]
struct Options {
    stdin: bool,
    resolution: Resolution,
    inspect: bool,
    fullscreen: bool,
    frames: Option<u32>,
    capture: Option<String>,
    backend: Option<&'static str>,
}

fn parse(args: &[OsString]) -> Result<Options> {
    let invalid = || {
        error(
            "invalid_config",
            "Unknown, repeated or invalid scene option",
            "Run cryless scene [--stdin] [--inspect] [--frames 1..1000000] [--capture FILE.ppm] [--width N --height N] [--fullscreen] [--backend vulkan|dx12]",
        )
    };
    let mut options = Options::default();
    let (mut width, mut height) = (None, None);
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--stdin") if !options.stdin => {
                options.stdin = true;
                continue;
            }
            Some("--fullscreen") if !options.fullscreen => {
                options.fullscreen = true;
                continue;
            }
            Some("--inspect") if !options.inspect => {
                options.inspect = true;
                continue;
            }
            _ => {}
        }
        let value = args.next().and_then(|s| s.to_str()).ok_or_else(invalid)?;
        match flag.to_str() {
            Some("--width") if width.is_none() => {
                width = Some(parse_dimension(value).ok_or_else(invalid)?);
            }
            Some("--height") if height.is_none() => {
                height = Some(parse_dimension(value).ok_or_else(invalid)?);
            }
            Some("--frames") if options.frames.is_none() => {
                let n = value.parse().map_err(|_| invalid())?;
                if !(1..=1_000_000).contains(&n) {
                    return Err(invalid());
                }
                options.frames = Some(n);
            }
            Some("--capture") if options.capture.is_none() && value.ends_with(".ppm") => {
                options.capture = Some(value.into());
            }
            Some("--backend") if options.backend.is_none() => {
                options.backend = Some(match value {
                    "vulkan" => "vulkan",
                    "dx12" if cfg!(windows) => "dx12",
                    _ => return Err(invalid()),
                });
            }
            _ => return Err(invalid()),
        }
    }
    if options.inspect
        && (options.fullscreen
            || options.frames.is_some()
            || options.capture.is_some()
            || options.backend.is_some()
            || width.is_some()
            || height.is_some())
    {
        return Err(invalid());
    }
    options.resolution = Resolution::request(width, height)?;
    if options.capture.is_some() {
        options.frames.get_or_insert(3);
    }
    Ok(options)
}

fn parse_dimension(value: &str) -> Option<u32> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

struct Scene {
    victory_audio: crate::audio::VictoryAudio,
    runtime: Runtime,
    game: Option<(Game, Keyboard)>,
    tick: Instant,
    focused: bool,
    options: Options,
    renderer: Option<Renderer>,
    frame: u32,
    retry_at: Option<Instant>,
    last_progress: Instant,
    result: Option<Result<Value>>,
}

fn reset_keyboard(game: &mut Option<(Game, Keyboard)>, tick: &mut Instant, focused: bool) {
    if let Some((_, keyboard)) = game {
        keyboard.focus(focused);
        *tick = Instant::now();
    }
}

impl Scene {
    fn finish(&mut self, events: &ActiveEventLoop, result: Result<Value>) {
        self.result = Some(result);
        events.exit();
    }
}

impl ApplicationHandler for Scene {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.renderer.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(if let Some((g, _)) = &self.game {
                g.rules.view.titles[0].as_str()
            } else {
                "Cry Less Engine • Orbit"
            })
            .with_inner_size(self.options.resolution.physical())
            .with_fullscreen(
                self.options
                    .fullscreen
                    .then_some(Fullscreen::Borderless(None)),
            )
            .with_resizable(true);
        let renderer = events
            .create_window(attrs)
            .map_err(|e| error("window", e, "Check window system"))
            .and_then(|win| {
                Renderer::new(
                    Arc::new(win),
                    self.options.backend,
                    &self.runtime.state,
                    self.game.as_ref().map(|(g, _)| g.rules.view.clone()),
                    self.options.resolution,
                    self.options.fullscreen,
                )
            });
        match renderer {
            Ok(r) => {
                r.window.request_redraw();
                self.last_progress = Instant::now();
                self.renderer = Some(r);
            }
            Err(e) => self.finish(events, Err(e)),
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.result.is_some() || self.renderer.is_none() {
            return;
        }
        if let Some(renderer) = &mut self.renderer {
            let was_suspended = renderer.suspended();
            renderer.poll_minimized();
            if renderer.suspended() {
                self.victory_audio.pause();
            }
            if was_suspended != renderer.suspended() {
                reset_keyboard(
                    &mut self.game,
                    &mut self.tick,
                    self.focused && !renderer.suspended(),
                );
                if !renderer.suspended() {
                    renderer.window.request_redraw();
                }
            }
        }
        if self.renderer.is_some()
            && self.options.frames.is_some()
            && self.last_progress.elapsed() >= Duration::from_secs(10)
        {
            self.finish(
                events,
                Err(error(
                    "unavailable",
                    "No frame presented before deadline",
                    "Uncover the window and retry",
                )),
            );
            return;
        }
        if self.retry_at.is_some_and(|due| Instant::now() >= due) {
            self.retry_at = None;
            if let Some(renderer) = &self.renderer {
                renderer.window.request_redraw();
            }
        }
        let progress_deadline = self
            .options
            .frames
            .map(|_| self.last_progress + Duration::from_secs(10));
        let next = match (self.retry_at, progress_deadline) {
            (Some(retry), Some(progress)) => Some(retry.min(progress)),
            (one, two) => one.or(two),
        };
        let poll = Instant::now() + Duration::from_millis(100);
        events.set_control_flow(ControlFlow::WaitUntil(
            next.map_or(poll, |due| due.min(poll)),
        ));
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.result.is_some() {
            return;
        }
        let Some(r) = &mut self.renderer else { return };
        match event {
            WindowEvent::CloseRequested => {
                let result = if self.options.frames.is_some() {
                    Err(error(
                        "interrupted",
                        "Window closed before requested frame",
                        "Run the scene again",
                    ))
                } else {
                    let mut report = r.report(&self.runtime.state, self.frame, None);
                    if let Some((game, _)) = &self.game {
                        game.present(&mut self.runtime.state);
                        report["game"] = game.report("keyboard");
                    }
                    Ok(report)
                };
                self.finish(events, result);
            }
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.victory_audio.pause();
                }
                reset_keyboard(&mut self.game, &mut self.tick, focused && !r.suspended());
            }
            WindowEvent::Resized(size) => {
                let was_suspended = r.suspended();
                r.resize(size);
                if was_suspended != r.suspended() {
                    reset_keyboard(
                        &mut self.game,
                        &mut self.tick,
                        self.focused && !r.suspended(),
                    );
                }
                if !r.suspended() {
                    r.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let was_suspended = r.suspended();
                r.resize(r.window.inner_size());
                if was_suspended != r.suspended() {
                    reset_keyboard(
                        &mut self.game,
                        &mut self.tick,
                        self.focused && !r.suspended(),
                    );
                }
                if !r.suspended() {
                    r.window.request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                let was_suspended = r.suspended();
                r.occlude(occluded);
                if was_suspended != r.suspended() {
                    reset_keyboard(
                        &mut self.game,
                        &mut self.tick,
                        self.focused && !r.suspended(),
                    );
                }
                if !r.suspended() {
                    r.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let was_suspended = r.suspended();
                r.poll_minimized();
                if was_suspended != r.suspended() {
                    reset_keyboard(
                        &mut self.game,
                        &mut self.tick,
                        self.focused && !r.suspended(),
                    );
                }
                if event.logical_key == Key::Named(NamedKey::F11) {
                    if event.state.is_pressed() && !event.repeat {
                        reset_keyboard(
                            &mut self.game,
                            &mut self.tick,
                            self.focused && !r.suspended(),
                        );
                        r.toggle_fullscreen();
                    }
                    return;
                }
                if r.suspended() {
                    return;
                }
                if let Some((game, keyboard)) = &mut self.game
                    && let PhysicalKey::Code(key) = event.physical_key
                {
                    let now = Instant::now();
                    keyboard.update(game, now - self.tick);
                    self.tick = now;
                    keyboard.key(game, key, event.state.is_pressed(), event.repeat);
                    self.victory_audio.observe(
                        game.won() && game.rules.view.completion_audio,
                        !self.focused,
                    );
                    r.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let was_suspended = r.suspended();
                r.poll_minimized();
                if was_suspended != r.suspended() {
                    reset_keyboard(
                        &mut self.game,
                        &mut self.tick,
                        self.focused && !r.suspended(),
                    );
                }
                if r.suspended() {
                    return;
                }
                let last = self.options.frames == Some(self.frame + 1);
                let capture = if last {
                    self.options.capture.as_deref()
                } else {
                    None
                };
                self.runtime.prepare(self.frame);
                let won = if let Some((game, keyboard)) = &mut self.game {
                    let now = Instant::now();
                    keyboard.update(game, now - self.tick);
                    self.tick = now;
                    game.present(&mut self.runtime.state);
                    game.won()
                } else {
                    false
                };
                self.victory_audio.observe(
                    won && self
                        .game
                        .as_ref()
                        .is_some_and(|(g, _)| g.rules.view.completion_audio),
                    !self.focused,
                );
                let outcome = r.draw(
                    &self.runtime.state,
                    &mut self.frame,
                    won,
                    capture.map(|path| (path, Instant::now() + Duration::from_secs(10))),
                );
                let failed = match outcome {
                    Ok(true) => {
                        self.last_progress = Instant::now();
                        None
                    }
                    Ok(false)
                        if self.options.frames.is_none()
                            || self.last_progress.elapsed() < Duration::from_secs(10) =>
                    {
                        let retry = Instant::now() + Duration::from_millis(32);
                        self.retry_at = Some(retry);
                        events.set_control_flow(ControlFlow::WaitUntil(retry));
                        return;
                    }
                    Ok(false) => Some(error(
                        "unavailable",
                        "Surface did not present a frame",
                        "Uncover the window and retry",
                    )),
                    Err(e) => Some(e),
                };
                if let Some(mut e) = failed {
                    let state = &self.runtime.state;
                    let report = Data::new(
                        r.report(state, self.frame, None),
                        Some(state),
                        Snapshot::Rendered,
                    );
                    let bytes = serde_json::to_vec(&report).expect("validated scene report");
                    e["state"] = serde_json::from_slice(&bytes).expect("serialized report");
                    self.finish(events, Err(e));
                    return;
                }
                if last {
                    r.finish_gpu_profile();
                    let mut data = r.report(&self.runtime.state, self.frame, capture);
                    if let Some((game, _)) = &self.game {
                        data["game"] = game.report("keyboard");
                    }
                    self.finish(events, Ok(data));
                } else {
                    r.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

pub fn run(args: &[OsString]) -> Result<String> {
    let options = parse(args)?;
    let runtime = if options.stdin {
        Runtime::read(std::io::stdin().lock()).map_err(|mut e| {
            e["stage"] = json!("input");
            e
        })?
    } else {
        Runtime::orbit()
    };
    let envelope = json!({"schema":1,"ok":true});
    if options.inspect {
        let data = json!({"frame":0,"assets":runtime.state.assets(false)});
        return Ok(success(
            envelope,
            data,
            Some(&runtime.state),
            Snapshot::Scene,
        ));
    }
    run_window(runtime, options, None)
}

pub fn play(args: &[OsString]) -> Result<String> {
    let options = parse(args)?;
    if options.inspect || options.stdin {
        return Err(error(
            "invalid_config",
            "Game play uses the bundled scene",
            "Run cryless game play [--backend vulkan|dx12]",
        ));
    }
    let runtime = game::external_scene()?;
    let game = Game::from_state(&runtime.state)?;
    run_window(runtime, options, Some((game, Keyboard::default())))
}

fn run_window(
    runtime: Runtime,
    options: Options,
    game: Option<(Game, Keyboard)>,
) -> Result<String> {
    let envelope = json!({"schema":1,"ok":true});
    let mut scene = Scene {
        victory_audio: Default::default(),
        runtime,
        game,
        tick: Instant::now(),
        focused: false,
        options,
        renderer: None,
        frame: 0,
        retry_at: None,
        last_progress: Instant::now(),
        result: None,
    };
    let events = EventLoop::new().map_err(|_| {
        error(
            "display",
            "Could not open display",
            "Check the desktop session, WAYLAND_DISPLAY, XDG_RUNTIME_DIR and DISPLAY",
        )
    })?;
    events
        .run_app(&mut scene)
        .map_err(|e| error("events", e, "Check desktop session"))?;
    let data = scene.result.unwrap_or_else(|| {
        Err(error(
            "interrupted",
            "Event loop ended",
            "Restart the scene",
        ))
    })?;
    Ok(success(
        envelope,
        data,
        Some(&scene.runtime.state),
        Snapshot::Rendered,
    ))
}
