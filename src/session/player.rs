//! Interactive playback: a person at the keyboard drives the commanded run.
use super::{autonomous, live::Input};
use crate::{
    game::{Clock, Direction},
    progress::Store,
    scene::{Result, error},
    simulation::Simulation,
};
use serde_json::json;
use std::{ffi::OsString, time::Duration, time::Instant};
use winit::keyboard::KeyCode;

#[derive(Default)]
struct Controls {
    clock: Clock,
    started: bool,
}

/// Opposite keys cancel. Scenes without diagonal movement keep one axis.
fn direction(input: &Input) -> Direction {
    let held = |a, b| i8::from(input.held.contains(&a) || input.held.contains(&b));
    let x = held(KeyCode::KeyD, KeyCode::ArrowRight) - held(KeyCode::KeyA, KeyCode::ArrowLeft);
    let z = held(KeyCode::KeyS, KeyCode::ArrowDown) - held(KeyCode::KeyW, KeyCode::ArrowUp);
    match (x, z) {
        (1, -1) => Direction::WD,
        (1, 1) => Direction::SD,
        (-1, -1) => Direction::WA,
        (-1, 1) => Direction::SA,
        (1, _) => Direction::D,
        (-1, _) => Direction::A,
        (_, -1) => Direction::W,
        (_, 1) => Direction::S,
        _ => Direction::Neutral,
    }
}

impl Controls {
    /// Applies the keys and the elapsed time. `present` runs after every change,
    /// so the cue of an action is observed before the next tick replaces it.
    fn update(
        &mut self,
        game: &mut Simulation,
        input: &mut Input,
        elapsed: Duration,
        mut present: impl FnMut(&Simulation),
    ) -> Result<()> {
        for key in std::mem::take(&mut input.pressed) {
            // Project bindings come first. Once the round is over they cannot
            // act, so R always restarts it.
            let binding = game.binding(&format!("{key:?}"));
            if key == KeyCode::KeyR && (binding.is_none() || game.finished()) {
                game.reset();
                *self = Self::default();
                present(game);
            } else if let Some(action) = binding {
                self.started = true;
                // A blocked condition is part of play, not a failure.
                if !game.finished() && game.action(&action, 1).is_ok() {
                    present(game);
                }
            } else if key == KeyCode::Space && !game.finished() && game.jump() {
                self.started = true;
            }
        }
        let direction = direction(input);
        if direction != Direction::Neutral {
            self.started = true;
        }
        // Time waits for the first input, so a timed scene cannot end unseen.
        if !self.started || game.finished() {
            self.clock = Clock::default();
            return Ok(());
        }
        let steps = self.clock.steps(elapsed);
        if steps > 0 {
            if game.steerable() {
                game.advance(direction, steps)?;
            } else {
                game.elapse(steps)?;
            }
            present(game);
        }
        Ok(())
    }
}

/// Result of a finished run.
fn outcome(game: &Simulation) -> Option<String> {
    let report = game.report("keyboard");
    game.finished()
        .then(|| report["outcome"].as_str().or(report["status"].as_str()))
        .flatten()
        .map(str::to_owned)
}

/// Runs the project's startup scene until the window closes or Escape.
pub fn run(args: &[OsString]) -> Result<String> {
    let options = autonomous::parse(args)?;
    if options.headless {
        return Err(error(
            "invalid_config",
            "Game play needs a window",
            "Run cryless game play --project DIR [--backend vulkan|dx12]",
        ));
    }
    let (mut session, project_id, scene_id) = autonomous::open(options.project, options.backend)?;
    session.live.input = Some(Input::default());
    autonomous::start(&mut session, &project_id, &scene_id, false)?;
    // Only a person playing reads and writes progress; scripted runs stay
    // the same on every machine.
    let (mut progress, notice) = Store::open(&project_id);
    if let Some(notice) = notice {
        eprintln!("{notice}");
    }
    if let Some(mut game) = session.live.game.take() {
        game.restore(progress.saved());
        session.live.present(&game);
        session.live.game = Some(game);
    }

    let mut controls = Controls::default();
    let mut last = Instant::now();
    let mut shown_outcome = None;
    loop {
        session.live.pump(session.events.as_mut().unwrap())?;
        let now = Instant::now();
        let elapsed = now - last;
        last = now;
        let live = &mut session.live;
        let mut input = live.input.take().expect("interactive run");
        if input.closed || input.pressed.contains(&KeyCode::Escape) {
            break;
        }
        if live.renderer.as_ref().is_some_and(|r| r.suspended()) {
            input.held.clear();
            input.pressed.clear();
            live.input = Some(input);
            continue;
        }
        let mut game = live.game.take().expect("commanded run");
        let updated = controls.update(&mut game, &mut input, elapsed, |game| live.present(game));
        if let Some(notice) = game.saved().and_then(|names| progress.record(names)) {
            eprintln!("{notice}");
        }
        let outcome = outcome(&game);
        if outcome != shown_outcome
            && let Some(renderer) = &live.renderer
        {
            let title = game.title().unwrap_or("Cry Less Engine");
            renderer.window.set_title(&match &outcome {
                Some(result) => format!("{title} | {result}"),
                None => title.to_owned(),
            });
            shown_outcome = outcome;
        }
        live.game = Some(game);
        live.input = Some(input);
        updated?;
        if session.follow_scene()? {
            shown_outcome = None;
        }
    }
    let game = session.live.game.as_ref().expect("commanded run");
    let data = json!({
        "project_id": project_id,
        "scene_id": scene_id,
        "step": game.tick(),
        "status": outcome(game),
        "saved": progress.saved(),
        "frames": session.live.frame,
    });
    session.live.stop_normally();
    Ok(json!({"schema":1,"ok":true,"data":data}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Simulation {
        let mut doc: serde_json::Value = serde_json::from_str(include_str!(
            "../../examples/projects/systems/scene-room.json"
        ))
        .unwrap();
        let state: crate::runtime::State = serde_json::from_value(doc["state"].take()).unwrap();
        Simulation::new(&state, None).unwrap()
    }

    const TICK: Duration = Duration::from_nanos(16_666_667);

    fn run(game: &mut Simulation, controls: &mut Controls, input: &mut Input, ticks: u32) {
        for _ in 0..ticks {
            controls.update(game, input, TICK, |_| ()).unwrap();
        }
    }

    #[test]
    fn keys_move_act_and_restart_a_project() {
        let (mut game, mut controls, mut input) = (game(), Controls::default(), Input::default());
        run(&mut game, &mut controls, &mut input, 30);
        assert_eq!(game.tick(), 0, "time waits for input");

        // Blocked until the actor crosses the sensor.
        input.pressed.push(KeyCode::KeyE);
        run(&mut game, &mut controls, &mut input, 1);
        assert!(game.cue().is_none());

        input.held.insert(KeyCode::KeyD);
        run(&mut game, &mut controls, &mut input, 60);
        assert!(game.report("keyboard")["position_m"][0].as_f64().unwrap() > 0.5);
        input.held.clear();

        let mut cues = vec![];
        input.pressed.push(KeyCode::KeyE);
        controls
            .update(&mut game, &mut input, TICK, |g| cues.push(g.cue().cloned()))
            .unwrap();
        assert_eq!(cues[0].as_ref().unwrap().0, "click");

        run(&mut game, &mut controls, &mut input, 120);
        assert!(game.finished());
        assert_eq!(game.tick(), 120, "a finished scene stops the clock");

        input.pressed.push(KeyCode::KeyR);
        run(&mut game, &mut controls, &mut input, 30);
        assert!(!game.finished());
        assert_eq!(game.tick(), 0);
    }

    #[test]
    fn r_restores_the_start_after_winning_or_losing_even_when_bound() {
        let doc: serde_json::Value = serde_json::from_str(include_str!(
            "../../examples/projects/reach/scene-room.json"
        ))
        .unwrap();
        let mut authored = doc["state"].clone();
        authored["program"]["actions"]["wave"] = json!({});
        // Progress is meant to outlive R; it has its own test below.
        authored["program"]["actions"]["arrive"]
            .as_object_mut()
            .unwrap()
            .remove("save");
        authored["program"]["texts"]
            .as_array_mut()
            .unwrap()
            .retain(|line| line.get("saved").is_none());
        authored["program"]["bindings"]["KeyR"] = json!("wave");
        let state: crate::runtime::State = serde_json::from_value(authored).unwrap();
        let mut game = Simulation::new(&state, None).unwrap();
        let shown = |game: &Simulation| {
            let mut presented = state.clone();
            game.present(&mut presented);
            let value = serde_json::to_value(&presented).unwrap();
            let lines: Vec<String> = presented.shown.iter().map(|l| l.text.clone()).collect();
            (value, lines)
        };
        let start = shown(&game);
        let (mut controls, mut input) = (Controls::default(), Input::default());
        let press = |key| Input {
            pressed: vec![key],
            ..Input::default()
        };

        // During the round the project keeps its R.
        input.pressed.push(KeyCode::KeyR);
        run(&mut game, &mut controls, &mut input, 1);
        assert!(game.tick() > 0);

        for (keys, result) in [
            (&[KeyCode::KeyD, KeyCode::KeyW][..], "success"),
            (&[][..], "failure"),
        ] {
            for &key in keys {
                input.held = [key].into();
                run(
                    &mut game,
                    &mut controls,
                    &mut input,
                    if key == KeyCode::KeyD { 108 } else { 52 },
                );
            }
            input = press(KeyCode::KeyE);
            run(&mut game, &mut controls, &mut input, 700);
            assert_eq!(outcome(&game).as_deref(), Some(result));
            assert!(shown(&game) != start);
            input = press(KeyCode::KeyR);
            run(&mut game, &mut controls, &mut input, 30);
            assert_eq!(game.tick(), 0, "waits for input again");
            assert!(shown(&game) == start, "{result} left something behind");
        }
    }

    #[test]
    fn a_win_is_saved_through_reset_and_a_new_game() {
        let doc: serde_json::Value = serde_json::from_str(include_str!(
            "../../examples/projects/reach/scene-room.json"
        ))
        .unwrap();
        let state: crate::runtime::State = serde_json::from_value(doc["state"].clone()).unwrap();
        let marked = |game: &Simulation| {
            let mut presented = state.clone();
            game.present(&mut presented);
            presented.shown.iter().any(|line| line.saved.is_some())
        };
        let mut game = Simulation::new(&state, None).unwrap();
        let (mut controls, mut input) = (Controls::default(), Input::default());
        assert!(!marked(&game));
        for (key, ticks) in [(KeyCode::KeyD, 108), (KeyCode::KeyW, 52)] {
            input.held = [key].into();
            run(&mut game, &mut controls, &mut input, ticks);
        }
        input.held.clear();
        input.pressed.push(KeyCode::KeyE);
        run(&mut game, &mut controls, &mut input, 1);
        let saved = game.saved().unwrap().clone();
        assert!(saved.contains("reached"));
        game.reset();
        assert!(marked(&game), "reset keeps progress");

        let mut next = Simulation::new(&state, None).unwrap();
        assert!(!marked(&next));
        next.restore(&saved);
        assert!(marked(&next));
    }

    #[test]
    fn opposite_keys_cancel_and_horizontal_wins() {
        let mut input = Input::default();
        input.held.extend([KeyCode::KeyA, KeyCode::ArrowRight]);
        assert_eq!(direction(&input), Direction::Neutral);
        input.held.insert(KeyCode::KeyW);
        assert_eq!(direction(&input), Direction::W);
        input.held.remove(&KeyCode::KeyA);
        assert_eq!(direction(&input), Direction::WD);
        assert_eq!(direction(&input).straight(), Direction::D);
    }
}
