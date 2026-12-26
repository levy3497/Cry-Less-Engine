//! What happened to the objects: components added, written and removed, and
//! objects deleted. A step reads what happened since the previous one began, so
//! every system sees every change exactly once.

use crate::{Component, Game, Id, World};
use serde::{Deserialize, Serialize};
use std::any::TypeId;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Marks {
    added: BTreeSet<Id>,
    written: BTreeSet<Id>,
    removed: BTreeSet<Id>,
}

#[derive(Default)]
pub(crate) struct Log {
    pub marks: BTreeMap<TypeId, Marks>,
    pub despawned: BTreeSet<Id>,
}

#[derive(Default)]
pub(crate) struct Changes {
    /// Only these types are followed, so a game that asks for none pays nothing.
    pub watched: BTreeSet<TypeId>,
    /// Filling up now; this is what a save keeps.
    pub now: Log,
    /// What the step that runs now reads.
    last: Log,
    /// Objects written since physics last matched them: all that may differ from
    /// what it has, so that the rest is not read again.
    #[cfg(feature = "physics")]
    pub touched: BTreeSet<Id>,
}

impl Changes {
    pub fn turn(&mut self) {
        self.last = std::mem::take(&mut self.now);
    }

    fn touch(&mut self, id: Id) {
        #[cfg(feature = "physics")]
        self.touched.insert(id);
        #[cfg(not(feature = "physics"))]
        let _ = id;
    }

    fn marks(&mut self, kind: TypeId) -> Option<&mut Marks> {
        let watched = self.watched.contains(&kind);
        watched.then(|| self.now.marks.entry(kind).or_default())
    }

    /// A component was put on an object; `new` when it had none of this type.
    pub fn wrote(&mut self, kind: TypeId, id: Id, new: bool) {
        self.touch(id);
        if let Some(marks) = self.marks(kind) {
            marks.written.insert(id);
            if new {
                marks.added.insert(id);
            }
        }
    }

    /// Whether it was added in the previous step.
    pub fn entered(&self, kind: TypeId, id: Id) -> bool {
        let marks = self.last.marks.get(&kind);
        marks.is_some_and(|m| m.added.contains(&id))
    }

    pub fn removed(&mut self, kind: TypeId, id: Id) {
        self.touch(id);
        if let Some(marks) = self.marks(kind) {
            marks.removed.insert(id);
        }
    }
}

impl World {
    /// For what changes the meaning of components without writing one: a model
    /// read or dropped, a loaded save.
    pub(crate) fn touch_all(&mut self) {
        #[cfg(feature = "physics")]
        self.changes.touched.extend(self.ids.keys());
    }

    /// The objects that got a `T` in the previous step. Needs `Game::watch`.
    #[track_caller]
    pub fn added<T: Component>(&self) -> Vec<Id> {
        self.marked::<T>(|m| &m.added, true)
    }

    /// The objects whose `T` was set in the previous step, new ones included: by
    /// `set`, even to the same value, or by the engine when the value differs.
    /// Needs `Game::watch`.
    #[track_caller]
    pub fn changed<T: Component>(&self) -> Vec<Id> {
        self.marked::<T>(|m| &m.written, true)
    }

    /// The objects that lost their `T` in the previous step and still have none,
    /// deleted ones included. Needs `Game::watch`.
    #[track_caller]
    pub fn removed<T: Component>(&self) -> Vec<Id> {
        self.marked::<T>(|m| &m.removed, false)
    }

    /// The objects deleted in the previous step.
    pub fn despawned(&self) -> Vec<Id> {
        self.changes.last.despawned.iter().copied().collect()
    }

    #[track_caller]
    fn marked<T: Component>(&self, list: fn(&Marks) -> &BTreeSet<Id>, present: bool) -> Vec<Id> {
        let kind = TypeId::of::<T>();
        if !self.changes.watched.contains(&kind) {
            let name = std::any::type_name::<T>();
            panic!("changes of `{name}` are not followed; call `Game::watch::<{name}>()`");
        }
        let Some(marks) = self.changes.last.marks.get(&kind) else {
            return vec![];
        };
        list(marks)
            .iter()
            .copied()
            .filter(|id| self.has::<T>(*id) == present)
            .collect()
    }
}

impl Game {
    /// Follows a component, for `World::added`, `changed` and `removed`. Also
    /// registers it. Objects that already have one count as added.
    #[track_caller]
    pub fn watch<T: Component + Clone + Serialize + serde::de::DeserializeOwned>(self) -> Self {
        let mut game = self.register::<T>();
        let kind = TypeId::of::<T>();
        let w = &mut game.world;
        w.changes.watched.insert(kind);
        for id in w.ids.keys().copied().collect::<Vec<_>>() {
            if w.has::<T>(id) {
                w.changes.wrote(kind, id, true);
            }
        }
        game
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use serde::{Deserialize, Serialize};
    use serde_json::{Value, json};

    #[derive(Clone, Serialize, Deserialize)]
    struct Score {
        points: u32,
    }

    #[derive(Clone, Serialize, Deserialize)]
    struct Door;

    /// A walker goes at a door. "o" opens it, "k" deletes what is in the sensor,
    /// "s" saves and "l" loads.
    fn game() -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .register::<Score>()
            .register::<Score>()
            .watch::<Door>()
            .watch::<Solid>()
            .watch::<Pos>()
            .setup(|w| {
                let still = |at, size| {
                    (
                        Pos(at),
                        Shape::Box(size),
                        Collider::from(Shape::Box(size)),
                        Solid,
                    )
                };
                w.spawn(still([0.0, -0.5, 0.0], [20.0, 1.0, 20.0]));
                let (pos, shape, hold, solid) = still([0.0, 1.0, 3.0], [4.0, 2.0, 0.2]);
                w.spawn((Door, pos, shape, hold, solid));
                let walker = Walker {
                    velocity: [0.0, 0.0, 3.0],
                    step: 0.3,
                    slope: 45.0,
                    ..Walker::new(80.0)
                };
                w.spawn((
                    Pos([0.0, 0.4, 0.0]),
                    Shape::Sphere(0.4),
                    Collider::from(Shape::Sphere(0.4)),
                    walker,
                ));
                w.spawn((
                    Pos([0.0, 0.5, 1.0]),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Sensor,
                ));
                w.set_global(Score { points: 0 });
            })
            .tick(|w| {
                if w.just_pressed("o") {
                    for (id, _) in w.find::<(Door, Solid)>() {
                        assert!(w.remove::<Solid>(id) && !w.remove::<Solid>(id));
                    }
                }
                if !w.removed::<Solid>().is_empty() {
                    let points = w.global::<Score>().unwrap().points;
                    w.set_global(Score { points: points + 1 });
                }
                if w.just_pressed("k") {
                    for id in w.touching(Id(4)) {
                        if w.has::<Walker>(id) {
                            w.despawn(id);
                            assert!(!w.touching(Id(4)).contains(&id));
                        }
                    }
                }
                if w.just_pressed("s") {
                    w.save("a");
                }
                if w.just_pressed("l") {
                    w.load("a");
                }
            })
    }

    fn run(g: &mut Game, key: &str, n: u32) -> Value {
        g.handle(&json!({"op": "input", "held": [key]}));
        g.handle(&json!({"op": "step", "n": n}));
        g.handle(&json!({"op": "input", "held": []}));
        g.handle(&json!({"op": "query"}))
    }

    #[test]
    fn a_door_without_solid_lets_the_walker_through_and_the_score_is_saved() {
        let mut g = game();
        let z = |reply: &Value| reply["objects"][2]["Pos"][2].as_f64().unwrap();
        let shut = run(&mut g, "", 90);
        assert!(z(&shut) < 3.0, "{shut}");
        assert_eq!(shut["globals"]["Score"]["points"], 0);
        let open = run(&mut g, "o", 90);
        assert!(z(&open) > 4.0, "{open}");
        assert_eq!(open["objects"][1]["Door"], Value::Null);
        assert!(open["objects"][1].get("Door").is_some());
        assert!(open["objects"][1].get("Solid").is_none());
        assert_eq!(open["globals"]["Score"]["points"], 1);

        run(&mut g, "s", 1);
        g.world.set_global(Score { points: 9 });
        let back = run(&mut g, "l", 1);
        assert_eq!(back["globals"]["Score"]["points"], 1);
        assert!(g.world.remove_global::<Score>());
        assert!(g.world.global::<Score>().is_none());
    }

    #[test]
    fn changes_are_seen_for_one_step_and_again_after_a_load() {
        let mut g = game();
        run(&mut g, "", 1);
        assert_eq!(g.world.added::<Door>(), [Id(2)]);
        run(&mut g, "", 1);
        assert!(g.world.added::<Door>().is_empty());
        // What stands still is not written again.
        run(&mut g, "", 1);
        assert_eq!(g.world.changed::<Pos>(), [Id(3)]);

        // Saved in the step that opens the door: the next one must see it.
        g.handle(&json!({"op": "input", "held": ["o", "s"]}));
        g.handle(&json!({"op": "step", "n": 1}));
        g.handle(&json!({"op": "input", "held": []}));
        let after = run(&mut g, "", 1);
        assert_eq!(g.world.removed::<Solid>(), [Id(2)]);
        assert_eq!(after["globals"]["Score"]["points"], 1);
        run(&mut g, "l", 1);
        let again = run(&mut g, "", 1);
        assert_eq!(g.world.removed::<Solid>(), [Id(2)]);
        assert_eq!(again, after);
    }

    #[test]
    fn a_deleted_object_is_told_and_leaves_the_sensor() {
        let mut g = game();
        run(&mut g, "", 20);
        // Sensors see solids too: the floor, then the walker.
        assert_eq!(g.world.touching(Id(4)), [Id(1), Id(3)]);
        run(&mut g, "k", 1);
        run(&mut g, "", 1);
        assert_eq!(g.world.despawned(), [Id(3)]);
        assert_eq!(g.world.removed::<Pos>(), [Id(3)]);
        assert!(g.world.find::<(Pos, Walker)>().is_empty());
    }

    #[test]
    #[should_panic(expected = "Game::watch")]
    fn changes_of_an_unwatched_component_say_what_to_call() {
        game().world.changed::<Shape>();
    }
}
