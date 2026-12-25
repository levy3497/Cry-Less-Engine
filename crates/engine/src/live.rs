//! Objects made and removed by the tool, with the game running.

use crate::{Game, Id, Name};
use serde_json::{Value, json};

impl Game {
    /// The objects that a request names, by `id` or `name`.
    fn named(&self, who: &Value) -> Vec<Id> {
        let (name, id) = (who.as_str(), who.as_u64());
        let found = self.world.ids.iter().filter(|&(object, &entity)| {
            id == Some(object.0)
                || name.is_some_and(|wanted| {
                    let name = self.world.ecs.get::<&Name>(entity);
                    name.is_ok_and(|name| name.0 == wanted)
                })
        });
        found.map(|(&object, _)| object).collect()
    }

    /// A new object with the `parts`, over the registered ones of `copy`.
    pub(crate) fn spawn_live(&mut self, request: &Value) -> Result<Value, String> {
        let mut parts = serde_json::Map::new();
        let copy = &request["copy"];
        if !copy.is_null() {
            let source = self.named(copy).into_iter().next();
            let source = source.ok_or_else(|| format!("no object {copy} to copy"))?;
            let entity = self.world.ids[&source];
            for (kind, read, _) in &self.types {
                if let Some(value) = read(&self.world.ecs, entity) {
                    parts.insert(kind.clone(), value);
                }
            }
        }
        match &request["parts"] {
            Value::Null => {}
            Value::Object(given) => parts.extend(given.clone()),
            _ => return Err("`parts` must be an object, such as {\"Pos\": [0, 1, 0]}".into()),
        }
        if parts.is_empty() {
            return Err("`parts` or `copy` is required".into());
        }
        let id = self.world.spawn(());
        let entity = self.world.ids[&id];
        for (kind, value) in parts {
            let found = self.types.iter().find(|(name, ..)| *name == kind);
            let made = found
                .ok_or_else(|| format!("no registered component `{kind}`"))
                .and_then(|(_, _, codec)| {
                    (codec.set)(&mut self.world.ecs, entity, value)
                        .map_err(|e| format!("`{kind}`: {e}"))?;
                    self.world.changes.wrote(codec.id, id, true);
                    Ok(())
                });
            if let Err(error) = made {
                self.world.despawn(id);
                return Err(error);
            }
        }
        Ok(json!({"tick": self.world.tick, "id": id}))
    }

    /// Removes every object of the `name`, or the one of the `id`.
    pub(crate) fn despawn_live(&mut self, request: &Value) -> Result<Value, String> {
        let who = match &request["id"] {
            Value::Null => &request["name"],
            id => id,
        };
        let found = self.named(who);
        if found.is_empty() {
            return Err("no such object: give its `name` or `id`".into());
        }
        for &id in &found {
            self.world.despawn(id);
        }
        Ok(json!({"tick": self.world.tick, "despawned": found}))
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use serde_json::json;

    #[test]
    fn the_tool_makes_copies_and_removes_objects() {
        let mut g = Game::new().setup(|w| {
            w.spawn((Name("a".into()), Pos([1.0, 2.0, 3.0])));
        });
        g.handle(&json!({"op":"step","n":1}));
        let made = g.handle(&json!({"op":"spawn","copy":"a","parts":{"Name":"b"}}));
        let b = &g.handle(&json!({"op":"query","name":"b"}))["objects"][0];
        assert_eq!(
            (&b["id"], &b["Pos"]),
            (&made["id"], &json!([1.0, 2.0, 3.0]))
        );
        let wrong = g.handle(&json!({"op":"spawn","parts":{"Name":"c","Pos":"here"}}));
        assert!(wrong["error"].is_string());
        let all = g.handle(&json!({"op":"query"}));
        assert_eq!(
            all["objects"].as_array().unwrap().len(),
            2,
            "no half object"
        );
        g.handle(&json!({"op":"despawn","name":"b"}));
        assert!(g.handle(&json!({"op":"despawn","name":"b"}))["error"].is_string());
        assert!(g.handle(&json!({"op":"despawn"}))["error"].is_string());
    }
}
