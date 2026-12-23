use crate::{
    render::{Renderer, Resolution},
    runtime::State,
    scene::{Result, error},
    simulation::Simulation as Game,
};
use serde_json::Value;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{Key, KeyCode, NamedKey, PhysicalKey},
    platform::pump_events::EventLoopExtPumpEvents,
    window::{Fullscreen, Window, WindowId},
};

/// Raw keyboard of an interactive run. The player loop consumes it.
#[derive(Default)]
pub(super) struct Input {
    pub held: std::collections::BTreeSet<KeyCode>,
    pub pressed: Vec<KeyCode>,
    pub closed: bool,
}

#[derive(Default)]
pub(super) struct Live {
    /// Present only while a person drives the run.
    pub input: Option<Input>,
    pub backend: Option<&'static str>,
    pub resolution: Resolution,
    pub fullscreen: bool,
    pub hybrid: bool,
    pub state: Option<State>,
    pub game: Option<Game>,
    action_audio: crate::audio::ActionAudio,
    pub(super) cue_bank: Option<Arc<crate::audio::resources::Bank>>,
    cue_player: crate::audio::resources::Player,
    pub presentation: Option<State>,
    pub renderer: Option<Renderer>,
    pub frame: u32,
    starting: bool,
    capture: Option<(String, Instant)>,
    retry_at: Option<Instant>,
    fault: Option<Value>,
}

impl Live {
    pub fn control(&self) -> &'static str {
        if self.hybrid { "hybrid" } else { "commanded" }
    }
    pub fn rendered_state(&self) -> Option<&State> {
        self.presentation.as_ref().or(self.state.as_ref())
    }

    /// The first frame already shows what tick zero declares. Nothing sounds yet.
    pub fn present_start(&mut self) {
        if let (Some(game), Some(state)) = (&self.game, &mut self.presentation) {
            game.present(state);
        }
    }

    pub fn present_game(&mut self) {
        let game = self.game.take().expect("active game");
        self.present(&game);
        self.game = Some(game);
    }

    /// Shows a game the caller currently holds outside this host.
    pub fn present(&mut self, game: &Game) {
        game.present(self.presentation.as_mut().unwrap());
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        renderer.pose(game.tick(), self.presentation.as_ref().unwrap());
        if let Some(bank) = &self.cue_bank {
            self.cue_player
                .observe(bank, game.cue(), renderer.suspended(), game.tick() == 0);
        } else if renderer.suspended() || game.tick() == 0 {
            self.action_audio = Default::default();
        } else if game.cue().is_some() {
            self.action_audio.trigger();
        }
        renderer.window.request_redraw();
    }

    /// Replaces the running scene. The authored scene of the session stays.
    pub fn enter(&mut self, state: State, game: Game) -> Result<()> {
        game.present(self.presentation.insert(state));
        self.game = Some(game);
        let Some(window) = self.renderer.take().map(|r| r.window.clone()) else {
            return Ok(());
        };
        // Meshes and object slots belong to a renderer for its whole life.
        let shown = self.presentation.as_ref().unwrap();
        let renderer = Renderer::new(
            window,
            self.backend,
            shown,
            self.resolution,
            self.fullscreen,
        )?;
        renderer.pose(0, shown);
        let title = self.game.as_ref().and_then(Game::title);
        renderer
            .window
            .set_title(title.unwrap_or("Cry Less Engine"));
        renderer.window.request_redraw();
        self.renderer = Some(renderer);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.renderer = None;
        self.game = None;
        self.action_audio = Default::default();
        self.cue_player = Default::default();
        self.presentation = None;
    }

    pub fn stop_normally(&mut self) {
        if let Some(renderer) = &mut self.renderer {
            renderer.finish_gpu_profile();
        }
        self.stop();
    }

    pub fn pump(&mut self, events: &mut EventLoop<()>) -> Result<()> {
        if let Some(renderer) = &mut self.renderer {
            let was_suspended = renderer.suspended();
            renderer.poll_minimized();
            if renderer.suspended() {
                self.action_audio = Default::default();
                self.cue_player.silence();
            }
            if was_suspended && !renderer.suspended() {
                renderer.window.request_redraw();
            }
        }
        if self.retry_at.is_some_and(|due| Instant::now() >= due) {
            self.retry_at = None;
            if let Some(renderer) = &self.renderer {
                renderer.window.request_redraw();
            }
        }
        events.pump_app_events(Some(Duration::from_millis(8)), self);
        if let Some(e) = self.fault.take() {
            return Err(e);
        }
        Ok(())
    }
    pub fn next(&mut self, events: &mut EventLoop<()>, capture: Option<String>) -> Result<()> {
        self.starting = self.renderer.is_none();
        if self.starting {
            self.retry_at = None;
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        self.capture = capture.map(|path| (path, deadline));
        self.wait_for_frame(deadline, |app| app.pump(events))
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
                self.starting = false;
                if self.frame == 0 {
                    self.retry_at = None;
                    self.stop();
                }
                let mut failure = error(
                    "unavailable",
                    "No frame received before deadline",
                    "Check the display, then retry or stop the run",
                );
                failure["stage"] = serde_json::json!("redraw");
                return Err(failure);
            }
            pump(self)?;
        }
        Ok(())
    }
    fn fail(&mut self, e: Value) {
        if e["code"] != "capture" {
            self.stop();
            self.retry_at = None;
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
            .with_title(
                self.game
                    .as_ref()
                    .and_then(Game::title)
                    .unwrap_or("Cry Less Engine"),
            )
            .with_inner_size(self.resolution.physical())
            .with_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)))
            .with_resizable(true);
        match events
            .create_window(attrs)
            .map_err(|_| error("window", "Cannot create window", "Check desktop session"))
            .and_then(|w| {
                Renderer::new(
                    Arc::new(w),
                    self.backend,
                    self.rendered_state().unwrap(),
                    self.resolution,
                    self.fullscreen,
                )
            }) {
            Ok(r) => {
                r.pose(0, self.rendered_state().unwrap());
                r.window.request_redraw();
                self.renderer = Some(r);
            }
            Err(e) => self.fail(e),
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(r) = &mut self.renderer else { return };
        if r.window.id() != id {
            return;
        }
        if let Some(input) = &mut self.input {
            match &event {
                // Closing is how a player leaves, not a failed run.
                WindowEvent::CloseRequested => {
                    input.closed = true;
                    return;
                }
                WindowEvent::Focused(false) => input.held.clear(),
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic: false,
                    ..
                } if event.logical_key != Key::Named(NamedKey::F11) => {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        if !event.state.is_pressed() {
                            input.held.remove(&code);
                        } else if !event.repeat {
                            input.held.insert(code);
                            input.pressed.push(code);
                        }
                    }
                    return;
                }
                _ => (),
            }
        }
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => {
                self.fail(error("interrupted", "Window closed", "Start another run"))
            }
            WindowEvent::Resized(size) => {
                r.resize(size);
                if !r.suspended() {
                    r.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                r.resize(r.window.inner_size());
                if !r.suspended() {
                    r.window.request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                r.occlude(occluded);
                if !r.suspended() {
                    r.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state.is_pressed()
                && !event.repeat
                && event.logical_key != Key::Named(NamedKey::F11)
                && self.hybrid
                && r.window.has_focus()
                && self.game.as_ref().is_some_and(|g| g.has_actions()) =>
            {
                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(game) = self.game.as_mut()
                    && !game.finished()
                    && let Some(action) = game.binding(&format!("{code:?}"))
                    && game.action(&action, 1).is_ok()
                {
                    self.present_game();
                }
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.logical_key == Key::Named(NamedKey::F11)
                && event.state.is_pressed()
                && !event.repeat =>
            {
                r.toggle_fullscreen();
            }
            WindowEvent::RedrawRequested => {
                r.poll_minimized();
                match r.draw(
                    self.presentation.as_ref().or(self.state.as_ref()).unwrap(),
                    &mut self.frame,
                    self.capture
                        .as_ref()
                        .map(|(path, deadline)| (path.as_str(), *deadline)),
                ) {
                    Ok(true) => {
                        self.capture = None;
                        self.retry_at = None;
                        r.window.request_redraw();
                    }
                    Ok(false) => self.retry_at = Some(Instant::now() + Duration::from_millis(32)),
                    Err(e) => {
                        if e["code"] == "capture" {
                            r.window.request_redraw();
                        }
                        self.fail(e)
                    }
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
    fn closing_during_capture_clears_pending_work_and_reports_once() {
        let mut app = Live {
            frame: 3,
            capture: Some(("unused.ppm".into(), Instant::now())),
            retry_at: Some(Instant::now()),
            ..Live::default()
        };
        let fault = app
            .wait_for_frame(Instant::now() + Duration::from_secs(1), |app| {
                app.fail(error("interrupted", "Window closed", "Start another run"));
                Err(app.fault.take().unwrap())
            })
            .unwrap_err();
        assert_eq!(fault["code"], "interrupted");
        assert!(app.capture.is_none() && app.retry_at.is_none() && app.fault.is_none());
        assert_eq!(app.frame, 3);
        assert!(
            app.wait_for_frame(Instant::now() + Duration::from_secs(1), |app| {
                assert!(app.capture.is_none());
                app.frame += 1;
                Ok(())
            })
            .is_ok()
        );
    }

    #[test]
    fn stalled_redraw_cancels_pending_capture() {
        let mut app = Live {
            frame: 12,
            capture: Some(("unused.ppm".into(), Instant::now())),
            ..Live::default()
        };
        let error = app
            .wait_for_frame(Instant::now(), |_| panic!("expired deadline"))
            .unwrap_err();
        assert_eq!(error["code"], "unavailable");
        assert_eq!(error["stage"], "redraw");
        assert!(app.capture.is_none());
        assert_eq!(app.frame, 12);
        assert!(
            app.wait_for_frame(Instant::now() + Duration::from_secs(1), |app| {
                assert!(app.capture.is_none());
                app.frame += 1;
                Ok(())
            })
            .is_ok()
        );
        assert_eq!(app.frame, 13);
    }
}
