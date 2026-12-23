mod systems;
use crate::{
    game::Direction,
    runtime::State,
    scene::{Result, error},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    object: String,
    speed_mm_s: i64,
    /// Project cue played every half second of movement.
    #[serde(default)]
    step_cue: Option<String>,
    #[serde(default, deserialize_with = "crate::runtime::records")]
    surfaces: Vec<crate::terrain::Surface>,
}

pub enum Simulation {
    Systems(Box<systems::Systems>),
    Actions(Box<crate::actions::World>),
    Walking(Box<Walk>),
}
pub struct Walk {
    history: crate::events::History,
    config: Config,
    origin: [f32; 3],
    base: [i64; 2],
    height: i64,
    // One unit is 1/60 mm. No fractional remainder is discarded per tick.
    offset: [i64; 2],
    round: u64,
    tick: u64,
    events: Vec<Value>,
    audio: Vec<Value>,
    cue: Option<(String, u64)>,
}

impl Config {
    pub fn step_cue(&self) -> Option<&str> {
        self.step_cue.as_deref()
    }
}

impl Walk {
    fn position(&self) -> [f32; 2] {
        [
            self.origin[0] + self.offset[0] as f32 / 60000.,
            self.origin[2] + self.offset[1] as f32 / 60000.,
        ]
    }
    fn tick(&mut self, direction: Direction) {
        self.tick += 1;
        let before = self.offset;
        for (axis, delta) in direction.straight().axes().into_iter().enumerate() {
            let base = self.base[axis];
            self.offset[axis] = (self.offset[axis] + i64::from(delta) * self.config.speed_mm_s)
                .clamp(-60000000 - base, 60000000 - base);
        }
        let world = |v: [i64; 2]| [v[0] + self.base[0], v[1] + self.base[1]];
        let (pos, height) =
            crate::terrain::slide(&self.config.surfaces, world(before), world(self.offset));
        if pos != world(self.offset) {
            self.history.push(
                self.tick,
                crate::events::Event::TerrainContact {
                    entity: self.config.object.clone(),
                },
            );
            self.events
                .push(json!({"kind":"contact","tick":self.tick,"object":self.config.object}));
        }
        self.offset = [pos[0] - self.base[0], pos[1] - self.base[1]];
        self.height = height;
        if before != self.offset {
            if let Some(id) = &self.config.step_cue
                && self.tick.is_multiple_of(30)
            {
                self.audio.push(json!({"id":id,"tick":self.tick}));
                self.history.push(
                    self.tick,
                    crate::events::Event::PresentationCue { id: id.clone() },
                );
                self.cue = Some((id.clone(), self.tick));
            }
            self.events
                .push(json!({"kind":"move","tick":self.tick,"xz":self.position()}));
            self.history.push(
                self.tick,
                crate::events::Event::Move {
                    entity: self.config.object.clone(),
                    xz: self.position(),
                },
            );
        }
    }
}
impl Simulation {
    pub fn history(&self) -> &crate::events::History {
        match self {
            Self::Systems(w) => &w.physics.history,
            Self::Actions(w) => &w.history,
            Self::Walking(w) => &w.history,
        }
    }
    pub fn has_actions(&self) -> bool {
        matches!(self, Self::Actions(_)) || matches!(self,Self::Systems(w) if w.program.is_some())
    }
    pub fn cue(&self) -> Option<&(String, u64)> {
        match self {
            Self::Actions(w) => w.cue.as_ref(),
            Self::Systems(w) => w.program.as_ref().and_then(|p| p.cue.as_ref()),
            Self::Walking(w) => w.cue.as_ref(),
        }
    }
    pub fn new(state: &State, config: Option<Config>) -> Result<Self> {
        if let Some(physics) = &state.physics {
            if config.is_some() {
                return Err(error(
                    "invalid_controller",
                    "Physics controller cannot share transform ownership with legacy controllers",
                    "Use the entity physics configuration alone",
                ));
            }
            return systems::Systems::new(state, physics).map(|w| Self::Systems(Box::new(w)));
        }
        if let Some(program) = &state.program {
            if config.is_some() || !program.valid(state) {
                return Err(crate::diagnostic::EngineError::InvalidProgram.into());
            }
            return Ok(Self::Actions(Box::new(crate::actions::World::new(
                *program.clone(),
                state,
            ))));
        }
        if let Some(config) = config {
            let invalid = || {
                error(
                    "invalid_controller",
                    "Invalid walk configuration",
                    "Select an existing object and speed 1..60000 mm/s",
                )
            };
            let origin = state
                .objects
                .iter()
                .find(|o| o.id == config.object)
                .ok_or_else(invalid)?
                .transform
                .position;
            let base = [origin[0], origin[2]].map(|x| (x as f64 * 60000.).round() as i64);
            if !crate::terrain::valid(&config.surfaces, base, origin[1])
                || !(1..=60000).contains(&config.speed_mm_s)
            {
                return Err(invalid());
            }
            Ok(Self::Walking(Box::new(Walk {
                history: crate::events::History::default(),
                config,
                origin,
                base,
                height: 0,
                offset: [0; 2],
                round: 1,
                tick: 0,
                events: vec![],
                audio: vec![],
                cue: None,
            })))
        } else {
            Err(error(
                "invalid_game_scene",
                "The scene declares nothing to control",
                "Declare program or physics, or a startup walk",
            ))
        }
    }
    /// The object the player steers, when there is one.
    /// The collision world, in scenes that declare physics.
    pub fn physics(&self) -> Option<&crate::physics::World> {
        match self {
            Self::Systems(w) => Some(&w.physics),
            _ => None,
        }
    }
    pub fn actor(&self) -> Option<&str> {
        match self {
            Self::Systems(w) => Some(w.physics.actor()),
            Self::Walking(w) => Some(&w.config.object),
            Self::Actions(_) => None,
        }
    }
    pub fn tick(&self) -> u64 {
        match self {
            Self::Systems(w) => w.physics.tick(),
            Self::Walking(w) => w.tick,
            Self::Actions(w) => w.tick,
        }
    }
    /// Whether a direction moves something. Action-only scenes have no actor.
    pub fn steerable(&self) -> bool {
        !matches!(self, Self::Actions(_))
    }
    /// Asks for a jump on the next tick. False when the scene has none.
    pub fn jump(&mut self) -> bool {
        match self {
            Self::Systems(w) => w.jump(),
            _ => false,
        }
    }
    /// Lets time pass with no input. Only scheduled scenes support it.
    pub fn elapse(&mut self, steps: u32) -> Result<u32> {
        match self {
            Self::Actions(w) => Ok(w.elapse(steps)),
            Self::Systems(w) => w.advance(Direction::Neutral, steps, None),
            _ => Err(crate::diagnostic::EngineError::InvalidProgram.into()),
        }
    }
    pub fn finished(&self) -> bool {
        matches!(self,Self::Actions(w) if w.finished())
            || matches!(self,Self::Systems(w) if w.finished())
    }
    /// The scene an action asked for, which only the host can load.
    pub fn next_scene(&self) -> Option<&str> {
        self.program()?.next.as_deref()
    }
    /// Drops the request for another scene, so this one goes on.
    pub fn stay(&mut self) {
        match self {
            Self::Actions(w) => w.next = None,
            Self::Systems(w) => {
                if let Some(program) = &mut w.program {
                    program.next = None;
                }
            }
            Self::Walking(_) => {}
        }
    }
    fn round(&self) -> u64 {
        match self {
            Self::Systems(w) => w.physics.round,
            Self::Actions(w) => w.round,
            Self::Walking(w) => w.round,
        }
    }
    /// Continues the run of `previous` in this scene: a later round, its
    /// progress, and a history that starts by naming the scene.
    pub fn follow(&mut self, previous: &Self, scene: &str) {
        if let Some(saved) = previous.saved() {
            self.restore(saved);
        }
        let round = previous.round() + 1;
        let mut history = crate::events::History::following(previous.history());
        history.push(
            0,
            crate::events::Event::SceneChange {
                scene: scene.into(),
            },
        );
        match self {
            Self::Actions(w) => (w.round, w.history) = (round, history),
            Self::Systems(w) => {
                (w.physics.round, w.physics.history) = (round, history);
                if let Some(program) = &mut w.program {
                    program.round = round;
                }
            }
            Self::Walking(w) => (w.round, w.history) = (round, history),
        }
    }
    pub fn action(&mut self, id: &str, steps: u32) -> Result<u32> {
        match self {
            Self::Actions(w) => Ok(w.advance(id, steps)?),
            Self::Systems(w) => w.advance(Direction::Neutral, steps, Some(id)),
            _ => Err(crate::diagnostic::EngineError::UnknownAction.into()),
        }
    }
    pub fn binding(&self, key: &str) -> Option<String> {
        match self {
            Self::Actions(w) => w.program.bindings.get(key).cloned(),
            Self::Systems(w) => w
                .program
                .as_ref()
                .and_then(|p| p.program.bindings.get(key).cloned()),
            _ => None,
        }
    }
    pub fn title(&self) -> Option<&str> {
        match self {
            Self::Actions(w) => w.program.title.as_deref(),
            Self::Systems(w) => w.program.as_ref().and_then(|p| p.program.title.as_deref()),
            _ => None,
        }
    }
    fn program(&self) -> Option<&crate::actions::World> {
        match self {
            Self::Actions(w) => Some(w),
            Self::Systems(w) => w.program.as_ref(),
            Self::Walking(_) => None,
        }
    }
    /// Names the program has saved, when there is a program.
    pub fn saved(&self) -> Option<&std::collections::BTreeSet<String>> {
        self.program().map(|w| &w.saved)
    }
    /// Gives a new run the progress of earlier ones.
    pub fn restore(&mut self, saved: &std::collections::BTreeSet<String>) {
        let program = match self {
            Self::Actions(w) => Some(w.as_mut()),
            Self::Systems(w) => w.program.as_mut(),
            Self::Walking(_) => None,
        };
        if let Some(world) = program {
            world.saved.clone_from(saved);
        }
    }
    pub fn check_progress(&self, round: u64, step: u64) -> Result<()> {
        match self {
            Self::Systems(w) if w.physics.round == round && w.physics.tick() == step => Ok(()),
            Self::Actions(w) if w.round == round && w.tick == step => Ok(()),
            Self::Walking(w) if w.round == round && w.tick == step => Ok(()),
            _ => Err(error(
                "game_conflict",
                "Round or step has changed",
                "Read game.state",
            )),
        }
    }
    pub fn advance(&mut self, d: Direction, n: u32) -> Result<u32> {
        Ok(match self {
            Self::Systems(w) => w.advance(d, n, None)?,
            Self::Actions(_) => return Err(crate::diagnostic::EngineError::UnknownAction.into()),
            Self::Walking(w) => {
                w.events.clear();
                w.audio.clear();
                for _ in 0..n {
                    w.tick(d)
                }
                n
            }
        })
    }
    pub fn reset(&mut self) {
        match self {
            Self::Systems(w) => w.reset(),
            Self::Actions(w) => w.reset(),
            Self::Walking(w) => {
                w.round += 1;
                w.history.reset();
                w.tick = 0;
                w.height = 0;
                w.offset = [0; 2];
                w.events.clear();
                w.audio.clear();
                w.cue = None;
            }
        }
    }
    pub fn present(&self, s: &mut State) {
        match self {
            Self::Systems(w) => w.present(s),
            Self::Actions(w) => w.present(s),
            Self::Walking(w) => {
                let [x, z] = w.position();
                if let Some(o) = s.objects.iter_mut().find(|o| o.id == w.config.object) {
                    o.transform.position = [x, w.origin[1] + w.height as f32 / 60000., z];
                }
            }
        }
    }
    pub fn report(&self, control: &str) -> Value {
        match self {
            Self::Systems(w) => w.report(control),
            Self::Actions(w) => w.report(control),
            Self::Walking(w) => {
                json!({"object":w.config.object,"round_id":w.round,"step":w.tick,"y":w.origin[1]+w.height as f32/60000.,"xz":w.position(),"status":"playing","control":control,"events":w.events,"audio":w.audio})
            }
        }
    }
}
