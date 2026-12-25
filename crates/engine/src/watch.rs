//! `step` that looks on the way: it tells each change of the fields in `watch`
//! and stops when `until` comes true.

use crate::{Game, Name};
use serde_json::{Value, json};

/// The changes that are kept: the newest.
const KEPT: usize = 64;

/// One field of one object, written `who.Component.field`.
struct Field {
    text: String,
    who: String,
    kind: String,
    inside: String,
}

enum Until {
    Field(Field, char, Value),
    /// A `hit`, `enter` or `leave`, or the text of `World::tell`.
    Event(String),
}

impl Game {
    fn field(&self, text: &str) -> Result<Field, String> {
        let mut parts = text.split('.');
        let who = parts.next().unwrap_or_default().to_string();
        let kind = parts.next().unwrap_or_default().to_string();
        if who.is_empty() || !self.types.iter().any(|(name, ..)| *name == kind) {
            return Err(format!(
                "`{text}`: write `name.Component` or `id.Component.field`, of a registered component"
            ));
        }
        let inside = parts.map(|part| format!("/{part}")).collect();
        let text = text.to_string();
        Ok(Field {
            text,
            who,
            kind,
            inside,
        })
    }

    /// Null while the object, the component or the field is not there.
    fn value(&self, field: &Field) -> Value {
        let id: Option<u64> = field.who.parse().ok();
        let found = self.world.ids.iter().find(|&(&object, &entity)| match id {
            Some(id) => object.0 == id,
            None => {
                let name = self.world.ecs.get::<&Name>(entity);
                name.is_ok_and(|name| name.0 == field.who)
            }
        });
        let read = self.types.iter().find(|(name, ..)| *name == field.kind);
        found
            .zip(read)
            .and_then(|((_, &entity), (_, read, _))| read(&self.world.ecs, entity))
            .and_then(|value| value.pointer(&field.inside).cloned())
            .unwrap_or_default()
    }

    fn until(&self, text: &str) -> Result<Until, String> {
        let Some(at) = text.find(['=', '<', '>']) else {
            return Ok(Until::Event(text.to_string()));
        };
        let (left, right) = text.split_at(at);
        let (sign, right) = (right.chars().next().unwrap_or('='), &right[1..]);
        // A word without quotes is a text.
        let wanted = serde_json::from_str(right).unwrap_or_else(|_| json!(right));
        if sign != '=' && !wanted.is_number() {
            return Err(format!("`{text}`: `<` and `>` compare numbers"));
        }
        Ok(Until::Field(self.field(left)?, sign, wanted))
    }

    fn came(&self, until: &Until) -> bool {
        match until {
            Until::Field(field, sign, wanted) => {
                let now = self.value(field);
                match (now.as_f64(), wanted.as_f64()) {
                    (Some(now), Some(wanted)) => match sign {
                        '<' => now < wanted,
                        '>' => now > wanted,
                        _ => now == wanted,
                    },
                    _ => *sign == '=' && now == *wanted,
                }
            }
            Until::Event(wanted) => {
                self.world.events.of(self.world.tick).any(|event| {
                    event.get(wanted).is_some() || event["tell"].as_str() == Some(wanted)
                })
            }
        }
    }

    /// Up to `n` steps, as the `until` and `watch` of the request ask.
    pub(crate) fn step_watching(&mut self, n: u64, request: &Value) -> Result<Value, String> {
        let until = match &request["until"] {
            Value::Null => None,
            text => Some(self.until(text.as_str().ok_or("`until` must be a text")?)?),
        };
        let fields = match &request["watch"] {
            Value::Null => vec![],
            list => list
                .as_array()
                .ok_or("`watch` must be a list")?
                .iter()
                .map(|text| self.field(text.as_str().unwrap_or_default()))
                .collect::<Result<_, _>>()?,
        };
        let look = |game: &Game| -> Vec<Value> { fields.iter().map(|f| game.value(f)).collect() };
        let row = |tick: u64, values: &[Value]| {
            let mut row = json!({"tick": tick});
            for (field, value) in fields.iter().zip(values) {
                row[&field.text] = value.clone();
            }
            row
        };
        let mut last = look(self);
        let mut rows = std::collections::VecDeque::new();
        if !fields.is_empty() {
            rows.push_back(row(self.world.tick, &last));
        }
        let (mut reached, mut dropped, mut ran) = (false, 0, 0);
        for _ in 0..n {
            self.step();
            ran += 1;
            let now = look(self);
            if now != last {
                if rows.len() == KEPT {
                    rows.pop_front();
                    dropped += 1;
                }
                rows.push_back(row(self.world.tick, &now));
                last = now;
            }
            reached = until.as_ref().is_some_and(|until| self.came(until));
            if reached {
                break;
            }
        }
        let mut reply = self.stepped();
        if until.is_some() {
            reply["reached"] = json!(reached);
            reply["ran"] = json!(ran);
        }
        if !rows.is_empty() {
            reply["watched"] = json!(rows);
        }
        if dropped > 0 {
            reply["watched_dropped"] = json!(dropped);
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use serde_json::json;

    #[test]
    fn a_step_stops_when_asked_and_tells_the_changes() {
        let mut g = Game::new()
            .setup(|w| {
                w.spawn((Name("a".into()), Pos([0.0; 3])));
            })
            .tick(|w| {
                let (tick, id) = (w.tick(), w.each::<Pos>()[0].0);
                w.set(id, Pos([(tick / 10) as f32, 0.0, 0.0]));
                if tick == 25 {
                    w.tell("half");
                }
            });
        let reply = g.handle(&json!({"op":"step","n":100,"until":"a.Pos.0>1","watch":["a.Pos.0"]}));
        assert_eq!(
            (&reply["tick"], &reply["reached"]),
            (&json!(20), &json!(true))
        );
        let rows = reply["watched"].as_array().unwrap();
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert_eq!(rows[2], json!({"tick": 20, "a.Pos.0": 2.0}));
        let reply = g.handle(&json!({"op":"step","n":100,"until":"half"}));
        assert_eq!(
            (&reply["tick"], &reply["reached"]),
            (&json!(25), &json!(true))
        );
        let reply = g.handle(&json!({"op":"step","n":3,"until":"a.Pos.0=99"}));
        assert_eq!(
            (&reply["tick"], &reply["reached"]),
            (&json!(28), &json!(false))
        );
        let wrong = g.handle(&json!({"op":"step","n":3,"watch":["a.Nothing"]}));
        assert!(wrong["error"].is_string());
        assert_eq!(g.handle(&json!({"op":"step","n":1}))["tick"], json!(29));
    }
}
