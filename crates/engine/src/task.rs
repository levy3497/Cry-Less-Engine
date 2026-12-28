//! Systems that say what they read and write, so that those that do not meet run at
//! the same time. The order in which cores finish never shows: every task reads the
//! world as it was before its group, and what they wrote goes in one task at a time.

use crate::{Component, Game, Id, Stage, Turn, World, every, threads};
use std::any::{Any, TypeId};
use std::collections::BTreeMap;

/// The components that a task reads and writes. What it writes it may also read.
#[derive(Clone, Default)]
pub struct Uses {
    reads: Vec<TypeId>,
    writes: Vec<TypeId>,
}

impl Uses {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reads<T: Component>(mut self) -> Self {
        self.reads.push(TypeId::of::<T>());
        self
    }

    pub fn writes<T: Component>(mut self) -> Self {
        self.writes.push(TypeId::of::<T>());
        self
    }

    /// Whether one writes what the other uses: then they keep their order.
    fn meets(&self, other: &Self) -> bool {
        let touches = |a: &Self, b: &Self| {
            let mut used = b.reads.iter().chain(&b.writes);
            used.any(|kind| a.writes.contains(kind))
        };
        touches(self, other) || touches(other, self)
    }
}

/// What one task wrote of one component, and how to put it in the world.
type Written = (TypeId, Box<dyn Any + Send>, fn(Box<dyn Any>, &mut World));

/// The world as a task sees it: only the components that it said it uses.
pub struct Task<'a> {
    ecs: &'a hecs::World,
    ids: &'a BTreeMap<Id, hecs::Entity>,
    names: &'a [Option<Id>],
    tick: u64,
    delta: f32,
    uses: &'a Uses,
    written: Vec<Written>,
}

impl Task<'_> {
    /// Checked with one core too, so that a mistake does not wait for a player's
    /// computer to show.
    #[track_caller]
    fn may_read<T: Component>(&self) {
        let kind = TypeId::of::<T>();
        assert!(
            self.uses.reads.contains(&kind) || self.uses.writes.contains(&kind),
            "this task did not say that it reads `{}`",
            std::any::type_name::<T>()
        );
    }

    /// See `World::tick`.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// See `World::delta`.
    pub fn delta(&self) -> f32 {
        self.delta
    }

    #[track_caller]
    pub fn has<T: Component>(&self, id: Id) -> bool {
        self.may_read::<T>();
        let entity = self.ids.get(&id);
        entity.is_some_and(|e| self.ecs.satisfies::<&T>(*e))
    }

    #[track_caller]
    pub fn get<T: Component + Clone>(&self, id: Id) -> Option<T> {
        self.may_read::<T>();
        let entity = *self.ids.get(&id)?;
        self.ecs.get::<&T>(entity).ok().map(|c| (*c).clone())
    }

    /// Every object with a `T`, in creation order.
    #[track_caller]
    pub fn each<T: Component + Clone>(&self) -> Vec<(Id, T)> {
        self.may_read::<T>();
        every(self.ecs, self.names)
    }

    /// Replaces or adds a component when the task ends: until then `get` and `each`
    /// still give the old one. Nothing for an object that does not exist.
    #[track_caller]
    pub fn set<T: Component>(&mut self, id: Id, value: T) {
        let kind = TypeId::of::<T>();
        assert!(
            self.uses.writes.contains(&kind),
            "this task did not say that it writes `{}`",
            std::any::type_name::<T>()
        );
        let at = self.written.iter().position(|one| one.0 == kind);
        let at = at.unwrap_or_else(|| {
            let none: Vec<(Id, T)> = vec![];
            self.written.push((kind, Box::new(none), put::<T>));
            self.written.len() - 1
        });
        if let Some(list) = self.written[at].1.downcast_mut::<Vec<(Id, T)>>() {
            list.push((id, value));
        }
    }
}

fn put<T: Component>(list: Box<dyn Any>, w: &mut World) {
    if let Ok(list) = list.downcast::<Vec<(Id, T)>>() {
        for (id, value) in *list {
            w.set(id, value);
        }
    }
}

/// What a task uses and does.
pub(crate) type Work = (Uses, Box<dyn Fn(&mut Task) + Send + Sync>);

/// How many of the first of `works` may run together: none meets another.
pub(crate) fn together<'a>(works: impl Iterator<Item = &'a Work>) -> usize {
    let mut group: Vec<&Uses> = vec![];
    for (uses, _) in works {
        if group.iter().any(|other| other.meets(uses)) {
            break;
        }
        group.push(uses);
    }
    group.len()
}

/// Runs tasks that do not meet, each on a core of its own with `World::multithread`.
pub(crate) fn run(w: &mut World, works: &[&Work]) {
    let (ecs, ids, names) = (&w.ecs, &w.ids, w.names.as_slice());
    let (tick, delta) = (w.tick(), w.delta());
    let written = threads::map(w.multithread, works, |(uses, work)| {
        let mut task = Task {
            ecs,
            ids,
            names,
            tick,
            delta,
            uses,
            written: vec![],
        };
        work(&mut task);
        task.written
    });
    for (_, list, put) in written.into_iter().flatten() {
        put(list, w);
    }
}

impl Game {
    /// A `tick_unpaused` that says which components it uses. With `World::multithread`,
    /// tasks added one after the other run at the same time while none writes what
    /// another uses; the others wait for their turn, in the order added. The game plays
    /// the same either way. Starting a core costs, so keep small work in a `tick`.
    pub fn task(self, uses: Uses, work: impl Fn(&mut Task) + Send + Sync + 'static) -> Self {
        self.turn(Stage::Game, Turn::Task((uses, Box::new(work))))
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    #[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Speed(f32);

    #[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Heat(f32);

    /// Three tasks that write what others read, among ticks, for some steps.
    fn play(multithread: bool) -> Vec<(Pos, Speed, Heat)> {
        let mut g = Game::empty()
            .register::<Pos>()
            .register::<Speed>()
            .register::<Heat>()
            .setup(move |w| {
                w.multithread = multithread;
                for i in 0..500 {
                    let i = i as f32;
                    w.spawn((Pos([i, 0.0, 0.0]), Speed(i * 0.1), Heat(1.0)));
                }
            })
            .task(Uses::new().reads::<Speed>().writes::<Pos>(), |t| {
                for (id, Pos([x, y, z])) in t.each() {
                    let Speed(speed) = t.get(id).unwrap();
                    t.set(id, Pos([x + speed * t.delta(), y, z]));
                }
            })
            .task(Uses::new().reads::<Speed>().writes::<Heat>(), |t| {
                for (id, Heat(heat)) in t.each() {
                    t.set(id, Heat(heat * 0.9 + t.get::<Speed>(id).unwrap().0));
                }
            })
            .task(Uses::new().reads::<Pos>().writes::<Speed>(), |t| {
                for (id, Pos([x, ..])) in t.each() {
                    t.set(id, Speed((x * 0.7).sin()));
                }
            })
            .tick(|w| {
                let first = w.each::<Speed>()[0].0;
                w.set(first, Speed(w.tick() as f32));
            });
        g.handle(&json!({"op": "step", "n": 30}));
        let w = &g.world;
        w.find::<(Pos, Speed, Heat)>()
            .into_iter()
            .map(|(_, one)| one)
            .collect()
    }

    #[test]
    fn tasks_play_the_same_on_one_core_and_on_many() {
        let one = play(false);
        assert_eq!(one.len(), 500);
        assert_ne!(one[3].0, Pos([3.0, 0.0, 0.0]));
        assert_eq!(one, play(true));
    }

    #[test]
    fn a_task_waits_for_the_one_that_writes_what_it_reads() {
        for multithread in [false, true] {
            let mut g = Game::empty()
                .setup(move |w| {
                    w.multithread = multithread;
                    w.spawn((Speed(1.0), Heat(0.0)));
                })
                .task(Uses::new().writes::<Speed>(), |t| {
                    let (id, Speed(speed)) = t.each()[0];
                    t.set(id, Speed(speed * 2.0));
                    assert_eq!(t.get(id), Some(Speed(speed)), "written when it ends");
                })
                .task(Uses::new().reads::<Speed>().writes::<Heat>(), |t| {
                    let (id, Speed(speed)) = t.each()[0];
                    t.set(id, Heat(speed));
                });
            g.handle(&json!({"op": "step", "n": 3}));
            assert_eq!(g.world.each::<Heat>()[0].1, Heat(8.0));
            g.world.pause(true);
            g.handle(&json!({"op": "step", "n": 3}));
            assert_eq!(g.world.each::<Heat>()[0].1, Heat(8.0), "paused");
        }
    }

    #[test]
    #[should_panic(expected = "did not say that it reads")]
    fn a_task_that_reads_what_it_did_not_say_stops() {
        let mut g = Game::empty().task(Uses::new().writes::<Pos>(), |t| {
            t.each::<Speed>();
        });
        g.handle(&json!({"op": "step", "n": 1}));
    }
}
