use crate::animation::{ClipId, Layer, MAX_CLIP_BLEND, MAX_LAYERS, PlaybackMode};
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
    /// Whole numbers that actions count, with the value each round starts from.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
    /// Objects a round starts without, until an action creates them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub absent: BTreeSet<String>,
    /// Actions the clock fires by itself, in increasing tick order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timeline: Vec<Mark>,
    /// Lines drawn over the scene while their conditions hold.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "crate::runtime::records"
    )]
    pub texts: Vec<crate::text::Text>,
}

pub const MAX_MARKS: usize = 256;
pub const MAX_CAMERA_BLEND: u32 = 3600;
pub const MAX_COUNTERS: usize = 16;
pub const MAX_COUNT: u32 = 1_000_000;
/// One hour of play.
pub const MAX_AFTER: u32 = 216_000;
/// Objects one `remove` or `create` list, or `absent`, may name.
pub const MAX_PRESENCE: usize = 64;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub tick: u64,
    pub action: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    #[serde(default)]
    pub requires: Option<String>,
    #[serde(default)]
    pub signal: Option<String>,
    /// Runs only while the counter holds at least this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<(String, u32)>,
    /// Runs only while the counter holds exactly this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<(String, u32)>,
    /// Runs only while the counter holds less than this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<(String, u32)>,
    /// The action that runs instead when a condition of this one fails.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otherwise: Option<String>,
    /// Runs the named action this many ticks after this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<(u32, String)>,
    /// Drops the pending timer of the named action, before `after` is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel: Option<String>,
    /// Adds to a counter, which stays between 0 and `MAX_COUNT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<(String, i32)>,
    /// Objects taken out of the game: not drawn, not solid, not sensing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
    /// Objects put back as the scene declares them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub create: Vec<String>,
    /// Ends this scene and starts the project's `scene-<name>.json`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(default)]
    pub cue: Option<String>,
    #[serde(default)]
    pub material: Option<(String, String)>,
    #[serde(default)]
    pub move_to: Option<(String, [f32; 3])>,
    /// Pushes a dynamic body once, in newton seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impulse: Option<(String, [f32; 3])>,
    /// Hands the input, and the camera that follows, to another kinematic body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    #[serde(default)]
    pub camera: Option<Camera>,
    #[serde(default)]
    pub outcome: Option<Outcome>,
    /// Ticks to travel to `camera`. Without it the camera cuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_blend: Option<u32>,
    /// A name kept as the player's progress, across rounds and launches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save: Option<String>,
    /// Changes the clip of an animated entity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<Play>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Play {
    pub entity: String,
    pub clip: ClipId,
    #[serde(default, skip_serializing_if = "PlaybackMode::is_default")]
    pub mode: PlaybackMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f32>,
    /// Ticks to reach the new clip. Without it the pose cuts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<u32>,
}

impl Play {
    fn layer(&self, since: u64) -> Layer {
        Layer {
            clip: self.clip.clone(),
            mode: self.mode,
            rate: self.rate.unwrap_or(1.),
            phase: 0,
            since,
            blend: self.blend.unwrap_or(0),
        }
    }

    /// The entity already declares playback and its rig has the clip.
    fn valid(&self, state: &State) -> bool {
        state.playback.contains_key(&self.entity)
            && self.rate.is_none_or(|r| (0.0..=16.0).contains(&r))
            && self.blend.is_none_or(|b| (1..=MAX_CLIP_BLEND).contains(&b))
            && state
                .objects
                .iter()
                .find(|o| o.id == self.entity)
                .and_then(|o| o.mesh.as_ref())
                .and_then(|id| state.meshes.iter().find(|m| &m.id == id))
                .and_then(|m| m.primitive.as_ref()?.rig.as_ref())
                .is_some_and(|rig| rig.clip_index(&self.clip).is_some())
    }
}

/// A clip that would only restart itself.
fn repeats(top: &Layer, next: &Layer) -> bool {
    next.mode != PlaybackMode::Once
        && (&top.clip, top.rate) == (&next.clip, next.rate)
        && top.mode == next.mode
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Success,
    Failure,
    Duration,
}

impl Program {
    pub fn saves(&self) -> BTreeSet<&str> {
        self.actions
            .values()
            .filter_map(|a| a.save.as_deref())
            .collect()
    }
    /// The `otherwise` chain exists and does not loop.
    fn ends(&self, action: &Action) -> bool {
        let mut next = action.otherwise.as_ref();
        for _ in 0..self.actions.len() {
            let Some(id) = next else { return true };
            let Some(action) = self.actions.get(id) else {
                return false;
            };
            next = action.otherwise.as_ref();
        }
        false
    }
    pub fn valid(&self, state: &State) -> bool {
        let ids = state
            .objects
            .iter()
            .map(|o| o.id.as_str())
            .collect::<BTreeSet<_>>();
        self.actions.len() <= 256
            && self.saves().len() <= crate::progress::MAX_NAMES
            && self.bindings.len() <= 256
            && self.sensors.len() <= 256
            && self
                .title
                .as_ref()
                .is_none_or(|s| s.len() <= 128 && !s.contains(char::is_control))
            && self.duration != Some(0)
            && self.counters.len() <= MAX_COUNTERS
            && self.absent.len() <= MAX_PRESENCE
            && self.absent.iter().all(|id| ids.contains(id.as_str()))
            && self
                .counters
                .iter()
                .all(|(id, value)| valid_id(id) && *value <= MAX_COUNT)
            && self.timeline.len() <= MAX_MARKS
            // Increasing ticks also means one mark, and one camera, per tick.
            && self.timeline.first().is_none_or(|m| m.tick > 0)
            && self.timeline.is_sorted_by(|a, b| a.tick < b.tick)
            && self.timeline.iter().all(|m| {
                self.actions.contains_key(&m.action)
                    && self.duration.is_none_or(|end| m.tick <= end)
            })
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
                    && a.save.as_deref().is_none_or(valid_id)
                    && a.scene.as_deref().is_none_or(valid_id)
                    && a.requires
                        .iter()
                        .chain(&a.signal)
                        .all(|id| self.sensors.contains(id))
                    && [&a.at_least, &a.equals, &a.below]
                        .into_iter()
                        .flatten()
                        .all(|(id, value)| self.counters.contains_key(id) && *value <= MAX_COUNT)
                    && self.ends(a)
                    && a.after.as_ref().is_none_or(|(ticks, id)| {
                        (1..=MAX_AFTER).contains(ticks) && self.actions.contains_key(id)
                    })
                    && a.cancel
                        .as_ref()
                        .is_none_or(|id| self.actions.contains_key(id))
                    && a.add.as_ref().is_none_or(|(id, value)| {
                        self.counters.contains_key(id) && value.unsigned_abs() <= MAX_COUNT
                    })
                    && [&a.remove, &a.create].iter().all(|list| {
                        list.len() <= MAX_PRESENCE
                            && list.iter().all(|id| ids.contains(id.as_str()))
                    })
                    && a.create.iter().all(|id| !a.remove.contains(id))
                    && a.material.as_ref().is_none_or(|(id, key)| {
                        state.environment.as_ref().is_some_and(|e| {
                            e.assignments.contains_key(id) && e.palette.contains_key(key)
                        })
                    })
                    && a.move_to.as_ref().is_none_or(|(id, pos)| {
                        ids.contains(id.as_str())
                            && pos.iter().all(|v| (-1000.0..=1000.0).contains(v))
                    })
                    && a.impulse.as_ref().is_none_or(|(id, push)| {
                        state.physics.as_ref().is_some_and(|p| {
                            p.colliders.iter().any(|b| {
                                b.entity == *id && b.kind == crate::physics::Kind::Dynamic
                            })
                        }) && push.iter().all(|v| (-10000.0..=10000.0).contains(v))
                    })
                    && a.control.as_ref().is_none_or(|id| {
                        state.physics.as_ref().is_some_and(|p| {
                            p.colliders.iter().any(|b| {
                                b.entity == *id && b.kind == crate::physics::Kind::Kinematic
                            })
                        })
                    })
                    && a.play.as_ref().is_none_or(|p| p.valid(state))
                    && a.camera.is_none_or(crate::runtime::valid_camera)
                    && a.camera_blend.is_none_or(|ticks| {
                        a.camera.is_some() && (1..=MAX_CAMERA_BLEND).contains(&ticks)
                    })
            })
    }
}

/// A camera move in progress, measured on the program clock.
struct Blend {
    from: Camera,
    to: Camera,
    since: u64,
    ticks: u32,
}

impl Blend {
    fn at(&self, tick: u64) -> Camera {
        let elapsed = tick - self.since;
        if elapsed >= u64::from(self.ticks) {
            return self.to;
        }
        let t = elapsed as f32 / self.ticks as f32;
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Camera {
            position: std::array::from_fn(|i| mix(self.from.position[i], self.to.position[i])),
            target: std::array::from_fn(|i| mix(self.from.target[i], self.to.target[i])),
            fov_y_degrees: mix(self.from.fov_y_degrees, self.to.fov_y_degrees),
        }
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
    blend: Option<Blend>,
    /// Authored playback of the entities an action can change.
    clips: BTreeMap<String, Layer>,
    /// Entities that changed clip in this round, oldest layer first.
    layers: BTreeMap<String, Vec<Layer>>,
    signals: BTreeSet<String>,
    counters: BTreeMap<String, u32>,
    /// Actions waiting to run, with the tick each one is due.
    timers: BTreeMap<String, u64>,
    /// The scene to start next. The host loads it and ends this one.
    pub(crate) next: Option<String>,
    /// Objects out of the game now.
    pub(crate) absent: BTreeSet<String>,
    /// Progress: it outlives a reset.
    pub saved: BTreeSet<String>,
    events: Vec<Value>,
    /// Pushes asked for this tick, which only the physics can apply.
    pub(crate) impulses: Vec<(String, [f32; 3])>,
    /// The actor asked for this tick, also for the physics.
    pub(crate) control: Option<String>,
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
        let clips = program
            .actions
            .values()
            .filter_map(|a| {
                let id = &a.play.as_ref()?.entity;
                let base = state.playback.get(id)?;
                let layer = Layer {
                    clip: base.clip.clone(),
                    mode: base.mode,
                    rate: base.rate,
                    phase: base.phase_ticks,
                    since: 0,
                    blend: 0,
                };
                Some((id.clone(), layer))
            })
            .collect();
        Self {
            next: None,
            counters: program.counters.clone(),
            absent: program.absent.clone(),
            timers: BTreeMap::new(),
            clips,
            layers: BTreeMap::new(),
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
            blend: None,
            signals: BTreeSet::new(),
            saved: BTreeSet::new(),
            events: vec![],
            impulses: vec![],
            control: None,
            cue: None,
        }
    }
    /// Every condition the action declares holds now.
    fn holds(&self, action: &Action) -> bool {
        let counter = |c: &Option<(String, u32)>, test: fn(u32, u32) -> bool| {
            c.as_ref()
                .is_none_or(|(id, value)| self.counters.get(id).is_some_and(|c| test(*c, *value)))
        };
        action
            .requires
            .as_ref()
            .is_none_or(|signal| self.signals.contains(signal))
            && counter(&action.at_least, |c, v| c >= v)
            && counter(&action.equals, |c, v| c == v)
            && counter(&action.below, |c, v| c < v)
    }
    /// The action that runs when `id` is asked for, with its name: itself, or
    /// the first of its `otherwise` chain whose conditions hold.
    pub(crate) fn intention(
        &self,
        id: &str,
    ) -> Result<(String, Action), crate::diagnostic::EngineError> {
        use crate::diagnostic::EngineError;
        let mut name = id;
        let action = loop {
            let action = self
                .program
                .actions
                .get(name)
                .ok_or(EngineError::UnknownAction)?;
            if self.holds(action) {
                break action;
            }
            name = action.otherwise.as_deref().ok_or(EngineError::Condition)?;
        };
        if let Some(play) = &action.play
            && self.layers.get(&play.entity).is_some_and(|stack| {
                stack.len() >= MAX_LAYERS
                    && stack
                        .last()
                        .is_some_and(|top| !repeats(top, &play.layer(0)))
            })
        {
            return Err(EngineError::Transition);
        }
        Ok((name.into(), action.clone()))
    }
    pub(crate) fn begin_batch(&mut self) {
        self.events.clear();
        self.cue = None;
    }
    pub(crate) fn apply_intention(&mut self, action: &Action) {
        self.apply(action, self.tick + 1);
    }
    /// Applies the presentation of an action taking effect on tick `at`.
    fn apply(&mut self, action: &Action, at: u64) {
        if let Some((entity, position)) = &action.move_to {
            self.positions.insert(entity.clone(), *position);
        }
        if let Some((entity, key)) = &action.material {
            self.materials.insert(entity.clone(), key.clone());
        }
        if let Some(play) = &action.play
            && let Some(base) = self.clips.get(&play.entity)
        {
            let next = play.layer(at);
            let stack = self.layers.get(&play.entity);
            let top = stack.and_then(|s| s.last()).unwrap_or(base);
            if !repeats(top, &next) {
                let stack = self
                    .layers
                    .entry(play.entity.clone())
                    .or_insert_with(|| vec![base.clone()]);
                // Two changes on one tick: the later one wins. Neither has
                // been shown yet, so nothing jumps.
                if stack.len() > 1 && stack.last().is_some_and(|top| top.since == at) {
                    stack.pop();
                }
                stack.push(next);
            }
        }
        if let Some(to) = action.camera {
            match action.camera_blend {
                // Starting from the shown pose never jumps, even mid-move.
                Some(ticks) => {
                    self.blend = Some(Blend {
                        from: self.camera,
                        to,
                        since: at,
                        ticks,
                    })
                }
                None => {
                    self.blend = None;
                    self.camera = to;
                }
            }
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
        action: Option<(&str, &(String, Action))>,
        triggered: &[String],
    ) -> Vec<crate::events::Event> {
        use crate::events::Event;
        self.tick += 1;
        let mut events = vec![];
        if let Some((pressed, (id, action))) = action {
            events.push(Event::InputAction {
                action: pressed.into(),
            });
            self.publish(id, action, &mut events);
        }
        // What touched a sensor, in the order physics reported it.
        for id in triggered {
            if let Ok((id, action)) = self.intention(id) {
                self.apply(&action, self.tick);
                events.push(Event::TriggerAction { action: id.clone() });
                self.publish(&id, &action, &mut events);
            }
        }
        // Timers due now, in name order. One restarted by an earlier one waits.
        let due: Vec<_> = self
            .timers
            .iter()
            .filter(|(_, at)| **at == self.tick)
            .map(|(id, _)| id.clone())
            .collect();
        for id in due {
            if self.timers.get(&id) != Some(&self.tick) {
                continue;
            }
            self.timers.remove(&id);
            if let Ok((id, action)) = self.intention(&id) {
                self.apply(&action, self.tick);
                events.push(Event::TimerAction { action: id.clone() });
                self.publish(&id, &action, &mut events);
            }
        }
        // Marks follow the input of the same tick, so the script has the last word.
        if let Ok(index) = self
            .program
            .timeline
            .binary_search_by_key(&self.tick, |m| m.tick)
        {
            let id = self.program.timeline[index].action.clone();
            // An unmet condition skips the mark, as it blocks a key press.
            if let Ok((id, action)) = self.intention(&id) {
                self.apply(&action, self.tick);
                events.push(Event::TimelineAction { action: id.clone() });
                self.publish(&id, &action, &mut events);
            }
        }
        // A layer at full weight hides everything under it.
        for stack in self.layers.values_mut() {
            if let Some(full) = stack
                .iter()
                .rposition(|l| l.since <= self.tick && self.tick - l.since >= u64::from(l.blend))
            {
                stack.drain(..full);
            }
        }
        // A pose the renderer cannot frame, such as straight above the target,
        // keeps the previous one.
        if let Some(blend) = &self.blend {
            let pose = blend.at(self.tick);
            if crate::runtime::valid_camera(pose) {
                self.camera = pose;
            }
            if self.tick >= blend.since + u64::from(blend.ticks) {
                self.blend = None;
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
    fn publish(&mut self, id: &str, action: &Action, events: &mut Vec<crate::events::Event>) {
        use crate::events::Event;
        self.events
            .push(json!({"action":id,"tick":self.tick,"signal":action.signal}));
        if let Some(id) = &action.cancel {
            self.timers.remove(id);
        }
        // Asking again restarts the wait.
        if let Some((ticks, next)) = &action.after {
            self.timers
                .insert(next.clone(), self.tick + u64::from(*ticks));
        }
        if let Some(signal) = &action.signal {
            self.signals.insert(signal.clone());
            events.push(Event::Signal {
                signal: signal.clone(),
            });
        }
        for id in &action.remove {
            self.absent.insert(id.clone());
        }
        for id in &action.create {
            self.absent.remove(id);
        }
        self.impulses.extend(action.impulse.clone());
        if action.control.is_some() {
            self.control.clone_from(&action.control);
        }
        if let Some((counter, value)) = &action.add
            && let Some(count) = self.counters.get_mut(counter)
        {
            *count = count.saturating_add_signed(*value).min(MAX_COUNT);
        }
        if let Some(cue) = &action.cue {
            self.cue = Some((cue.clone(), self.tick));
            events.push(Event::PresentationCue { id: cue.clone() });
        }
        if action.scene.is_some() {
            self.next.clone_from(&action.scene);
        }
        if let Some(name) = &action.save {
            self.saved.insert(name.clone());
        }
        if action.outcome.is_some() {
            self.outcome = action.outcome;
        }
    }
    pub fn advance(&mut self, id: &str, steps: u32) -> Result<u32, crate::diagnostic::EngineError> {
        if !(1..=crate::game::MAX_BATCH).contains(&steps) {
            return Err(crate::diagnostic::EngineError::InvalidSteps);
        }
        let intention = self.intention(id)?;
        self.begin_batch();
        self.apply_intention(&intention.1);
        let mut applied = 0;
        for tick in 0..steps {
            let events = self.finish_tick((tick == 0).then_some((id, &intention)), &[]);
            for event in events {
                self.history.push(self.tick, event);
            }
            applied += 1;
            if self.finished() {
                break;
            }
        }
        Ok(applied)
    }
    /// Advances the program clock without any intention.
    pub(crate) fn elapse(&mut self, steps: u32) -> u32 {
        self.begin_batch();
        let mut applied = 0;
        while applied < steps && !self.finished() {
            for event in self.finish_tick(None, &[]) {
                self.history.push(self.tick, event);
            }
            applied += 1;
        }
        applied
    }
    /// Nothing else happens in this round.
    pub(crate) fn finished(&self) -> bool {
        self.outcome.is_some() || self.next.is_some()
    }
    pub fn reset(&mut self) {
        self.history.reset();
        self.tick = 0;
        self.cue = None;
        self.round += 1;
        self.outcome = None;
        self.next = None;
        self.signals.clear();
        self.timers.clear();
        self.counters.clone_from(&self.program.counters);
        self.absent.clone_from(&self.program.absent);
        self.events.clear();
        self.positions.clear();
        self.materials.clear();
        self.camera = self.start;
        self.blend = None;
        self.layers.clear();
    }
    fn shows(&self, line: &crate::text::Text) -> bool {
        line.outcome == self.outcome
            && line.from <= self.tick
            && line.until.is_none_or(|end| self.tick < end)
            && line.saved.as_ref().is_none_or(|s| self.saved.contains(s))
            && line
                .signal
                .as_ref()
                .is_none_or(|s| self.signals.contains(s))
    }
    /// `{name}` in a line shows the value of that counter.
    fn filled(&self, line: &crate::text::Text) -> crate::text::Text {
        let mut line = line.clone();
        if line.text.contains('{') {
            for (name, value) in &self.counters {
                line.text = line
                    .text
                    .replace(&format!("{{{name}}}"), &value.to_string());
            }
            line.text = line.text.chars().take(crate::text::MAX_CHARS).collect();
        }
        line
    }
    pub fn present(&self, state: &mut State) {
        state.camera = self.camera;
        state.layers.clone_from(&self.layers);
        state.hidden.clone_from(&self.absent);
        state.shown = self
            .program
            .texts
            .iter()
            .filter(|line| self.shows(line))
            .map(|line| self.filled(line))
            .collect();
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
        let mut report = json!({"control":control,"step":self.tick,"round_id":self.round,"outcome":self.outcome,"signals":self.signals,"saved":self.saved,"events":self.events,"materials":self.materials,"positions":self.positions,"camera":self.camera,"audio":self.cue.iter().map(|(id,tick)|json!({"id":id,"tick":tick})).collect::<Vec<_>>()});
        // Only projects that count gain the key.
        if !self.counters.is_empty() {
            report["counters"] = json!(self.counters);
        }
        if !self.timers.is_empty() {
            report["timers"] = self
                .timers
                .iter()
                .map(|(id, at)| (id.clone(), json!(at.saturating_sub(self.tick))))
                .collect::<serde_json::Map<_, _>>()
                .into();
        }
        if !self.absent.is_empty() {
            report["absent"] = json!(self.absent);
        }
        // Only projects that change clips gain the key.
        if !self.clips.is_empty() {
            report["clips"] = self
                .layers
                .iter()
                .map(|(id, stack)| {
                    let layers: Vec<_> = stack
                        .iter()
                        .map(|l| json!({"clip":l.clip,"mode":l.mode,"since":l.since,"blend":l.blend}))
                        .collect();
                    (id.clone(), json!(layers))
                })
                .collect::<serde_json::Map<_, _>>()
                .into();
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        let mut doc: serde_json::Value =
            serde_json::from_str(include_str!("../examples/projects/systems/scene-room.json"))
                .unwrap();
        let mut state: State = serde_json::from_value(doc["state"].take()).unwrap();
        state.camera = camera(0.);
        state
    }

    fn camera(x: f32) -> Camera {
        Camera {
            position: [x, 2., 8.],
            target: [x, 0., 0.],
            fov_y_degrees: 40. + x,
        }
    }

    fn program(marks: &[(u64, &str)]) -> Program {
        serde_json::from_value(json!({
            "duration": 100,
            "sensors": ["open"],
            "actions": {
                "wait": {},
                "travel": {"camera": camera(16.), "camera_blend": 8},
                "back": {"camera": camera(0.), "camera_blend": 4},
                "cut": {"camera": camera(-4.), "cue": "click"},
                "locked": {"requires": "open", "camera": camera(3.)},
                "open": {"signal": "open"},
            },
            "timeline": marks.iter()
                .map(|(tick, action)| json!({"tick": tick, "action": action}))
                .collect::<Vec<_>>(),
        }))
        .unwrap()
    }

    fn x(world: &World) -> f32 {
        world.camera.position[0]
    }

    #[test]
    fn marks_fire_and_the_camera_travels_on_the_clock() {
        let state = state();
        let program = program(&[(10, "travel"), (14, "back"), (30, "locked"), (40, "cut")]);
        assert!(program.valid(&state));
        let mut world = World::new(program.clone(), &state);
        let mut seen = vec![];
        for _ in 0..50 {
            world.elapse(1);
            seen.push(x(&world));
        }
        // Tick t is index t - 1. The mark tick still shows the old pose.
        assert_eq!(
            &seen[8..14],
            [0., 0., 2., 4., 6., 6.],
            "half way, then turned back"
        );
        assert_eq!(&seen[14..18], [4.5, 3., 1.5, 0.]);
        assert_eq!(seen[29], 0., "a blocked mark is skipped");
        assert_eq!(&seen[38..40], [0., -4.], "without a blend the camera cuts");
        let page = world.history.read(None, 128).unwrap();
        let fired: Vec<_> = page["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "timeline_action")
            .map(|e| (e["tick"].as_u64().unwrap(), e["payload"]["action"].clone()))
            .collect();
        assert_eq!(
            fired,
            [
                (10, json!("travel")),
                (14, json!("back")),
                (40, json!("cut"))
            ]
        );

        // Batch size changes neither the poses nor the history.
        let mut batched = World::new(program, &state);
        batched.elapse(50);
        assert_eq!(batched.camera.position, world.camera.position);
        assert_eq!(batched.history, world.history);
        world.reset();
        assert_eq!(x(&world), 0.);
        world.elapse(12);
        assert_eq!(x(&world), 4.);
    }

    #[test]
    fn a_key_uses_the_same_blend_and_the_mark_of_the_tick_wins() {
        let state = state();
        let mut world = World::new(program(&[(3, "cut")]), &state);
        world.advance("travel", 2).unwrap();
        assert_eq!(x(&world), 2., "arrives at the pressed tick plus the blend");
        world.advance("travel", 1).unwrap();
        assert_eq!(x(&world), -4.);
        assert_eq!(world.cue, Some(("click".into(), 3)));
    }

    #[test]
    fn a_pose_above_the_target_is_not_shown() {
        let mut state = state();
        state.camera.position = [0., 2., -8.];
        let mut world = World::new(program(&[(1, "travel")]), &state);
        world.program.actions.get_mut("travel").unwrap().camera = Some(camera(0.));
        world.elapse(4);
        let before = world.camera.position;
        world.elapse(1);
        assert_eq!(world.camera.position, before);
        world.elapse(4);
        assert_eq!(world.camera.position, camera(0.).position);
    }

    #[test]
    fn texts_follow_the_clock_signals_and_outcome() {
        let state = state();
        let mut program = program(&[(4, "open")]);
        program.texts = serde_json::from_value(json!([
            {"text":"intro","position":[0.5,0.5],"until":3},
            {"text":"late","position":[0.5,0.5],"from":3},
            {"text":"near","position":[0.5,0.5],"signal":"open"},
            {"text":"won","position":[0.5,0.5],"outcome":"success"},
            {"text":"timeout","position":[0.5,0.5],"outcome":"duration"},
        ]))
        .unwrap();
        let mut world = World::new(program, &state);
        let shown = |world: &World| {
            let mut presented = state.clone();
            world.present(&mut presented);
            presented
                .shown
                .iter()
                .map(|line| line.text.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(shown(&world), ["intro"]);
        world.elapse(3);
        assert_eq!(shown(&world), ["late"]);
        world.elapse(1);
        assert_eq!(shown(&world), ["late", "near"]);
        world.elapse(100);
        assert_eq!(shown(&world), ["timeout"]);
        world.reset();
        assert_eq!(shown(&world), ["intro"]);
    }

    #[test]
    fn invalid_schedules_are_rejected() {
        let state = state();
        for marks in [
            &[(101, "cut")][..],
            &[(0, "cut")],
            &[(5, "missing")],
            &[(5, "cut"), (5, "travel")],
            &[(6, "cut"), (5, "travel")],
        ] {
            assert!(!program(marks).valid(&state), "{marks:?}");
        }
        assert!(program(&[(100, "cut")]).valid(&state));
        for (action, camera, blend) in [
            ("wait", None, 5),
            ("cut", Some(camera(1.)), 0),
            ("cut", Some(camera(1.)), MAX_CAMERA_BLEND + 1),
        ] {
            let mut program = program(&[]);
            let entry = program.actions.get_mut(action).unwrap();
            entry.camera = camera;
            entry.camera_blend = Some(blend);
            assert!(!program.valid(&state), "{action} {blend}");
        }
    }

    #[test]
    fn a_condition_needs_the_count_and_reset_clears_it() {
        let state = state();
        let program: Program = serde_json::from_value(json!({
            "counters": {"keys": 0},
            "actions": {
                "take": {"add": ["keys", 1]},
                "drop": {"add": ["keys", -5]},
                "door": {"at_least": ["keys", 3], "outcome": "success"},
            },
            "texts": [{"text": "Keys {keys}/3 {none}", "position": [0.5, 0.5]}],
        }))
        .unwrap();
        assert!(program.valid(&state));
        let mut world = World::new(program.clone(), &state);
        world.advance("take", 1).unwrap();
        world.advance("take", 1).unwrap();
        assert!(matches!(
            world.advance("door", 1),
            Err(crate::diagnostic::EngineError::Condition)
        ));
        world.advance("drop", 1).unwrap();
        assert_eq!(world.report("x")["counters"]["keys"], 0, "never below zero");
        for _ in 0..3 {
            world.advance("take", 1).unwrap();
        }
        let mut shown = state.clone();
        world.present(&mut shown);
        assert_eq!(shown.shown[0].text, "Keys 3/3 {none}");
        world.advance("door", 1).unwrap();
        assert_eq!(world.outcome, Some(Outcome::Success));
        world.reset();
        assert_eq!(world.report("x")["counters"]["keys"], 0);
        assert!(world.advance("door", 1).is_err());

        let mut bad = program;
        bad.actions.get_mut("take").unwrap().add = Some(("coins".into(), 1));
        assert!(!bad.valid(&state));
    }

    #[test]
    fn removed_objects_are_hidden_until_created_or_reset() {
        let state = state();
        let (a, b) = (state.objects[0].id.clone(), state.objects[1].id.clone());
        let program: Program = serde_json::from_value(json!({
            "absent": [b],
            "actions": {"swap": {"remove": [a], "create": [b]}},
        }))
        .unwrap();
        assert!(program.valid(&state));
        let mut world = World::new(program.clone(), &state);
        let hidden = |world: &World| {
            let mut shown = state.clone();
            world.present(&mut shown);
            shown.hidden.into_iter().collect::<Vec<_>>()
        };
        assert_eq!(hidden(&world), std::slice::from_ref(&b));
        world.advance("swap", 1).unwrap();
        assert_eq!(hidden(&world), std::slice::from_ref(&a));
        world.reset();
        assert_eq!(hidden(&world), std::slice::from_ref(&b));
        for (remove, create) in [(vec!["none".into()], vec![]), (vec![a.clone()], vec![a])] {
            let mut bad = program.clone();
            let swap = bad.actions.get_mut("swap").unwrap();
            (swap.remove, swap.create) = (remove, create);
            assert!(!bad.valid(&state));
        }
    }

    fn clips_state() -> State {
        let project: serde_json::Value = serde_json::from_str(include_str!(
            "../examples/projects/transitions/scene-room.json"
        ))
        .unwrap();
        serde_json::from_value(project["state"].clone()).unwrap()
    }

    #[test]
    fn a_clip_change_mixes_on_the_clock_and_never_jumps() {
        let mut state = clips_state();
        // The rig lives in the worker; validation is covered by the session test.
        let mut program = *state.program.take().unwrap();
        program.timeline =
            serde_json::from_value(json!([{"tick": 100, "action": "rest"}])).unwrap();
        let mut world = World::new(program, &state);
        let stack = |world: &World| {
            let mut presented = state.clone();
            world.present(&mut presented);
            presented.layers.get("left").map_or(vec![], |stack| {
                stack
                    .iter()
                    .map(|l| (l.since, l.weight(world.tick)))
                    .collect()
            })
        };
        world.elapse(10);
        assert!(stack(&world).is_empty(), "authored playback is untouched");
        world.advance("reach", 30).unwrap();
        assert_eq!(stack(&world), [(0, 1.), (11, 29. / 60.)]);
        // Pressing the same clip again does not restart it.
        world.advance("reach", 1).unwrap();
        assert_eq!(stack(&world).len(), 2);
        // A change during a change starts at weight zero on top of the mix.
        world.advance("turn", 1).unwrap();
        assert_eq!(stack(&world).last(), Some(&(42, 0.)));
        assert_eq!(stack(&world).len(), 3);
        world.advance("reach", 1).unwrap();
        assert_eq!(stack(&world).len(), MAX_LAYERS);
        let error = world.advance("turn", 1).unwrap_err();
        assert!(matches!(error, crate::diagnostic::EngineError::Transition));
        // Finished transitions drop what they cover, and the mark applies.
        world.elapse(120);
        assert_eq!(stack(&world), [(100, 1.)]);
        assert_eq!(world.report("commanded")["clips"]["left"][0]["since"], 100);

        let mut batched = World::new(world.program.clone(), &state);
        batched.elapse(10);
        batched.advance("reach", 30).unwrap();
        let mut single = World::new(world.program.clone(), &state);
        single.elapse(10);
        single.advance("reach", 1).unwrap();
        single.elapse(29);
        assert_eq!(batched.report("x")["clips"], single.report("x")["clips"]);

        world.reset();
        assert!(stack(&world).is_empty());
    }
}
