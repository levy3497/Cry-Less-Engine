//! What happened between two looks at the game: `step` answers with it.

use crate::{Id, World};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::panic::Location;

/// The newest that are kept.
const KEPT: usize = 64;

#[derive(Default)]
pub(crate) struct Events {
    kept: VecDeque<Value>,
    dropped: u64,
}

impl Events {
    fn push(&mut self, event: Value) {
        if self.kept.len() == KEPT {
            self.kept.pop_front();
            self.dropped += 1;
        }
        self.kept.push_back(event);
    }

    /// What happened in one step.
    pub fn of(&self, tick: u64) -> impl Iterator<Item = &Value> {
        self.kept.iter().filter(move |event| event["tick"] == tick)
    }

    /// Everything since the last call, oldest first, and how many were left out.
    pub fn take(&mut self) -> (Vec<Value>, u64) {
        (
            self.kept.drain(..).collect(),
            std::mem::take(&mut self.dropped),
        )
    }
}

/// How serious a line of `World::log` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl World {
    /// Writes down what happened, with the line of code it came from. It goes to
    /// stderr and into the reply to `step`.
    #[track_caller]
    pub fn log(&mut self, level: Level, text: &str) {
        let from = Location::caller();
        let at = format!("{}:{}", from.file().replace('\\', "/"), from.line());
        let level = format!("{level:?}").to_lowercase();
        eprintln!("{level} {at}: {text}");
        let tick = self.tick;
        self.events
            .push(json!({"tick": tick, "log": level, "at": at, "text": text}));
    }

    /// Tells the agent that something happened, such as `w.tell("wave 2")`: the reply
    /// to `step` lists it with its tick, next to hits and to who entered or left a
    /// `Sensor`. A player never sees it.
    pub fn tell(&mut self, text: &str) {
        let tick = self.tick;
        self.events.push(json!({"tick": tick, "tell": text}));
    }

    #[cfg(feature = "physics")]
    /// After a step of physics; `before` is what the sensors held.
    pub(crate) fn tell_physics(&mut self, before: &BTreeMap<Id, Vec<Id>>) {
        let tick = self.tick;
        for (a, b, impulse) in self.parts.physics.hits() {
            let impulse = (f64::from(impulse) * 10.0).round() / 10.0;
            self.events
                .push(json!({"tick": tick, "hit": [a, b], "impulse": impulse}));
        }
        for (sensor, now) in &self.parts.physics.touching {
            let old = before.get(sensor).map_or(&[][..], Vec::as_slice);
            for (key, some, others) in [("enter", &now[..], old), ("leave", old, &now[..])] {
                for id in some.iter().filter(|id| !others.contains(id)) {
                    self.events
                        .push(json!({"tick": tick, key: id, "sensor": sensor}));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    fn step(g: &mut Game, n: u64) -> Value {
        g.handle(&json!({"op": "step", "n": n}))
    }

    #[test]
    fn a_step_answers_with_what_happened_in_it() {
        let play = || {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(|w| {
                    let floor = Shape::Box([9.0, 1.0, 9.0]);
                    w.spawn((Pos([0.0, -0.5, 0.0]), floor, Collider::from(floor), Solid));
                    let ball = (
                        Pos([0.0, 3.0, 0.0]),
                        Shape::Sphere(0.5),
                        Collider::from(Shape::Sphere(0.5)),
                        Body {
                            friction: 0.5,
                            ..Body::new(10.0)
                        },
                    );
                    w.spawn(ball);
                    w.spawn((
                        Pos([0.0, 1.8, 0.0]),
                        Shape::Box([1.0, 0.2, 1.0]),
                        Collider::from(Shape::Box([1.0, 0.2, 1.0])),
                        Sensor,
                    ));
                })
                .tick(|w| {
                    if w.tick() == 5 {
                        w.tell("five");
                    }
                });
            [step(&mut g, 60), step(&mut g, 60)]
        };
        let [first, second] = play();
        let told = |key: &str| -> Vec<&Value> {
            let events = first["events"].as_array().unwrap();
            events.iter().filter(|e| !e[key].is_null()).collect()
        };
        assert_eq!(told("tell"), [&json!({"tick": 5, "tell": "five"})]);
        let [enter, leave, hit] = ["enter", "leave", "hit"].map(told);
        assert_eq!((enter.len(), leave.len(), hit.len()), (1, 1, 1), "{first}");
        assert_eq!(
            (&enter[0]["enter"], &enter[0]["sensor"]),
            (&json!(2), &json!(3))
        );
        assert!(enter[0]["tick"].as_u64() < leave[0]["tick"].as_u64());
        assert_eq!(hit[0]["hit"], json!([1, 2]));
        // 10 kg from 2.5 metres.
        let impulse = hit[0]["impulse"].as_f64().unwrap();
        assert!((66.0..74.0).contains(&impulse), "{impulse}");
        assert!(second.get("events").is_none(), "{second}");
        assert_eq!([first, second], play());
    }

    #[test]
    fn only_the_newest_are_kept_and_the_rest_counted() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .tick(|w| w.tell(&w.tick().to_string()));
        let reply = step(&mut g, 100);
        let events = reply["events"].as_array().unwrap();
        assert_eq!((events.len(), &events[0]["tell"]), (64, &json!("37")));
        assert_eq!(reply["events_dropped"], 36);
        assert_eq!(step(&mut g, 1)["events_dropped"], Value::Null);
    }
}
