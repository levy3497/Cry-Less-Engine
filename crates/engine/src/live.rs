//! What the tool changes with the game running: objects made and removed, and the
//! world itself.

use crate::{Game, Id, Name, World};
use serde_json::{Value, from_value, json};

/// What `set` reaches in the world, and `describe` tells, under the names of its fields.
pub(crate) fn settings(w: &World) -> Value {
    plain(json!({"camera": w.camera, "effect": w.effect, "shadows": w.shadows, "sky": w.sky}))
}

/// Every `f32` as it is written in the code: 0.8, not 0.800000011920929. It reads
/// back as the same `f32`.
fn plain(value: Value) -> Value {
    match value {
        Value::Number(n) => {
            let short = (n.as_f64().unwrap_or_default() as f32).to_string();
            json!(short.parse::<f64>().unwrap_or_default())
        }
        Value::Array(list) => list.into_iter().map(plain).collect(),
        Value::Object(map) => map.into_iter().map(|(k, v)| (k, plain(v))).collect(),
        other => other,
    }
}

/// Whether every number is finite as an `f32`.
fn fits(value: &Value) -> bool {
    match value {
        Value::Number(n) => n.as_f64().is_some_and(|n| (n as f32).is_finite()),
        Value::Array(list) => list.iter().all(fits),
        Value::Object(map) => map.values().all(fits),
        _ => true,
    }
}

/// `sky.fog.end` as a JSON pointer.
fn pointer(field: &str) -> String {
    format!("/{}", field.replace('.', "/"))
}

impl Game {
    /// `set` without an object. A value that does not serve changes nothing.
    pub(crate) fn change_world(&mut self, field: &str, value: &Value) -> Result<Value, String> {
        let head = field.split('.').next().unwrap_or_default();
        let at = pointer(field);
        let mut all = settings(&self.world);
        let Some(slot) = all.pointer_mut(&at) else {
            return Err(match all[head].as_object() {
                Some(has) => {
                    let has: Vec<&str> = has.keys().map(String::as_str).collect();
                    format!("`{field}` does not exist; `{head}` has {}", has.join(", "))
                }
                None => format!(
                    "`{field}` is not in the world, which has `camera`, `effect`, `shadows` \
                     and `sky`; for a component, `name` or `id` is required"
                ),
            });
        };
        if !fits(value) {
            return Err(format!("`{field}`: a number is too large"));
        }
        if let ("effect", Some(source)) = (field, value.as_str()) {
            crate::effect::check(source).map_err(|e| format!("`effect` does not compile: {e}"))?;
        }
        let was = std::mem::replace(slot, value.clone());
        let (whole, w) = (all[head].take(), &mut self.world);
        match head {
            "camera" => from_value(whole).map(|new| w.camera = new),
            "effect" => from_value(whole).map(|new| w.effect = new),
            "shadows" => from_value(whole).map(|new| w.shadows = new),
            _ => from_value(whole).map(|new| w.sky = new),
        }
        .map_err(|e| format!("`{field}`: {e}"))?;
        // This may also have changed what an earlier `set` left, as `sky` does to `sky.bloom`.
        let all = settings(w);
        self.live.insert(field.into(), Value::Null);
        for (field, value) in &mut self.live {
            *value = all.pointer(&pointer(field)).cloned().unwrap_or_default();
        }
        let mut reply =
            json!({"tick": w.tick, "field": field, "was": was, "now": self.live[field]});
        if crate::describe::effects_off(w) {
            reply["warnings"] = json!([{"code": "effects_off"}]);
        }
        Ok(reply)
    }

    /// At the end of a step: what `set` left in the world and is no longer there was
    /// written over by the game, or by a save that it loaded. Told once for each `set`.
    pub(crate) fn notice_overwritten(&mut self) {
        if self.live.is_empty() {
            return;
        }
        let (all, tick) = (settings(&self.world), self.world.tick);
        self.live.retain(|field, set| {
            let now = all.pointer(&pointer(field));
            let kept = now == Some(set);
            if !kept {
                let row = json!({"field": field, "tick": tick, "set": set, "now": now});
                self.overwritten.push(row);
            }
            kept
        });
    }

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
    fn the_tool_sets_the_world_and_a_bad_value_changes_nothing() {
        let mut g = Game::new().setup(lit);
        let set = |g: &mut Game, field: &str, value: serde_json::Value| {
            g.handle(&json!({"op":"set","field":field,"value":value}))
        };
        let reply = set(&mut g, "sky.bloom", json!(0.8));
        assert_eq!(
            (&reply["was"], &reply["now"]),
            (&json!(0.0), &json!(0.8)),
            "{reply}"
        );
        let told = reply["warnings"].to_string().contains("effects_off");
        assert_eq!(told, !cfg!(feature = "effects"), "{reply}");
        set(&mut g, "sky.fog.color.1", json!(1));
        set(&mut g, "camera.eye", json!([1, 2, 3]));
        set(&mut g, "shadows", json!(30));
        let effect = "fn effect(uv: vec2f) -> vec3f { return color(uv); }";
        set(&mut g, "effect", json!(effect));
        let w = &g.world;
        assert_eq!((w.sky.bloom, w.sky.fog.color), (0.8, [0.0, 1.0, 0.0]));
        assert_eq!((w.camera.eye, w.shadows), ([1.0, 2.0, 3.0], 30.0));
        assert_eq!((w.camera.fov_degrees, w.effect.as_str()), (50.0, effect));

        // `describe` tells the same values under the same names.
        let before = super::settings(&g.world);
        let told = g.handle(&json!({"op":"describe"}));
        for (field, value) in before.as_object().unwrap() {
            assert_eq!(&told[field], value);
        }
        assert_eq!(told["sky"]["bloom"], json!(0.8));
        for (field, value, why) in [
            ("sky.blom", json!(1), "background, bloom"),
            ("Pos", json!([0, 0, 0]), "`name` or `id`"),
            ("effect", json!("fn effect() {}"), "does not compile"),
            ("sky.bloom", json!("much"), "expected f32"),
            ("sky.bloom", json!(1e300), "too large"),
            ("sky.bloom", json!(null), "expected f32"),
            ("sky.smooth", json!(1), "expected a boolean"),
            ("sky.sun", json!([1, 2]), "length 2"),
            ("camera", json!({"eye": [0, 0, 0]}), "missing field"),
        ] {
            let error = set(&mut g, field, value)["error"].to_string();
            assert!(error.contains(why), "{field}: {error}");
        }
        assert_eq!(super::settings(&g.world), before);
    }

    #[test]
    fn a_step_tells_once_what_the_game_wrote_over() {
        let mut g = Game::new().setup(lit).tick(|w| {
            if w.tick() > 1 {
                w.sky.bloom = 0.2;
            }
        });
        let mut ask = |request| g.handle(&request);
        ask(json!({"op":"set","field":"sky.bloom","value":0.8}));
        ask(json!({"op":"set","field":"sky.contact","value":1}));
        let step = json!({"op":"step","n":1});
        assert!(ask(step.clone())["overwritten"].is_null());
        assert_eq!(
            ask(step.clone())["overwritten"],
            json!([{"field": "sky.bloom", "tick": 2, "set": 0.8, "now": 0.2}])
        );
        assert!(ask(step.clone())["overwritten"].is_null());
        // A later `set` of the tool is not the game's doing.
        ask(json!({"op":"set","field":"sky.contact","value":2}));
        ask(json!({"op":"set","field":"sky.contact","value":3}));
        assert!(ask(step)["overwritten"].is_null());
    }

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
