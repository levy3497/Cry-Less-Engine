use crate::runtime::{Camera, State, valid_id};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub actions: BTreeMap<String, Action>,
    #[serde(default)]
    pub bindings: BTreeMap<String, String>,
    #[serde(default)]
    pub duration: Option<u64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub sensors: BTreeSet<String>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    #[serde(default)]
    pub requires: Option<String>,
    #[serde(default)]
    pub signal: Option<String>,
    #[serde(default)]
    pub cue: Option<String>,
    #[serde(default)]
    pub material: Option<(String, String)>,
    #[serde(default)]
    pub move_to: Option<(String, [f32; 3])>,
    #[serde(default)]
    pub camera: Option<Camera>,
    #[serde(default)]
    pub outcome: Option<Outcome>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    Failure,
    Duration,
}

impl Program {
    pub fn valid(&self, state: &State) -> bool {
        let ids = state
            .objects
            .iter()
            .map(|o| o.id.as_str())
            .collect::<BTreeSet<_>>();
        self.actions.len() <= 256
            && self.bindings.len() <= 256
            && self.sensors.len() <= 256
            && self
                .title
                .as_ref()
                .is_none_or(|s| s.len() <= 128 && !s.contains(char::is_control))
            && self.duration != Some(0)
            && self
                .sensors
                .iter()
                .all(|id| valid_id(id) && !ids.contains(id.as_str()))
            && self
                .bindings
                .iter()
                .all(|(k, v)| valid_id(k) && self.actions.contains_key(v))
            && self.actions.iter().all(|(key, a)| {
                valid_id(key)
                    && a.cue.as_deref().is_none_or(valid_id)
                    && a.requires
                        .iter()
                        .chain(&a.signal)
                        .all(|id| self.sensors.contains(id))
                    && a.material.as_ref().is_none_or(|(id, key)| {
                        state.environment.as_ref().is_some_and(|e| {
                            e.assignments.contains_key(id) && e.palette.contains_key(key)
                        })
                    })
                    && a.move_to.as_ref().is_none_or(|(id, pos)| {
                        ids.contains(id.as_str())
                            && pos.iter().all(|v| (-1000.0..=1000.0).contains(v))
                    })
                    && a.camera.is_none_or(crate::runtime::valid_camera)
            })
    }
}

pub struct World {
    pub history: crate::events::History,
    pub program: Program,
    pub tick: u64,
    pub round: u64,
    pub outcome: Option<Outcome>,
    materials: BTreeMap<String, String>,
    defaults: BTreeMap<String, String>,
    initial: BTreeMap<String, [f32; 3]>,
    positions: BTreeMap<String, [f32; 3]>,
    camera: Camera,
    start: Camera,
    signals: BTreeSet<String>,
    events: Vec<Value>,
    pub cue: Option<(String, u64)>,
}
impl World {
    pub fn new(program: Program, state: &State) -> Self {
        let targets = program
            .actions
            .values()
            .filter_map(|a| a.move_to.as_ref().map(|(id, _)| id))
            .collect::<BTreeSet<_>>();
        let initial = state
            .objects
            .iter()
            .filter(|o| targets.contains(&o.id))
            .map(|o| (o.id.clone(), o.transform.position))
            .collect();
        let defaults = program
            .actions
            .values()
            .filter_map(|a| {
                let (id, _) = a.material.as_ref()?;
                Some((
                    id.clone(),
                    state.environment.as_ref()?.assignments.get(id)?.clone(),
                ))
            })
            .collect();
        Self {
            history: crate::events::History::default(),
            defaults,
            materials: BTreeMap::new(),
            program,
            tick: 0,
            round: 1,
            outcome: None,
            initial,
            positions: BTreeMap::new(),
            camera: state.camera,
            start: state.camera,
            signals: BTreeSet::new(),
            events: vec![],
            cue: None,
        }
    }
    pub(crate) fn intention(&self, id: &str) -> Result<Action, crate::diagnostic::EngineError> {
        use crate::diagnostic::EngineError;
        let action = self
            .program
            .actions
            .get(id)
            .ok_or(EngineError::UnknownAction)?;
        if action
            .requires
            .as_ref()
            .is_some_and(|signal| !self.signals.contains(signal))
        {
            return Err(EngineError::Condition);
        }
        Ok(action.clone())
    }
    pub(crate) fn begin_batch(&mut self) {
        self.events.clear();
        self.cue = None;
    }
    pub(crate) fn apply_intention(&mut self, action: &Action) {
        if let Some((entity, position)) = &action.move_to {
            self.positions.insert(entity.clone(), *position);
        }
        if let Some((entity, key)) = &action.material {
            self.materials.insert(entity.clone(), key.clone());
        }
        if let Some(camera) = action.camera {
            self.camera = camera;
        }
    }
    pub(crate) fn signal(&mut self, signal: &str) -> Option<crate::events::Event> {
        self.signals
            .insert(signal.into())
            .then(|| crate::events::Event::Signal {
                signal: signal.into(),
            })
    }
    // The scheduler calls this after physics. Returned events are published by
    // the caller, keeping one authoritative history in a composed simulation.
    pub(crate) fn finish_tick(
        &mut self,
        action: Option<(&str, &Action)>,
    ) -> Vec<crate::events::Event> {
        use crate::events::Event;
        self.tick += 1;
        let mut events = vec![];
        if let Some((id, action)) = action {
            self.events
                .push(json!({"action":id,"tick":self.tick,"signal":action.signal}));
            if let Some(signal) = &action.signal {
                self.signals.insert(signal.clone());
            }
            self.cue = action.cue.as_ref().map(|id| (id.clone(), self.tick));
            self.outcome = action.outcome;
            events.push(Event::InputAction { action: id.into() });
            if let Some(signal) = &action.signal {
                events.push(Event::Signal {
                    signal: signal.clone(),
                });
            }
            if let Some(cue) = &action.cue {
                events.push(Event::PresentationCue { id: cue.clone() });
            }
        }
        if self.outcome.is_none() && self.program.duration == Some(self.tick) {
            self.outcome = Some(Outcome::Duration);
        }
        if let Some(value) = self.outcome {
            events.push(Event::Outcome { value });
        }
        events
    }
    pub fn advance(&mut self, id: &str, steps: u32) -> Result<u32, crate::diagnostic::EngineError> {
        if !(1..=crate::game::MAX_BATCH).contains(&steps) {
            return Err(crate::diagnostic::EngineError::InvalidSteps);
        }
        let intention = self.intention(id)?;
        self.begin_batch();
        self.apply_intention(&intention);
        let mut applied = 0;
        for tick in 0..steps {
            let events = self.finish_tick((tick == 0).then_some((id, &intention)));
            for event in events {
                self.history.push(self.tick, event);
            }
            applied += 1;
            if self.outcome.is_some() {
                break;
            }
        }
        Ok(applied)
    }
    /// Advances the program clock without any intention.
    pub(crate) fn elapse(&mut self, steps: u32) -> u32 {
        self.begin_batch();
        let mut applied = 0;
        while applied < steps && self.outcome.is_none() {
            for event in self.finish_tick(None) {
                self.history.push(self.tick, event);
            }
            applied += 1;
        }
        applied
    }
    pub fn reset(&mut self) {
        self.history.reset();
        self.tick = 0;
        self.cue = None;
        self.round += 1;
        self.outcome = None;
        self.signals.clear();
        self.events.clear();
        self.positions.clear();
        self.materials.clear();
        self.camera = self.start;
    }
    pub fn present(&self, state: &mut State) {
        state.camera = self.camera;
        if let Some(env) = &mut state.environment {
            for (id, key) in &self.defaults {
                if let Some(dst) = env.assignments.get_mut(id) {
                    dst.clone_from(self.materials.get(id).unwrap_or(key));
                }
            }
        }
        for o in &mut state.objects {
            if let Some(p) = self
                .positions
                .get(&o.id)
                .or_else(|| self.initial.get(&o.id))
            {
                o.transform.position = *p;
            }
        }
    }
    pub fn report(&self, control: &str) -> Value {
        json!({"control":control,"step":self.tick,"round_id":self.round,"outcome":self.outcome,"signals":self.signals,"events":self.events,"materials":self.materials,"positions":self.positions,"camera":self.camera,"audio":self.cue.iter().map(|(id,tick)|json!({"id":id,"tick":tick})).collect::<Vec<_>>()})
    }
}
