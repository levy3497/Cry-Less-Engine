//! Minimal fixed schedule: intentions, collision, declarative signals, events.
use crate::{
    actions,
    events::Event,
    game::Direction,
    physics,
    runtime::State,
    scene::{Result, error},
};

pub struct Systems {
    pub physics: physics::World,
    pub program: Option<actions::World>,
    triggers: Vec<physics::Trigger>,
    contacts: Vec<physics::Record>,
    dropped: usize,
}
impl Systems {
    pub fn new(state: &State, config: &physics::Config) -> Result<Self> {
        let mut systems = Self {
            physics: physics::World::new(state, config)?,
            program: state
                .program
                .as_ref()
                .map(|p| actions::World::new(*p.clone(), state)),
            triggers: config.triggers.clone(),
            contacts: vec![],
            dropped: 0,
        };
        systems.sync_presence();
        Ok(systems)
    }
    fn sync_presence(&mut self) {
        if let Some(program) = &self.program {
            self.physics.set_absent(&program.absent);
        }
    }
    pub fn finished(&self) -> bool {
        self.program.as_ref().is_some_and(|w| w.outcome.is_some())
    }
    pub fn advance(
        &mut self,
        direction: Direction,
        steps: u32,
        action: Option<&str>,
    ) -> Result<u32> {
        if !(1..=crate::game::MAX_BATCH).contains(&steps) {
            return Err(error("invalid_steps", "Invalid batch", "Use 1..120 ticks"));
        }
        if self.finished() {
            return Err(error("game_finished", "Terminal state", "Reset the round"));
        }
        // No mutation, history publication or batch clearing before validation.
        let intention = action
            .map(|id| {
                self.program
                    .as_ref()
                    .ok_or(crate::diagnostic::EngineError::UnknownAction)?
                    .intention(id)
            })
            .transpose()?;
        self.contacts.clear();
        self.dropped = 0;
        if let Some(program) = &mut self.program {
            program.begin_batch();
            if let Some(intention) = &intention {
                program.apply_intention(intention);
            }
        }
        let mut applied = 0;
        for tick in 0..steps {
            let edge = if tick == 0 {
                action.zip(intention.as_ref())
            } else {
                None
            };
            if let Some((id, _)) = edge {
                self.physics.history.push(
                    self.physics.tick() + 1,
                    Event::InputAction { action: id.into() },
                );
            }
            self.sync_presence();
            self.physics.advance(direction, 1)?;
            let mut triggered = vec![];
            for contact in &self.physics.contacts {
                if let physics::Record::SensorEnter { other, .. } = contact {
                    for trigger in self.triggers.iter().filter(|t| t.sensor == *other) {
                        if let Some(event) = trigger
                            .signal
                            .as_ref()
                            .and_then(|s| self.program.as_mut()?.signal(s))
                        {
                            self.physics.history.push(self.physics.tick(), event);
                        }
                        triggered.extend(trigger.action.clone());
                    }
                }
                if self.contacts.len() < 128 {
                    self.contacts.push(contact.clone());
                } else {
                    self.dropped += 1;
                }
            }
            if let Some(program) = &mut self.program {
                for event in program.finish_tick(edge, &triggered) {
                    if !matches!(event, Event::InputAction { .. }) {
                        self.physics.history.push(self.physics.tick(), event);
                    }
                }
            }
            applied += 1;
            if self.finished() {
                break;
            }
        }
        Ok(applied)
    }
    pub fn reset(&mut self) {
        self.physics.reset();
        if let Some(program) = &mut self.program {
            program.reset();
        }
        self.sync_presence();
        self.contacts.clear();
        self.dropped = 0;
    }
    pub fn present(&self, state: &mut State) {
        if let Some(program) = &self.program {
            program.present(state);
        }
        self.physics.present(state);
    }
    pub fn report(&self, control: &str) -> serde_json::Value {
        let mut report = self.physics.report(control);
        report["events"] = serde_json::json!(self.contacts);
        report["events_dropped"] = serde_json::json!(self.dropped);
        if let Some(program) = &self.program {
            if program.outcome.is_some() {
                report["status"] = serde_json::json!("finished");
            }
            let mut actions = program.report(control);
            report["action_events"] = actions.as_object_mut().unwrap().remove("events").unwrap();
            for (key, value) in actions.as_object().unwrap() {
                report[key] = value.clone();
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let mut doc: serde_json::Value = serde_json::from_str(include_str!(
            "../../examples/projects/systems/scene-room.json"
        ))
        .unwrap();
        serde_json::from_value(doc["state"].take()).unwrap()
    }
    #[test]
    fn transform_ownership_and_trigger_references_are_validated() {
        let mut state = state();
        assert!(Systems::new(&state, state.physics.as_ref().unwrap()).is_ok());
        state
            .program
            .as_mut()
            .unwrap()
            .actions
            .get_mut("interact")
            .unwrap()
            .move_to = Some(("actor".into(), [0.; 3]));
        assert!(Systems::new(&state, state.physics.as_ref().unwrap()).is_err());
        state
            .program
            .as_mut()
            .unwrap()
            .actions
            .get_mut("interact")
            .unwrap()
            .move_to = None;
        state.physics.as_mut().unwrap().triggers[0].signal = Some("undefined".into());
        assert!(Systems::new(&state, state.physics.as_ref().unwrap()).is_err());
    }
    /// A corridor along +X: three keys, then the door.
    fn corridor() -> State {
        let block = |id: &str, x: f32| serde_json::json!({"id":id,"transform":{"position":[x,0,0],"scale":[0.1,0.1,0.1]}});
        let body = |id: &str, kind: &str, half: f32| serde_json::json!({"entity":id,"kind":kind,"shape":{"type":"box","half_extents_m":[half,half*30.,half]}});
        serde_json::from_value(serde_json::json!({
            "id":"main",
            "camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
            "objects":[block("actor",0.),block("k1",1.),block("k2",2.),block("k3",3.),block("door",4.)],
            "physics":{"actor":"actor","speed_m_s":3,
                "colliders":[body("actor","kinematic",1.),body("k1","sensor",1.),body("k2","sensor",1.),body("k3","sensor",1.),body("door","sensor",1.)],
                "triggers":[{"sensor":"k1","action":"take"},{"sensor":"k2","action":"take"},{"sensor":"k3","action":"take"},{"sensor":"door","action":"open"}]},
            "program":{"counters":{"keys":0},"actions":{
                "take":{"add":["keys",1]},
                "open":{"at_least":["keys",3],"outcome":"success"}}}
        }))
        .unwrap()
    }
    fn walk(state: &State) -> Systems {
        let mut world = Systems::new(state, state.physics.as_ref().unwrap()).unwrap();
        world.advance(Direction::D, 120, None).unwrap();
        world
    }

    #[test]
    fn the_door_opens_only_with_three_keys_and_replays() {
        let mut state = corridor();
        let mut world = walk(&state);
        assert_eq!(world.report("x")["outcome"], "success");
        assert_eq!(world.report("x")["counters"]["keys"], 3);
        assert_eq!(walk(&state).physics.history, world.physics.history);
        world.reset();
        assert_eq!(world.report("x")["counters"]["keys"], 0);
        world.advance(Direction::D, 120, None).unwrap();
        assert_eq!(world.report("x")["outcome"], "success");

        state.physics.as_mut().unwrap().triggers.remove(2);
        let world = walk(&state);
        assert_eq!(world.report("x")["counters"]["keys"], 2);
        assert!(world.report("x")["outcome"].is_null());

        for bad in [
            (None, None),
            (Some("take"), Some("s")),
            (Some("missing"), None),
        ] {
            let mut state = corridor();
            let trigger = &mut state.physics.as_mut().unwrap().triggers[0];
            trigger.action = bad.0.map(Into::into);
            trigger.signal = bad.1.map(Into::into);
            assert!(Systems::new(&state, state.physics.as_ref().unwrap()).is_err());
        }
    }

    #[test]
    fn a_removed_wall_lets_the_actor_pass_and_returns_on_reset() {
        for crate_kind in ["static", "dynamic"] {
            let mut state = corridor();
            let physics = state.physics.as_mut().unwrap();
            physics.triggers = vec![
                serde_json::from_value(serde_json::json!({"sensor":"k1","action":"take"})).unwrap(),
            ];
            physics.colliders[4] = serde_json::from_value(serde_json::json!({
                "entity":"door","kind":"static","shape":{"type":"box","half_extents_m":[1,30,30]}}))
            .unwrap();
            // A far body makes the world run the solver.
            physics.colliders[3] = serde_json::from_value(serde_json::json!({
                "entity":"k3","kind":crate_kind,"shape":{"type":"box","half_extents_m":[1,1,1]},
                "offset_m":[0,0,50]}))
            .unwrap();
            let program = state.program.as_mut().unwrap();
            program.actions.get_mut("take").unwrap().remove = vec!["k1".into(), "door".into()];
            let mut world = walk(&state);
            assert!(
                world.physics.position()[0] > 4.5,
                "{crate_kind}: {:?}",
                world.physics.position()
            );
            let entered =
                |w: &Systems| w.program.as_ref().unwrap().report("x")["counters"]["keys"].clone();
            assert_eq!(entered(&world), 1);
            world.reset();
            assert_eq!(world.report("x")["absent"], serde_json::Value::Null);
            world.advance(Direction::D, 120, None).unwrap();
            assert_eq!(entered(&world), 1, "{crate_kind}: the key is back");

            // Without the removal the wall stops the actor.
            let program = state.program.as_mut().unwrap();
            program.actions.get_mut("take").unwrap().remove.clear();
            assert!(walk(&state).physics.position()[0] < 4., "{crate_kind}");
            // And a created wall stops it again.
            let program = state.program.as_mut().unwrap();
            program.absent = ["door".to_string()].into();
            program.actions.get_mut("take").unwrap().create = vec!["door".into()];
            assert!(walk(&state).physics.position()[0] < 4., "{crate_kind}");
        }
    }

    #[test]
    fn invalid_action_steps_do_not_apply_visual_intention() {
        let state = state();
        let mut world = actions::World::new(*state.program.clone().unwrap(), &state);
        let before = world.report("commanded");
        assert!(world.advance("wait", 0).is_err());
        assert_eq!(world.report("commanded"), before);
        assert!(
            world.history.read(None, 1).unwrap()["events"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
