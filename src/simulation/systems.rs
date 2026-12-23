//! Minimal fixed schedule: intentions, collision, declarative signals, events.
use crate::{
    actions,
    events::Event,
    game::Direction,
    physics,
    runtime::{Camera, State},
    scene::{Result, error},
};

pub struct Systems {
    pub physics: physics::World,
    pub program: Option<actions::World>,
    triggers: Vec<physics::Trigger>,
    /// The authored camera and where the actor started, when one follows.
    follow: Option<(Camera, [f32; 3])>,
    contacts: Vec<physics::Record>,
    dropped: usize,
}
impl Systems {
    pub fn new(state: &State, config: &physics::Config) -> Result<Self> {
        let physics = physics::World::new(state, config)?;
        let follow = config
            .camera_follow
            .then(|| (state.camera, physics.position()));
        let mut systems = Self {
            physics,
            follow,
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
        self.program.as_ref().is_some_and(|w| w.finished())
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
                program.apply_intention(&intention.1);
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
                let touch = match contact {
                    physics::Record::SensorEnter { entity, other, .. } => {
                        Some((entity, other, true))
                    }
                    physics::Record::SensorExit { entity, other, .. } => {
                        Some((entity, other, false))
                    }
                    _ => None,
                };
                if let Some((entity, other, entered)) = touch {
                    let actor = self.physics.actor().to_string();
                    for trigger in self
                        .triggers
                        .iter()
                        .filter(|t| t.sensor == *other && t.fired_by(entity, &actor))
                    {
                        if !entered {
                            triggered.extend(trigger.exit.clone());
                            continue;
                        }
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
                if let Some(id) = program.control.take() {
                    self.physics.control(&id);
                }
                // The next solver step moves what was pushed.
                for (id, push) in program.impulses.drain(..) {
                    self.physics.impulse(&id, push);
                }
            }
            applied += 1;
            if self.finished() {
                break;
            }
        }
        // Queries between batches see what the last tick removed or created.
        self.sync_presence();
        Ok(applied)
    }
    /// Whether the scene lets the actor jump; the next tick tries to.
    pub fn jump(&mut self) -> bool {
        self.physics.request_jump();
        self.physics.can_jump()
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
        if let Some((authored, start)) = self.follow {
            // A program sets its camera above; without one, the state still
            // holds the last followed pose, so shift the authored one.
            let base = if self.program.is_some() {
                state.camera
            } else {
                authored
            };
            let now = self.physics.position();
            let shift = |v: [f32; 3]| std::array::from_fn(|i| v[i] + now[i] - start[i]);
            let moved = Camera {
                position: shift(base.position),
                target: shift(base.target),
                ..base
            };
            // Past the camera bounds it stays at the last pose.
            if crate::runtime::valid_camera(moved) {
                state.camera = moved;
            }
        }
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
    fn an_action_hands_the_input_to_another_actor() {
        let state: State = serde_json::from_value(serde_json::json!({
            "id":"two","camera":{"position":[0,5,9],"target":[0,0,0],"fov_y_degrees":50},"meshes":[],
            "objects":[{"id":"a","transform":{"position":[0,0,0]}},
                {"id":"b","transform":{"position":[0,0,3]}},
                {"id":"plate","transform":{"position":[2,0,3]}}],
            "physics":{"actor":"a","speed_m_s":3,"camera_follow":true,
                "colliders":[{"entity":"a","kind":"kinematic","shape":{"type":"sphere","radius_m":0.4}},
                    {"entity":"b","kind":"kinematic","shape":{"type":"sphere","radius_m":0.4}},
                    {"entity":"plate","kind":"sensor","shape":{"type":"sphere","radius_m":0.4}}],
                "triggers":[{"sensor":"plate","action":"win"}]},
            "program":{"actions":{"swap":{"control":"b"},"back":{"control":"a"},
                "win":{"outcome":"success"}},"sensors":[]}
        }))
        .unwrap();
        let config = state.physics.as_ref().unwrap();
        let mut systems = Systems::new(&state, config).unwrap();
        let go = |s: &mut Systems, action, direction, steps| {
            s.advance(direction, steps, action).unwrap();
        };
        go(&mut systems, None, Direction::D, 10);
        go(&mut systems, Some("swap"), Direction::Neutral, 1);
        assert_eq!(systems.physics.actor(), "b");
        // The swap applies after the first actor has had that tick.
        let mut shown = state.clone();
        systems.physics.present(&mut shown);
        let parked = shown.objects[0].transform.position;
        go(&mut systems, None, Direction::D, 60);
        assert!(systems.finished(), "the new actor fires the plate");
        systems.physics.present(&mut shown);
        assert_eq!(shown.objects[0].transform.position, parked);
        assert!(shown.objects[1].transform.position[0] > 1.0);
        systems.physics.reset();
        assert_eq!(systems.physics.actor(), "a");
        systems.physics.present(&mut shown);
        assert_eq!(shown.objects[1].transform.position, [0., 0., 3.]);
        // Only a kinematic body can take the input.
        let mut wrong = state.clone();
        wrong
            .program
            .as_mut()
            .unwrap()
            .actions
            .get_mut("swap")
            .unwrap()
            .control = Some("plate".into());
        assert!(Systems::new(&wrong, config).is_err());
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
    fn the_camera_keeps_the_actor_where_it_was_framed() {
        let mut state = corridor();
        let offset = |s: &State| {
            let actor = s.objects[0].transform.position;
            std::array::from_fn::<_, 3, _>(|i| s.camera.target[i] - actor[i])
        };
        let start = offset(&state);
        for (follow, programmed) in [(true, true), (true, false), (false, true)] {
            let mut scene = state.clone();
            scene.physics.as_mut().unwrap().camera_follow = follow;
            if !programmed {
                scene.program = None;
                scene.physics.as_mut().unwrap().triggers.clear();
            }
            let mut world = Systems::new(&scene, scene.physics.as_ref().unwrap()).unwrap();
            let mut shown = scene.clone();
            for _ in 0..2 {
                world.advance(Direction::D, 60, None).unwrap();
                world.present(&mut shown);
                let kept = offset(&shown)
                    .iter()
                    .zip(start)
                    .all(|(a, b)| (a - b).abs() < 1e-4);
                assert_eq!(kept, follow, "{follow} {programmed}");
            }
            world.reset();
            world.present(&mut shown);
            assert_eq!(shown.camera.target, scene.camera.target);
        }
        state.physics.as_mut().unwrap().camera_follow = false;
        let saved = serde_json::to_value(&state).unwrap();
        assert!(saved["physics"].get("camera_follow").is_none());
    }

    #[test]
    fn a_patrol_repeats_and_touching_it_loses() {
        let mut state = corridor();
        // The guard waits off the corridor and crosses it at x = 2.
        state.objects[1].transform.position = [2., 0., -2.];
        let physics = state.physics.as_mut().unwrap();
        physics.triggers = vec![
            serde_json::from_value(serde_json::json!({"sensor":"k1","action":"caught"})).unwrap(),
        ];
        physics.patrols = serde_json::from_value(
            serde_json::json!([{"entity":"k1","to":[[2,0,2]],"speed_m_s":2}]),
        )
        .unwrap();
        state.program.as_mut().unwrap().actions.insert(
            "caught".into(),
            serde_json::from_value(serde_json::json!({"outcome":"failure"})).unwrap(),
        );
        let run = |steps: u32| {
            let mut world = Systems::new(&state, state.physics.as_ref().unwrap()).unwrap();
            world.advance(Direction::Neutral, steps, None).unwrap();
            world
        };
        let z = |w: &Systems| {
            w.report("x")["patrols"][0]["position_m"][2]
                .as_f64()
                .unwrap()
        };
        // Out 4 m and back 4 m at 2 m/s: a loop of 240 ticks.
        for (ticks, at) in [(30, -1.), (60, 0.), (120, 2.)] {
            assert!(
                (z(&run(ticks)) - at).abs() < 1e-4,
                "{ticks} {}",
                z(&run(ticks))
            );
        }
        let mut world = run(120);
        world.advance(Direction::Neutral, 120, None).unwrap();
        assert!((z(&world) + 2.).abs() < 1e-4);
        assert!(world.report("x")["outcome"].is_null());
        // The guard reaches x = 2, z = 0 on tick 60; so does a late enough actor.
        let mut world = run(20);
        world.advance(Direction::D, 60, None).unwrap();
        assert_eq!(world.report("x")["outcome"], "failure");
        let history = |w: &Systems| w.physics.history.read(None, 128).unwrap()["events"].clone();
        let first = history(&world);
        world.reset();
        world.advance(Direction::Neutral, 20, None).unwrap();
        world.advance(Direction::D, 60, None).unwrap();
        let strip = |events: serde_json::Value| {
            events
                .as_array()
                .unwrap()
                .iter()
                .map(|e| (e["tick"].clone(), e["kind"].clone(), e["payload"].clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(strip(history(&world)), strip(first));

        for bad in [
            serde_json::json!({"entity":"actor","to":[[1,0,0]],"speed_m_s":1}),
            serde_json::json!({"entity":"k1","to":[],"speed_m_s":1}),
            serde_json::json!({"entity":"k1","to":[[1,0,0]],"speed_m_s":0}),
            serde_json::json!({"entity":"none","to":[[1,0,0]],"speed_m_s":1}),
        ] {
            let mut scene = state.clone();
            scene.physics.as_mut().unwrap().patrols = vec![serde_json::from_value(bad).unwrap()];
            assert!(Systems::new(&scene, scene.physics.as_ref().unwrap()).is_err());
        }
    }

    #[test]
    fn a_pushed_box_and_a_patrol_fire_triggers_the_actor_does_not() {
        let scene = |by: serde_json::Value, kind: &str| -> State {
            let block = |id: &str, x: f32, y: f32, z: f32| serde_json::json!({"id":id,"transform":{"position":[x,y,z],"scale":[0.1,0.1,0.1]}});
            let body = |id: &str, kind: &str, half: [f32; 3]| serde_json::json!({"entity":id,"kind":kind,"shape":{"type":"box","half_extents_m":half}});
            let mut trigger = serde_json::json!({"sensor":"plate","action":"press"});
            if !by.is_null() {
                trigger["by"] = by;
            }
            serde_json::from_value(serde_json::json!({
                "id":"main",
                "camera":{"position":[0,8,9],"target":[0,0,0],"fov_y_degrees":45},
                "objects":[block("actor",0.,0.,0.),block("crate",0.5,0.,0.),block("floor",0.,-0.202,0.),
                    // Beyond where the actor ends up: only the pushed box gets there.
                    block("plate",2.1,0.,0.),block("guard",2.1,0.,-2.)],
                "physics":{"actor":"actor","speed_m_s":1,
                    "colliders":[body("actor","kinematic",[1.,1.,1.]),body("crate",kind,[1.,1.,1.]),
                        body("floor","static",[60.,1.,60.]),body("plate","sensor",[0.5,1.,1.]),
                        body("guard","sensor",[1.,1.,1.])],
                    "triggers":[trigger],
                    "patrols":[{"entity":"guard","to":[[2.1,0,2]],"speed_m_s":100}]},
                "program":{"counters":{"n":0},"actions":{"press":{"add":["n",1]}}}
            }))
            .unwrap()
        };
        let count = |by: serde_json::Value, direction: Direction| {
            let state = scene(by, "dynamic");
            let mut world = Systems::new(&state, state.physics.as_ref().unwrap()).unwrap();
            let run = |world: &mut Systems| {
                world.advance(direction, 120, None).unwrap();
                world.report("x")["counters"]["n"].as_u64().unwrap()
            };
            let first = run(&mut world);
            world.reset();
            assert_eq!(run(&mut world), first);
            first
        };
        assert_eq!(count(serde_json::json!(["crate"]), Direction::D), 1);
        // Negative: without `by`, or with the box left alone, nothing fires.
        assert_eq!(count(serde_json::Value::Null, Direction::D), 0);
        assert_eq!(count(serde_json::json!(["crate"]), Direction::Neutral), 0);
        // The guard moves 1.7 m a tick and still does not jump over the plate.
        assert!(count(serde_json::json!(["guard"]), Direction::Neutral) > 1);

        for by in [
            serde_json::json!(["plate"]),
            serde_json::json!(["none"]),
            serde_json::json!(["crate", "crate"]),
        ] {
            let state = scene(by, "dynamic");
            assert!(Systems::new(&state, state.physics.as_ref().unwrap()).is_err());
        }
    }

    #[test]
    fn leaving_a_plate_runs_its_exit_and_cancels_the_timer() {
        let mut scene = corridor();
        scene.physics.as_mut().unwrap().triggers = vec![
            serde_json::from_value(
                serde_json::json!({"sensor":"k1","action":"arm","exit":"disarm"}),
            )
            .unwrap(),
        ];
        let program = scene.program.as_mut().unwrap();
        for (id, action) in [
            ("arm", serde_json::json!({"after":[120,"boom"]})),
            (
                "disarm",
                serde_json::json!({"cancel":"boom","signal":"open"}),
            ),
            ("boom", serde_json::json!({"outcome":"failure"})),
        ] {
            program
                .actions
                .insert(id.into(), serde_json::from_value(action).unwrap());
        }
        program.sensors.insert("open".into());

        // The actor crosses the plate well before the two seconds are over.
        let mut histories = vec![];
        for batch in [1, 2, 60] {
            let mut world = walk(&scene);
            for _ in 0..240 / batch {
                world.advance(Direction::D, batch, None).unwrap();
            }
            let report = world.report("x");
            assert!(report["timers"].is_null(), "{report}");
            assert!(
                report.get("outcome").is_none_or(|o| o.is_null()),
                "{report}"
            );
            histories.push(world.physics.history.read(None, 128).unwrap().to_string());
        }
        assert!(histories[0].contains("disarm"), "{}", histories[0]);
        assert!(!histories[0].contains("timer_action"), "{}", histories[0]);
        assert!(histories.windows(2).all(|h| h[0] == h[1]));

        // Without an exit the timer is left running and fires.
        scene.physics.as_mut().unwrap().triggers[0].exit = None;
        let mut world = walk(&scene);
        for _ in 0..4 {
            world.advance(Direction::D, 60, None).unwrap();
            if world.finished() {
                break;
            }
        }
        assert_eq!(world.report("x")["outcome"], "failure");

        // A missing name is refused in either place.
        let trigger = &mut scene.physics.as_mut().unwrap().triggers[0];
        trigger.exit = Some("none".into());
        assert!(physics::World::new(&scene, scene.physics.as_ref().unwrap()).is_err());
        let bad: actions::Program =
            serde_json::from_value(serde_json::json!({"actions":{"a":{"cancel":"none"}}})).unwrap();
        assert!(!bad.valid(&state()));
    }

    #[test]
    fn counter_conditions_pick_an_action_and_timers_fire_on_their_tick() {
        let program = |actions: serde_json::Value| -> actions::Program {
            serde_json::from_value(serde_json::json!({"counters":{"lives":2},"actions":actions}))
                .unwrap()
        };
        let actions = serde_json::json!({
            "hit":{"add":["lives",-1],"after":[30,"check"]},
            "check":{"equals":["lives",0],"outcome":"failure","otherwise":"alive"},
            "alive":{},
            "low":{"below":["lives",2]}
        });
        let state = state();
        let mut world = actions::World::new(program(actions.clone()), &state);
        assert!(world.advance("low", 1).is_err(), "2 is not below 2");
        world.advance("hit", 1).unwrap();
        assert_eq!(world.report("x")["timers"]["check"], 30);
        world.advance("low", 29).unwrap();
        assert_eq!(world.report("x")["timers"]["check"], 1, "not yet due");
        world.advance("alive", 1).unwrap();
        assert!(world.report("x")["timers"].is_null());
        assert!(world.outcome.is_none(), "one life left");
        let history = world.history.read(None, 128).unwrap().to_string();
        assert!(history.contains("timer_action"));

        world.advance("hit", 30).unwrap();
        assert!(world.outcome.is_none());
        world.advance("alive", 1).unwrap();
        assert_eq!(world.report("x")["outcome"], "failure");
        world.reset();
        world.advance("hit", 1).unwrap();
        world.reset();
        assert!(world.report("x")["timers"].is_null());

        for bad in [
            serde_json::json!({"a":{"otherwise":"a"}}),
            serde_json::json!({"a":{"otherwise":"none"}}),
            serde_json::json!({"a":{"after":[0,"a"]}}),
            serde_json::json!({"a":{"after":[1,"none"]}}),
            serde_json::json!({"a":{"equals":["none",0]}}),
        ] {
            assert!(!program(bad.clone()).valid(&state), "{bad}");
        }
        assert!(program(actions).valid(&state));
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
