use crate::{
    runtime::{Runtime, State},
    scene::{Result, error},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::runtime::{Material, Presentation};

pub const PRESENTATION: Presentation = Presentation {
    highlight: "jogador",
    materials: &[("barreira", Material::Barrier), ("meta", Material::Goal)],
    titles: [TITLE, "It Was Right There — You win! · R to restart"],
    floor_fill: true,
};

pub const ID: &str = "it-was-right-there";
pub const TITLE: &str = "It Was Right There";
const SCENE: &str = include_str!("../examples/games/it-was-right-there/cena-de-referencia.json");
const SCRIPT: &str =
    include_str!("../examples/games/it-was-right-there/roteiro-de-referencia.json");
const HZ: u128 = 60;
const NANOS: u128 = 1_000_000_000;
const MAX_CATCH_UP: u128 = 8;
pub const MAX_BATCH: u32 = 120;

pub fn scene() -> Runtime {
    Runtime::read(SCENE.as_bytes()).expect("bundled game scene")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Direction {
    #[serde(rename = "neutral")]
    Neutral,
    W,
    A,
    S,
    D,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Game {
    xz: [i32; 2],
    step: u64,
    round: u64,
    won: bool,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            xz: [0, 48],
            step: 0,
            round: 1,
            won: false,
        }
    }
}

impl Direction {
    pub fn axes(self) -> [i32; 2] {
        match self {
            Direction::Neutral => [0, 0],
            Direction::W => [0, -1],
            Direction::A => [-1, 0],
            Direction::S => [0, 1],
            Direction::D => [1, 0],
        }
    }
}
impl Game {
    pub fn won(&self) -> bool {
        self.won
    }

    pub fn advance(&mut self, direction: Direction, steps: u32) -> u32 {
        let mut applied = 0;
        for _ in 0..steps {
            if self.won {
                break;
            }
            let [dx, dz] = direction.axes();
            let [x, z] = self.xz;
            let next_x = (x + dx).clamp(-72, 72);
            let next_z = (z + dz).clamp(-72, 72);
            // The expanded wall covers the entire left edge of the playable
            // area. Strict inequalities allow contact on all reachable faces.
            if next_x >= 40 || !(-15..=15).contains(&next_z) {
                self.xz = [next_x, next_z];
            }
            self.step += 1;
            applied += 1;
            let [x, z] = self.xz;
            self.won = (-8..=8).contains(&x) && (-56..=-40).contains(&z);
        }
        applied
    }

    pub fn reset(&mut self) {
        *self = Self {
            round: self.round + 1,
            ..Self::default()
        };
    }

    pub fn check_progress(&self, round: u64, step: u64) -> Result<()> {
        if round != self.round || step != self.step {
            return Err(error(
                "game_conflict",
                "Round or step has changed",
                "Read game.state before another mutation",
            ));
        }
        Ok(())
    }

    fn position(&self) -> [f32; 2] {
        self.xz.map(|p| p as f32 / 16.)
    }

    pub fn report(&self, control: &str) -> Value {
        json!({"game_id":ID,"round_id":self.round,"step":self.step,"xz":self.position(),
            "status":if self.won {"vitoria"} else {"em_jogo"},"control":control})
    }

    pub fn present(&self, state: &mut State) {
        let [x, z] = self.position();
        let Some(player) = state
            .objects
            .iter_mut()
            .find(|obj| obj.id == PRESENTATION.highlight)
        else {
            return;
        };
        let position = &mut player.transform.position;
        position[0] = x;
        position[2] = z;
    }
}

#[derive(Default)]
struct Clock {
    fraction: u128,
}

impl Clock {
    fn steps(&mut self, elapsed: Duration) -> u32 {
        let ticks = self.fraction + elapsed.as_nanos() * HZ;
        self.fraction = ticks % NANOS;
        (ticks / NANOS).min(MAX_CATCH_UP) as u32
    }
}

#[derive(Default)]
pub struct Keyboard {
    held: u8,
    focused: bool,
    started: bool,
    clock: Clock,
}

impl Keyboard {
    pub fn focus(&mut self, focused: bool) {
        self.held = 0;
        self.started = false;
        self.clock = Clock::default();
        self.focused = focused;
    }

    fn direction(&self) -> Direction {
        let [w, a, s, d] = [0b11, 0b1100, 0b110000, 0b11000000].map(|mask| self.held & mask != 0);
        match (i8::from(d) - i8::from(a), i8::from(s) - i8::from(w)) {
            (1, _) => Direction::D,
            (-1, _) => Direction::A,
            (_, -1) => Direction::W,
            (_, 1) => Direction::S,
            _ => Direction::Neutral,
        }
    }

    pub fn key(&mut self, game: &mut Game, key: KeyCode, pressed: bool, repeat: bool) {
        if !self.focused || repeat {
            return;
        }
        let slot = match key {
            KeyCode::KeyW => 0,
            KeyCode::ArrowUp => 1,
            KeyCode::KeyA => 2,
            KeyCode::ArrowLeft => 3,
            KeyCode::KeyS => 4,
            KeyCode::ArrowDown => 5,
            KeyCode::KeyD => 6,
            KeyCode::ArrowRight => 7,
            KeyCode::KeyR if pressed => {
                game.reset();
                self.focus(true);
                return;
            }
            _ => return,
        };
        if pressed {
            self.started = true;
            self.held |= 1 << slot;
        } else {
            self.held &= !(1 << slot);
        }
    }

    pub fn update(&mut self, game: &mut Game, elapsed: Duration) {
        if self.started {
            game.advance(self.direction(), self.clock.steps(elapsed));
        }
    }
}

#[derive(Deserialize)]
enum Action {
    W,
    A,
    S,
    D,
    R,
}

#[derive(Deserialize)]
struct Segment {
    acao: Action,
    passos: Option<u32>,
}

#[derive(Deserialize)]
struct Script {
    sequencia: Vec<Segment>,
}

pub fn replay() -> Result<Value> {
    let invalid = || {
        error(
            "invalid_replay",
            "Invalid bundled reference replay",
            "Check the game reference script",
        )
    };
    let script: Script = serde_json::from_str(SCRIPT).map_err(|_| invalid())?;
    let mut game = Game::default();
    let mut checkpoints = vec![game.report("commanded")];
    for segment in script.sequencia {
        let direction = match segment.acao {
            Action::W => Direction::W,
            Action::A => Direction::A,
            Action::S => Direction::S,
            Action::D => Direction::D,
            Action::R if segment.passos.is_none() => {
                game.reset();
                checkpoints.push(game.report("commanded"));
                continue;
            }
            Action::R => return Err(invalid()),
        };
        let steps = segment
            .passos
            .filter(|n| (1..=MAX_BATCH).contains(n))
            .ok_or_else(invalid)?;
        game.advance(direction, steps);
        checkpoints.push(game.report("commanded"));
    }
    Ok(json!({"game_id": ID, "title": TITLE, "steps_per_second": HZ, "checkpoints": checkpoints}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_replays_the_same_keyboard_agenda_at_30_60_and_120_hz() {
        let agenda = [
            (KeyCode::KeyW, 48),
            (KeyCode::ArrowRight, 48),
            (KeyCode::ArrowUp, 56),
            (KeyCode::KeyA, 40),
        ];
        let mut expected = Game::default();
        for (key, steps) in agenda {
            let mut mapper = Keyboard::default();
            mapper.focus(true);
            mapper.key(&mut expected, key, true, false);
            expected.advance(mapper.direction(), steps);
        }
        assert_eq!(expected.step, 192);
        assert!(expected.won());
        for hz in [30, 60, 120] {
            let mut game = Game::default();
            let mut keyboard = Keyboard::default();
            keyboard.focus(true);
            let mut frame = 0;
            let mut prev = 0;
            for (key, steps) in agenda {
                keyboard.key(&mut game, key, true, false);
                for _ in 0..steps * hz / 60 {
                    frame += 1;
                    let now = (frame * 1_000_000_000_u64).div_ceil(hz as u64);
                    keyboard.update(&mut game, Duration::from_nanos(now - prev));
                    prev = now;
                }
                keyboard.key(&mut game, key, false, false);
            }
            assert_eq!(game, expected);
        }
    }

    #[test]
    fn catch_up_caps_whole_steps_and_retains_only_the_fraction() {
        let mut clock = Clock::default();
        assert_eq!(clock.steps(Duration::from_millis(1_010)), 8);
        assert_eq!(clock.steps(Duration::from_millis(6)), 0);
        assert_eq!(clock.steps(Duration::from_millis(1)), 1);
        assert_eq!(clock.steps(Duration::ZERO), 0);
    }

    #[test]
    fn keyboard_opposites_aliases_release_focus_and_reset() {
        let mut game = Game::default();
        let mut input = Keyboard::default();
        let step = Duration::from_nanos(16_666_667);
        input.focus(true);
        input.key(&mut game, KeyCode::KeyW, true, false);
        input.key(&mut game, KeyCode::KeyS, true, false);
        input.key(&mut game, KeyCode::KeyA, true, false);
        input.key(&mut game, KeyCode::KeyD, true, false);
        input.update(&mut game, step);
        assert_eq!(game.xz, [0, 48]);
        input.key(&mut game, KeyCode::KeyS, false, false);
        input.key(&mut game, KeyCode::KeyA, false, false);
        input.update(&mut game, step);
        assert_eq!(game.xz, [1, 48]);
        input.key(&mut game, KeyCode::ArrowRight, true, false);
        input.key(&mut game, KeyCode::KeyD, false, false);
        input.update(&mut game, step);
        assert_eq!(game.xz, [2, 48]);
        input.key(&mut game, KeyCode::ArrowRight, false, false);
        input.update(&mut game, step);
        assert_eq!(game.xz, [2, 47]);
        input.key(&mut game, KeyCode::KeyW, false, false);
        input.update(&mut game, step);
        assert_eq!(game.xz, [2, 47]);
        input.key(&mut game, KeyCode::KeyW, true, false);
        input.update(&mut game, Duration::from_millis(10));
        input.focus(false);
        input.update(&mut game, Duration::from_secs(5));
        assert_eq!(game.step, 5);
        input.focus(true);
        input.key(&mut game, KeyCode::KeyW, true, true);
        input.update(&mut game, Duration::from_millis(7));
        assert_eq!(game.step, 5);
        input.update(&mut game, step);
        assert_eq!(game.xz, [2, 47]);
        assert_eq!(game.step, 5);
        input.key(&mut game, KeyCode::KeyW, true, false);
        input.key(&mut game, KeyCode::KeyR, true, false);
        input.key(&mut game, KeyCode::KeyR, true, true);
        assert_eq!(
            game,
            Game {
                round: 2,
                ..Game::default()
            }
        );
        input.update(&mut game, Duration::from_secs(1));
        assert_eq!(
            game,
            Game {
                round: 2,
                ..Game::default()
            }
        );
    }

    #[test]
    fn wall_contact_tangent_opening_and_outer_limits() {
        let mut game = Game::default();
        game.advance(Direction::W, 48);
        assert_eq!(game.xz, [0, 16]);
        game.advance(Direction::D, 39);
        game.advance(Direction::W, 20);
        assert_eq!(game.xz, [39, 16]);
        game.advance(Direction::D, 1);
        game.advance(Direction::W, 14);
        assert_eq!(game.xz, [40, 2]);
        game.advance(Direction::A, 20);
        assert_eq!(game.xz, [40, 2]);
        game.advance(Direction::W, 18);
        game.advance(Direction::A, 40);
        game.advance(Direction::S, 20);
        assert_eq!(game.xz, [0, -16]);
        game.advance(Direction::A, 120);
        assert_eq!(game.xz, [-72, -16]);
        game.advance(Direction::D, 150);
        assert_eq!(game.xz, [72, -16]);
        game.advance(Direction::W, 120);
        assert_eq!(game.xz, [72, -72]);
        game.advance(Direction::S, 150);
        assert_eq!(game.xz, [72, 72]);
    }

    #[test]
    fn win_stops_a_batch_and_freezes_until_reset() {
        let mut game = Game::default();
        for (direction, steps) in [
            (Direction::W, 48),
            (Direction::D, 48),
            (Direction::W, 56),
            (Direction::A, 39),
        ] {
            assert_eq!(game.advance(direction, steps), steps);
        }
        assert_eq!(game.step, 191);
        assert_eq!(game.position(), [0.5625, -2.5]);
        assert!(!game.won());
        assert_eq!(game.advance(Direction::A, MAX_BATCH), 1);
        assert!(game.won());
        assert_eq!(game.step, 192);
        assert_eq!(game.position(), [0.5, -2.5]);
        assert_eq!(game.advance(Direction::S, 10), 0);
        game.reset();
        assert_eq!(
            game,
            Game {
                round: 2,
                ..Game::default()
            }
        );
    }
}
