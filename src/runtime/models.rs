//! Reusable models: mesh, finish and collider declared once, used by many objects.
//! The engine fills what a model implies and removes it again before writing.
use super::*;
use std::borrow::Cow;

pub const MAX_MODELS: usize = 64;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<String>,
    /// Palette entry of the environment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "collider"
    )]
    pub collider: Option<Collider>,
}

fn collider<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<Collider>, D::Error> {
    named(d).map(Some)
}

/// A physics body without its entity.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collider {
    pub kind: crate::physics::Kind,
    #[serde(deserialize_with = "named")]
    pub shape: crate::physics::Shape,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_m: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friction: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restitution: Option<f32>,
}

pub(super) fn models<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<std::collections::BTreeMap<String, Model>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Named(#[serde(deserialize_with = "named")] Model);
    Ok(std::collections::BTreeMap::<String, Named>::deserialize(d)?
        .into_iter()
        .map(|(name, model)| (name, model.0))
        .collect())
}

fn broken(field: String, cause: &str) -> Value {
    json!({"code":"invalid_model","cause":cause,"field":field,
        "action":"Declare the model, its mesh and finish; give mesh or model to an object, not both"})
}

impl State {
    /// Fills one object from its model. `at` names the object in errors.
    pub(super) fn apply_model(&self, object: &mut Object, at: &str) -> Result<()> {
        let Some(name) = &object.model else {
            return Ok(());
        };
        let model = self
            .models
            .get(name)
            .ok_or_else(|| broken(format!("{at}.model"), "Object names an unknown model"))?;
        if object.mesh.is_some() && !object.from_model {
            return Err(broken(
                format!("{at}.mesh"),
                "An object with a model cannot name a mesh",
            ));
        }
        object.mesh = model.mesh.clone();
        object.from_model = true;
        Ok(())
    }

    /// Derives meshes, finishes and colliders from the models. Safe to repeat.
    pub fn expand(&mut self) -> Result<()> {
        self.strip();
        if self.models.len() > MAX_MODELS {
            return Err(broken("models".into(), "At most 64 models"));
        }
        for (name, model) in &self.models {
            let at = |field: &str| format!("models.{name}.{field}");
            if !valid_id(name) {
                return Err(broken("models".into(), "Invalid model name"));
            }
            if let Some(mesh) = &model.mesh
                && !self.meshes.iter().any(|m| &m.id == mesh)
                && !self.resources.iter().any(|r| &r.mesh == mesh)
            {
                return Err(broken(at("mesh"), "Model names an unknown mesh"));
            }
            if let Some(finish) = &model.finish
                && !self
                    .environment
                    .as_ref()
                    .is_some_and(|e| e.palette.contains_key(finish))
            {
                return Err(broken(at("finish"), "Model names an unknown finish"));
            }
            if model.collider.is_some() && self.physics.is_none() {
                return Err(broken(at("collider"), "A collider needs the scene physics"));
            }
        }
        let mut objects = std::mem::take(&mut self.objects);
        let filled = objects
            .iter_mut()
            .enumerate()
            .try_for_each(|(i, object)| self.apply_model(object, &format!("objects[{i}]")));
        self.objects = objects;
        filled?;
        for object in &self.objects {
            let Some(model) = object.model.as_ref().map(|name| &self.models[name]) else {
                continue;
            };
            if let (Some(finish), Some(env)) = (&model.finish, &mut self.environment)
                && !env.assignments.contains_key(&object.id)
            {
                env.assignments.insert(object.id.clone(), finish.clone());
                env.derived.insert(object.id.clone());
            }
            // A collider the scene declares for the object replaces the model's.
            if let (Some(c), Some(physics)) = (&model.collider, &mut self.physics)
                && !physics.colliders.iter().any(|b| b.entity == object.id)
            {
                physics.colliders.push(crate::physics::Body {
                    from_model: true,
                    entity: object.id.clone(),
                    kind: c.kind,
                    shape: c.shape.clone(),
                    offset_m: c.offset_m.unwrap_or_default(),
                    enabled: true,
                    group: c.group.unwrap_or(1),
                    mask: c.mask.unwrap_or(u32::MAX),
                    mass_kg: c.mass_kg,
                    friction: c.friction,
                    restitution: c.restitution,
                });
            }
        }
        Ok(())
    }

    fn strip(&mut self) {
        for object in &mut self.objects {
            if std::mem::take(&mut object.from_model) {
                object.mesh = None;
            }
        }
        if let Some(env) = &mut self.environment {
            for id in std::mem::take(&mut env.derived) {
                env.assignments.remove(&id);
            }
        }
        if let Some(physics) = &mut self.physics {
            physics.colliders.retain(|b| !b.from_model);
        }
    }

    /// The scene as its author wrote it, for saving and for replies.
    pub fn stored(&self) -> Cow<'_, State> {
        if self.objects.iter().all(|o| o.model.is_none()) {
            return Cow::Borrowed(self);
        }
        let mut state = self.clone();
        state.strip();
        Cow::Owned(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = r#"{"schema":1,"state":{"id":"room",
        "camera":{"position":[0,5,8],"target":[0,0,0],"fov_y_degrees":45},
        "environment":{"floor":true,"palette":{"wood":{"rgb":[1,2,3],"cast":true,"receive":true}}},
        "physics":{"actor":"actor","speed_m_s":3,"colliders":[{"entity":"actor","kind":"kinematic","shape":{"type":"sphere","radius_m":0.4}}]},
        "meshes":[{"id":"cube","box":[1,1,1]}],
        "models":{"crate":{"mesh":"cube","finish":"wood","collider":{"kind":"dynamic","mass_kg":5,"shape":{"type":"box","half_extents_m":[0.5,0.5,0.5]}}}},
        "objects":[
          {"id":"actor","transform":{"position":[0,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}},
          {"id":"a","model":"crate","transform":{"position":[2,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}},
          {"id":"b","model":"crate","transform":{"position":[4,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}},
          {"id":"c","model":"crate","transform":{"position":[6,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}]}}"#;

    fn read(text: &str) -> std::result::Result<State, Value> {
        Runtime::read(text.as_bytes()).map(|r| r.state)
    }

    #[test]
    fn one_definition_serves_three_objects_and_saves_short() {
        let state = read(SCENE).unwrap();
        assert_eq!(state.physics.as_ref().unwrap().colliders.len(), 4);
        assert_eq!(state.environment.as_ref().unwrap().assignments["c"], "wood");
        assert_eq!(state.objects[3].mesh.as_deref(), Some("cube"));
        let stored = serde_json::to_value(state.stored()).unwrap();
        assert_eq!(stored["physics"]["colliders"].as_array().unwrap().len(), 1);
        assert_eq!(stored["objects"][1].get("mesh"), None);
        assert_eq!(stored["environment"]["assignments"], json!({}));
        let again = read(&json!({"schema":1,"state":stored}).to_string()).unwrap();
        assert!(again == state);
    }

    #[test]
    fn removing_and_adding_keeps_derived_parts_in_step() {
        let state = read(SCENE).unwrap();
        let ops: Vec<Operation> = serde_json::from_value(json!([
            {"op":"remove","id":"b"},
            {"op":"add","object":{"id":"d","model":"crate","transform":{"position":[8,0,0],"rotation_degrees":[0,0,0],"scale":[1,1,1]}}}
        ]))
        .unwrap();
        let next = state.edited(ops).unwrap();
        let ids: Vec<_> = next
            .physics
            .as_ref()
            .unwrap()
            .colliders
            .iter()
            .map(|b| b.entity.as_str())
            .collect();
        assert_eq!(ids, ["actor", "a", "c", "d"]);
        assert!(
            !next
                .environment
                .as_ref()
                .unwrap()
                .assignments
                .contains_key("b")
        );
    }

    #[test]
    fn an_instance_override_changes_only_that_instance_and_survives_saving() {
        let text = SCENE
            .replace(
                r#""palette":{"#,
                r#""assignments":{"b":"iron"},"palette":{"iron":{"rgb":[4,5,6]},"#,
            )
            .replace(
                r#""radius_m":0.4}}]"#,
                r#""radius_m":0.4}},{"entity":"b","kind":"static","shape":{"type":"sphere","radius_m":0.3}}]"#,
            );
        let state = read(&text).unwrap();
        let check = |state: &State| {
            let colliders = &state.physics.as_ref().unwrap().colliders;
            let kinds = |id| {
                colliders
                    .iter()
                    .filter(|b| b.entity == id)
                    .map(|b| b.kind)
                    .collect::<Vec<_>>()
            };
            assert!(kinds("a") == [crate::physics::Kind::Dynamic]);
            assert!(kinds("b") == [crate::physics::Kind::Static]);
            let finish = &state.environment.as_ref().unwrap().assignments;
            assert_eq!((&*finish["a"], &*finish["b"]), ("wood", "iron"));
        };
        check(&state);
        let saved = json!({"schema":1,"state":state.stored()}).to_string();
        check(&read(&saved).unwrap());
    }

    #[test]
    fn unknown_names_point_at_the_field() {
        for (from, to, field) in [
            (
                r#""id":"b","model":"crate""#,
                r#""id":"b","model":"box""#,
                "objects[2].model",
            ),
            (
                r#""mesh":"cube","#,
                r#""mesh":"ball","#,
                "models.crate.mesh",
            ),
            (
                r#""finish":"wood""#,
                r#""finish":"iron""#,
                "models.crate.finish",
            ),
            (
                r#""id":"b","model":"crate""#,
                r#""id":"b","model":"crate","mesh":"cube""#,
                "objects[2].mesh",
            ),
        ] {
            let error = read(&SCENE.replace(from, to)).err().expect(field);
            assert_eq!(error["code"], "invalid_model", "{error}");
            assert_eq!(error["field"], field);
        }
    }
}

#[cfg(test)]
mod default_tests {
    use super::*;

    const SCENE: &str = r#"{"schema":1,"state":{"id":"room",
        "camera":{"position":[0,5,8],"target":[0,0,0],"fov_y_degrees":45},
        "environment":{"floor":true,"palette":{"red":{"rgb":[1,2,3]}}},
        "objects":[{"id":"a"},{"id":"b","transform":{"scale":[2,2,2]}}]}}"#;

    #[test]
    fn omitted_values_stay_omitted_and_edits_keep_the_rest() {
        let state = Runtime::read(SCENE.as_bytes()).map(|r| r.state);
        let state = state.expect("short scene");
        assert!(state.objects[0].transform == Transform::default());
        let saved = serde_json::to_string(&state).unwrap();
        assert!(
            saved.contains(
                r#""objects":[{"id":"a"},{"id":"b","transform":{"scale":[2.0,2.0,2.0]}}]"#
            )
        );
        assert!(saved.contains(r#""red":{"rgb":[1,2,3]}"#));
        let op = serde_json::from_value(
            json!([{"op":"transform","id":"b","transform":{"position":[1,0,0]}}]),
        )
        .unwrap();
        let moved = state.edited(op).unwrap();
        assert_eq!(moved.objects[1].transform.position, [1., 0., 0.]);
        assert_eq!(moved.objects[1].transform.scale, [2.; 3]);
    }
}
