use crate::{render::Renderer, runtime::Runtime};
use serde_json::{Value, json};
use std::{ffi::OsString, sync::Arc};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

pub(crate) const WIDTH: u32 = 768;
pub(crate) const HEIGHT: u32 = 512;
pub(crate) type Result<T> = std::result::Result<T, Value>;

pub(crate) fn error(code: &str, cause: impl ToString, action: &str) -> Value {
    json!({"code":code,"cause":cause.to_string(),"action":action})
}

#[derive(Default)]
struct Options {
    stdin: bool,
    inspect: bool,
    frames: Option<u32>,
    capture: Option<String>,
    backend: Option<&'static str>,
}

fn parse(args: &[OsString]) -> Result<Options> {
    let invalid = || {
        error(
            "invalid_config",
            "Unknown, repeated or invalid scene option",
            "Run cryless scene [--stdin] [--inspect] [--frames 1..1000000] [--capture FILE.ppm] [--backend vulkan|dx12]",
        )
    };
    let mut options = Options::default();
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        match flag.to_str() {
            Some("--stdin") if !options.stdin => {
                options.stdin = true;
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
        && (options.frames.is_some() || options.capture.is_some() || options.backend.is_some())
    {
        return Err(invalid());
    }
    if options.capture.is_some() {
        options.frames.get_or_insert(3);
    }
    Ok(options)
}

struct Scene {
    runtime: Runtime,
    options: Options,
    renderer: Option<Renderer>,
    frame: u32,
    result: Option<Result<Value>>,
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
            .with_title("Cry Less Engine • Orbit")
            .with_inner_size(PhysicalSize::new(WIDTH, HEIGHT))
            .with_resizable(false);
        let renderer = events
            .create_window(attrs)
            .map_err(|e| error("window", e, "Check window system"))
            .and_then(|win| Renderer::new(Arc::new(win), self.options.backend));
        match renderer {
            Ok(r) => {
                r.window.request_redraw();
                self.renderer = Some(r);
            }
            Err(e) => self.finish(events, Err(e)),
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.result.is_some() {
            return;
        }
        let Some(r) = &self.renderer else { return };
        match event {
            WindowEvent::CloseRequested => {
                let result = if self.options.frames.is_some() {
                    Err(error(
                        "interrupted",
                        "Window closed before requested frame",
                        "Run the scene again",
                    ))
                } else {
                    Ok(r.report(&self.runtime.state, self.frame, None))
                };
                self.finish(events, result);
            }
            WindowEvent::RedrawRequested => {
                let last = self.options.frames == Some(self.frame + 1);
                let capture = if last {
                    self.options.capture.as_deref()
                } else {
                    None
                };
                self.runtime.prepare(self.frame);
                if let Err(mut e) = r.draw(&self.runtime.state, &mut self.frame, capture) {
                    e["state"] = r.report(&self.runtime.state, self.frame, None);
                    self.finish(events, Err(e));
                    return;
                }
                if last {
                    let data = r.report(&self.runtime.state, self.frame, capture);
                    self.finish(events, Ok(data));
                } else {
                    r.window.request_redraw();
                }
            }
            _ => {}
        }
    }
}

pub fn run(args: &[OsString]) -> Result<Value> {
    let options = parse(args)?;
    let runtime = if options.stdin {
        Runtime::read(std::io::stdin().lock()).map_err(|mut e| {
            e["stage"] = json!("input");
            e
        })?
    } else {
        Runtime::orbit()
    };
    if options.inspect {
        return Ok(json!({"state":runtime.state,"frame":0}));
    }
    let mut scene = Scene {
        runtime,
        options,
        renderer: None,
        frame: 0,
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
    scene.result.unwrap_or_else(|| {
        Err(error(
            "interrupted",
            "Event loop ended",
            "Restart the scene",
        ))
    })
}
