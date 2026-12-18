use crate::{
    render::Renderer,
    runtime::State,
    scene::{HEIGHT, Result, WIDTH, error},
};
use serde_json::Value;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    platform::pump_events::EventLoopExtPumpEvents,
    window::{Window, WindowId},
};

#[derive(Default)]
pub(super) struct Live {
    pub state: Option<State>,
    pub renderer: Option<Renderer>,
    pub frame: u32,
    starting: bool,
    capture: Option<String>,
    fault: Option<Value>,
}

impl Live {
    pub fn pump(&mut self, events: &mut EventLoop<()>) -> Result<()> {
        events.pump_app_events(Some(Duration::from_millis(8)), self);
        if let Some(e) = self.fault.take() {
            return Err(e);
        }
        Ok(())
    }
    pub fn next(&mut self, events: &mut EventLoop<()>, capture: Option<String>) -> Result<()> {
        self.starting = self.renderer.is_none();
        self.capture = capture;
        self.wait_for_frame(Instant::now() + Duration::from_secs(10), |app| {
            app.pump(events)
        })
    }

    fn wait_for_frame(
        &mut self,
        deadline: Instant,
        mut pump: impl FnMut(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let before = self.frame;
        while self.frame == before {
            if Instant::now() >= deadline {
                self.capture = None;
                self.renderer = None;
                self.starting = false;
                return Err(error(
                    "unavailable",
                    "No redraw received",
                    "Check the display and restart the run",
                ));
            }
            pump(self)?;
        }
        Ok(())
    }
    fn fail(&mut self, e: Value) {
        if e["code"] != "capture" {
            self.renderer = None;
        }
        self.capture = None;
        self.fault = Some(e);
    }
}
impl ApplicationHandler for Live {
    fn resumed(&mut self, _: &ActiveEventLoop) {}
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if !std::mem::take(&mut self.starting) {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Cry Less Engine")
            .with_inner_size(PhysicalSize::new(WIDTH, HEIGHT))
            .with_resizable(false);
        match events
            .create_window(attrs)
            .map_err(|_| error("window", "Cannot create window", "Check desktop session"))
            .and_then(|w| Renderer::new(Arc::new(w), None))
        {
            Ok(r) => {
                r.window.request_redraw();
                self.renderer = Some(r);
            }
            Err(e) => self.fail(e),
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(r) = &self.renderer else { return };
        if r.window.id() != id {
            return;
        }
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                self.fail(error("interrupted", "Window closed", "Start another run"))
            }
            WindowEvent::RedrawRequested => {
                let capture = self.capture.take();
                r.window.request_redraw();
                if let Err(e) = r.draw(
                    self.state.as_ref().unwrap(),
                    &mut self.frame,
                    capture.as_deref(),
                ) {
                    self.fail(e)
                }
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stalled_redraw_cancels_pending_capture() {
        let mut app = Live {
            capture: Some("unused.ppm".into()),
            ..Live::default()
        };
        let error = app
            .wait_for_frame(Instant::now(), |_| panic!("expired deadline"))
            .unwrap_err();
        assert_eq!(error["code"], "unavailable");
        assert!(app.capture.is_none());
    }
}
