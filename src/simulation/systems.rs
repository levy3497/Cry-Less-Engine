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
        Ok(Self {
            physics: physics::World::new(state, config)?,
            program: state
                .program
                .as_ref()
                .map(|p| actions::World::new(*p.clone(), state)),
            triggers: config.triggers.clone(),
            contacts: vec![],
            dropped: 0,
        })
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
            self.physics.advance(direction, 1)?;
            for contact in &self.physics.contacts {
                if let physics::Record::SensorEnter { other, .. } = contact {
                    for trigger in self.triggers.iter().filter(|t| t.sensor == *other) {
                        if let Some(event) = self
                            .program
                            .as_mut()
                            .and_then(|p| p.signal(&trigger.signal))
                        {
                            self.physics.history.push(self.physics.tick(), event);
                        }
                    }
                }
                if self.contacts.len() < 128 {
                    self.contacts.push(contact.clone());
                } else {
                    self.dropped += 1;
                }
            }
            if let Some(program) = &mut self.program {
                for event in program.finish_tick(edge) {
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
        state.physics.as_mut().unwrap().triggers[0].signal = "undefined".into();
        assert!(Systems::new(&state, state.physics.as_ref().unwrap()).is_err());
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
