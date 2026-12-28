//! What the tool changes with the game running: objects made and removed, and the
//! world itself.

use crate::{Game, Id, Name, World, save::Undo};
use serde_json::{Value, from_value, json};

/// What `set` reaches in the world, and `describe` tells, under the names of its fields.
pub(crate) fn settings(w: &World) -> Value {
    plain(json!({"camera": w.camera, "passes": w.passes, "shadows": w.shadows, "sky": w.sky}))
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

/// How much of an image differs from another, in percent of its pixels. Not 0 even
/// for one pixel of a `shot`.
fn differs(a: &[u8], b: &[u8]) -> f64 {
    let pairs = a.chunks(4).zip(b.chunks(4));
    let other = pairs.filter(|(a, b)| a != b).count();
    let percent = other as f64 * 400.0 / a.len().max(1) as f64;
    (percent * 10_000.0).round() / 10_000.0
}

/// The mean color of an image, from 0 to 1.
fn mean(pixels: &[u8]) -> [f64; 3] {
    let count = (pixels.len() / 4).max(1) as f64;
    [0, 1, 2].map(|channel| {
        let sum: u64 = pixels.chunks(4).map(|p| u64::from(p[channel])).sum();
        (sum as f64 / count / 255.0 * 1000.0).round() / 1000.0
    })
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
                    "`{field}` is not in the world, which has `camera`, `passes`, `shadows` \
                     and `sky`; for a component, `name` or `id` is required"
                ),
            });
        };
        if !fits(value) {
            return Err(format!("`{field}`: a number is too large"));
        }
        let was = std::mem::replace(slot, value.clone());
        let (whole, w) = (all[head].take(), &mut self.world);
        let told = |e: serde_json::Error| format!("`{field}`: {e}");
        match head {
            "camera" => w.camera = from_value(whole).map_err(told)?,
            "passes" => {
                let passes: Vec<crate::ScreenPass> = from_value(whole).map_err(told)?;
                for (i, pass) in passes.iter().enumerate() {
                    crate::effect::check(&pass.code)
                        .map_err(|e| format!("`passes.{i}` does not compile: {e}"))?;
                }
                w.passes = passes;
            }
            "shadows" => w.shadows = from_value(whole).map_err(told)?,
            _ => w.sky = from_value(whole).map_err(told)?,
        }
        // This may also have changed what an earlier `set` left, as `sky` does to `sky.bloom`.
        let all = settings(w);
        self.live.insert(field.into(), Value::Null);
        for (field, value) in &mut self.live {
            *value = all.pointer(&pointer(field)).cloned().unwrap_or_default();
        }
        let mut reply =
            json!({"tick": w.tick, "field": field, "was": was, "now": self.live[field]});
        let idle = crate::describe::idle(w);
        if !idle.is_empty() {
            reply["warnings"] = json!(idle);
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

    /// `shot` with `set`, a list of changes for that image only: the game stays as it
    /// was, and so does what its next step sees. Tells how the image changed.
    pub(crate) fn shot_with(&mut self, request: &Value) -> Result<Value, String> {
        let before = self.picture(request)?;
        let w = &mut self.world;
        let (camera, sky, shadows, passes) = (w.camera, w.sky, w.shadows, w.passes.clone());
        let marks = std::mem::take(&mut w.changes.now);
        let live = self.live.clone();
        let mut undo = vec![];
        let made = self.picture_with(request, &mut undo);
        let w = &mut self.world;
        for undo in undo.into_iter().rev() {
            undo(&mut w.ecs);
        }
        (w.camera, w.sky, w.shadows, w.passes) = (camera, sky, shadows, passes);
        w.changes.now = marks;
        self.live = live;
        let (set, after) = made?;
        Ok(json!({
            "tick": self.world.tick,
            "set": set,
            "changed": differs(&before, &after),
            "mean": {"was": mean(&before), "now": mean(&after)},
        }))
    }

    /// Makes the changes, leaving in `undo` how to take them back, and draws.
    fn picture_with(
        &mut self,
        request: &Value,
        undo: &mut Vec<Undo>,
    ) -> Result<(Vec<Value>, Vec<u8>), String> {
        let mut done = vec![];
        for change in request["set"].as_array().into_iter().flatten() {
            let kind = change["field"].as_str().unwrap_or_default();
            let kind = kind.split('.').next();
            let who = match &change["id"] {
                Value::Null => &change["name"],
                id => id,
            };
            if let Some((.., codec)) = self.types.iter().find(|t| Some(t.0.as_str()) == kind) {
                for id in self.named(who) {
                    undo.push((codec.keep)(&self.world.ecs, self.world.ids[&id]));
                }
            }
            done.push(self.change(change)?);
        }
        Ok((done, self.picture(request)?))
    }

    /// The pixels of a `shot`, which also stays at its `path`.
    fn picture(&mut self, request: &Value) -> Result<Vec<u8>, String> {
        let shot = self.ops.iter_mut().find(|(name, _)| *name == "shot");
        let (_, run) = shot.ok_or("this game draws nothing")?;
        if let Some(error) = run(&mut self.world, request)["error"].as_str() {
            return Err(error.into());
        }
        let path = request["path"].as_str().unwrap_or_default();
        let png = std::fs::read(path).map_err(|e| format!("cannot read the image: {e}"))?;
        Ok(crate::light::decode(&png)?.rgba)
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
        set(&mut g, "passes", json!([{"code": effect}]));
        let w = &g.world;
        assert_eq!((w.sky.bloom, w.sky.fog.color), (0.8, [0.0, 1.0, 0.0]));
        assert_eq!((w.camera.eye, w.shadows), ([1.0, 2.0, 3.0], 30.0));
        assert_eq!(
            (w.camera.fov_degrees, w.passes[0].code.as_str()),
            (50.0, effect)
        );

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
            (
                "passes",
                json!([{"code": "fn effect() {}"}]),
                "does not compile",
            ),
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
    fn one_changed_pixel_of_a_frame_is_told() {
        let before = vec![0; 960 * 540 * 4];
        let mut after = before.clone();
        assert_eq!(super::differs(&before, &after), 0.0);
        after[5] = 1;
        assert_eq!(super::differs(&before, &after), 0.0002);
    }

    #[test]
    fn changes_for_one_image_leave_the_game_as_it_was() {
        // Draws one pixel: the sky, and in blue how far the object is.
        let mut g = Game::empty()
            .register::<Name>()
            .watch::<Pos>()
            .register::<Color>()
            .setup(|w| {
                w.spawn((Name("a".into()), Pos([0.0; 3])));
            })
            .op("shot", |w, request| {
                let [r, g, _] = w.sky.background;
                let pixel = [r, g, w.each::<Pos>()[0].1.0[0], 1.0].map(|v| (v * 255.0) as u8);
                let file = std::fs::File::create(request["path"].as_str().unwrap()).unwrap();
                let mut image = png::Encoder::new(file, 1, 1);
                image.set_color(png::ColorType::Rgba);
                let mut image = image.write_header().unwrap();
                image.write_image_data(&pixel).unwrap();
                json!({})
            });
        g.handle(&json!({"op":"step","n":2}));
        g.handle(&json!({"op":"set","field":"sky.bloom","value":0.5}));
        let path = std::env::temp_dir().join(format!("cle-with-{}.png", std::process::id()));
        let shot = |g: &mut Game, set: serde_json::Value| {
            let path = path.display().to_string();
            g.handle(&json!({"op":"shot","path":path,"set":set}))
        };
        let world = super::settings(&g.world);
        let objects = g.handle(&json!({"op":"query"}));
        let reply = shot(
            &mut g,
            json!([
                {"field": "sky.background", "value": [1, 0, 0]},
                {"field": "sky.bloom", "value": 2},
                {"name": "a", "field": "Pos.0", "value": 1},
                {"name": "a", "field": "Color", "value": [1, 1, 1]},
                {"name": "a", "field": "Name", "value": "b"},
                {"name": "b", "field": "Pos.1", "value": 5},
            ]),
        );
        assert_eq!(reply["changed"], 100.0, "{reply}");
        let mean = json!({"was": [0.0, 0.0, 0.0], "now": [1.0, 0.0, 1.0]});
        assert_eq!(reply["mean"], mean);
        assert_eq!(reply["set"].as_array().unwrap().len(), 6);
        // What came before a wrong change is taken back too.
        let wrong = json!([
            {"name": "a", "field": "Pos.0", "value": 1},
            {"field": "sky.blom", "value": 1},
        ]);
        assert!(shot(&mut g, wrong)["error"].is_string());
        assert_eq!(shot(&mut g, json!([]))["changed"], 0.0);
        let _ = std::fs::remove_file(&path);

        assert_eq!(super::settings(&g.world), world);
        assert_eq!(g.handle(&json!({"op":"query"})), objects);
        let next = g.handle(&json!({"op":"step","n":1}));
        assert!(next["overwritten"].is_null(), "{next}");
        assert!(g.world.changed::<Pos>().is_empty());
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
