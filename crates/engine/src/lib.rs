//! The game library. A game declares its types, a setup and tick functions;
//! `Game::run` then answers the `cle` tool over stdin, one JSON object per line.

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

pub use hecs::Component;

/// Prefix of a reply line, so that a game's own `println!` cannot break the protocol.
pub const REPLY: &str = "@cle ";
const MAX_STEPS: u64 = 36_000;

/// Stable identity: numbered in creation order, so a replay gets the same ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
pub struct Id(pub u64);

#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Name(pub String);

#[derive(Clone, Copy, Debug, Default, Serialize, serde::Deserialize)]
pub struct Pos(pub [f32; 3]);

/// Everything the game knows. Logic reads time and input only from here.
#[derive(Default)]
pub struct World {
    ecs: hecs::World,
    ids: BTreeMap<Id, hecs::Entity>,
    next: u64,
    tick: u64,
    held: BTreeSet<String>,
}

impl World {
    pub fn spawn(&mut self, components: impl hecs::DynamicBundle) -> Id {
        self.next += 1;
        let id = Id(self.next);
        let entity = self.ecs.spawn(components);
        self.ids.insert(id, entity);
        id
    }

    pub fn despawn(&mut self, id: Id) -> bool {
        self.ids
            .remove(&id)
            .is_some_and(|e| self.ecs.despawn(e).is_ok())
    }

    pub fn get<T: Component + Clone>(&self, id: Id) -> Option<T> {
        let entity = *self.ids.get(&id)?;
        self.ecs.get::<&T>(entity).ok().map(|c| (*c).clone())
    }

    /// Replaces or adds a component. False when the object no longer exists.
    pub fn set<T: Component>(&mut self, id: Id, value: T) -> bool {
        self.ids
            .get(&id)
            .is_some_and(|e| self.ecs.insert_one(*e, value).is_ok())
    }

    /// Every object with a `T`, in creation order.
    pub fn each<T: Component + Clone>(&self) -> Vec<(Id, T)> {
        self.ids
            .keys()
            .filter_map(|id| Some((*id, self.get::<T>(*id)?)))
            .collect()
    }

    pub fn pressed(&self, key: &str) -> bool {
        self.held.contains(key)
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }
}

type Reader = Box<dyn Fn(&World, Id) -> Option<Value>>;
type System = Box<dyn FnMut(&mut World)>;

#[derive(Default)]
pub struct Game {
    world: World,
    types: Vec<(String, Reader)>,
    ticks: Vec<System>,
}

impl Game {
    pub fn new() -> Self {
        Self::default().register::<Name>().register::<Pos>()
    }

    /// Makes a component visible to `query`, under its type name.
    pub fn register<T: Component + Clone + Serialize + DeserializeOwned>(mut self) -> Self {
        let full = std::any::type_name::<T>();
        let name = full.rsplit("::").next().unwrap_or(full).to_owned();
        let read = |w: &World, id| w.get::<T>(id).and_then(|c| serde_json::to_value(c).ok());
        self.types.push((name, Box::new(read)));
        self
    }

    pub fn setup(mut self, f: impl FnOnce(&mut World)) -> Self {
        f(&mut self.world);
        self
    }

    /// Runs once per fixed step, in the order added.
    pub fn tick(mut self, f: impl FnMut(&mut World) + 'static) -> Self {
        self.ticks.push(Box::new(f));
        self
    }

    pub fn handle(&mut self, request: &Value) -> Value {
        match request["op"].as_str() {
            Some("step") => match request["n"].as_u64() {
                Some(n) if (1..=MAX_STEPS).contains(&n) => {
                    for _ in 0..n {
                        self.world.tick += 1;
                        for system in &mut self.ticks {
                            system(&mut self.world);
                        }
                    }
                    json!({"tick": self.world.tick})
                }
                _ => json!({"error": format!("`n` must be 1..={MAX_STEPS}")}),
            },
            Some("input") => match serde_json::from_value(request["held"].clone()) {
                Ok(held) => {
                    self.world.held = held;
                    json!({"tick": self.world.tick})
                }
                Err(_) => json!({"error": "`held` must be a list of key names"}),
            },
            Some("query") => {
                let wanted = request["name"].as_str();
                let objects: Vec<Value> = self
                    .world
                    .ids
                    .keys()
                    .filter_map(|&id| {
                        let name = self.world.get::<Name>(id);
                        if wanted.is_some() && name.as_ref().map(|n| n.0.as_str()) != wanted {
                            return None;
                        }
                        let mut object = json!({"id": id});
                        for (key, read) in &self.types {
                            if let Some(value) = read(&self.world, id) {
                                object[key] = value;
                            }
                        }
                        Some(object)
                    })
                    .collect();
                json!({"tick": self.world.tick, "objects": objects})
            }
            _ => json!({"error": "`op` must be step, input or query"}),
        }
    }

    /// Serves requests until stdin closes.
    pub fn run(mut self) {
        let mut out = std::io::stdout();
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let reply = match serde_json::from_str(&line) {
                Ok(request) => self.handle(&request),
                Err(e) => json!({"error": format!("not JSON: {e}")}),
            };
            if writeln!(out, "{REPLY}{reply}")
                .and_then(|()| out.flush())
                .is_err()
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::new()
            .setup(|w| {
                w.spawn((Name("a".into()), Pos::default()));
            })
            .tick(|w| {
                for (id, p) in w.each::<Pos>() {
                    if w.pressed("d") {
                        w.set(id, Pos([p.0[0] + 1.0, 0.0, 0.0]));
                    }
                }
            })
    }

    #[test]
    fn input_and_steps_repeat_exactly() {
        let script = [
            json!({"op":"input","held":["d"]}),
            json!({"op":"step","n":3}),
            json!({"op":"query"}),
        ];
        let play = |mut g: Game| script.iter().map(|r| g.handle(r)).collect::<Vec<_>>();
        let first = play(game());
        assert_eq!(first, play(game()));
        assert_eq!(first[2]["objects"][0]["Pos"], json!([3.0, 0.0, 0.0]));
    }

    #[test]
    fn bad_requests_change_nothing() {
        let mut g = game();
        for bad in [
            json!({"op":"step","n":0}),
            json!({"op":"step","n":MAX_STEPS + 1}),
            json!({"op":"input","held":"d"}),
            json!({"op":"fly"}),
        ] {
            assert!(g.handle(&bad)["error"].is_string(), "{bad}");
        }
        assert_eq!(g.handle(&json!({"op":"query"}))["tick"], 0);
    }
}
