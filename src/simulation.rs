mod systems;
use crate::{
    game::{Direction, Game},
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
    #[serde(default)]
    walk_audio: bool,
    #[serde(default, deserialize_with = "crate::runtime::records")]
    surfaces: Vec<crate::terrain::Surface>,
}

pub enum Simulation {
    Systems(Box<systems::Systems>),
    Grid(Game),
    Actions(Box<crate::actions::World>),
    Walking(Walk),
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
        if self.config.walk_audio && self.tick == 1 {
            self.audio.push(json!({"id":"street_air","tick":1}));
            self.history.push(
                self.tick,
                crate::events::Event::PresentationCue {
                    id: "street_air".into(),
                },
            );
        }
        let before = self.offset;
        for (axis, delta) in direction.axes().into_iter().enumerate() {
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
            if self.config.walk_audio && self.tick.is_multiple_of(30) {
                self.audio.push(json!({"id":"footstep","tick":self.tick}));
                self.history.push(
                    self.tick,
                    crate::events::Event::PresentationCue {
                        id: "footstep".into(),
                    },
                );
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
            Self::Grid(g) => &g.history,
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
            _ => None,
        }
    }
    pub fn walk_audio(&self) -> bool {
        matches!(self, Self::Walking(w) if w.config.walk_audio)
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
            Ok(Self::Walking(Walk {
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
            }))
        } else {
            Game::from_state(state).map(Self::Grid)
        }
    }
    /// The object the player steers, when there is one.
    pub fn actor(&self) -> Option<&str> {
        match self {
            Self::Systems(w) => Some(w.physics.actor()),
            Self::Grid(g) => Some(g.actor()),
            Self::Walking(w) => Some(&w.config.object),
            Self::Actions(_) => None,
        }
    }
    pub fn view(&self) -> Option<&crate::runtime::Presentation> {
        match self {
            Self::Grid(g) => Some(&g.rules.view),
            _ => None,
        }
    }
    pub fn footsteps(&self) -> usize {
        match self {
            Self::Walking(w) => w.audio.iter().filter(|v| v["id"] == "footstep").count(),
            _ => 0,
        }
    }
    pub fn tick(&self) -> u64 {
        match self {
            Self::Systems(w) => w.physics.tick(),
            Self::Walking(w) => w.tick,
            Self::Grid(g) => g.tick(),
            Self::Actions(w) => w.tick,
        }
    }
    /// Whether a direction moves something. Action-only scenes have no actor.
    pub fn steerable(&self) -> bool {
        !matches!(self, Self::Actions(_))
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
        self.won()
            || matches!(self,Self::Actions(w) if w.outcome.is_some())
            || matches!(self,Self::Systems(w) if w.finished())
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
            _ => self.view().map(|v| v.titles[0].as_str()),
        }
    }
    pub fn won(&self) -> bool {
        matches!(self,Self::Grid(g) if g.won())
    }
    pub fn check_progress(&self, round: u64, step: u64) -> Result<()> {
        match self {
            Self::Systems(w) if w.physics.round == round && w.physics.tick() == step => Ok(()),
            Self::Grid(g) => g.check_progress(round, step),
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
            Self::Grid(g) => g.advance(d, n),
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
            Self::Grid(g) => g.reset(),
            Self::Walking(w) => {
                w.round += 1;
                w.history.reset();
                w.tick = 0;
                w.height = 0;
                w.offset = [0; 2];
                w.events.clear();
                w.audio.clear();
            }
        }
    }
    pub fn present(&self, s: &mut State) {
        match self {
            Self::Systems(w) => w.present(s),
            Self::Actions(w) => w.present(s),
            Self::Grid(g) => g.present(s),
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
            Self::Grid(g) => g.report(control),
            Self::Walking(w) => {
                json!({"game_id":"walk","object":w.config.object,"round_id":w.round,"step":w.tick,"y":w.origin[1]+w.height as f32/60000.,"xz":w.position(),"status":"em_jogo","control":control,"events":w.events,"audio":w.audio})
            }
        }
    }
}
