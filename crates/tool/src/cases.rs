//! Expectations kept outside the game, in `tests/*.toml`. Each case starts a new
//! game, plays its steps and checks what `query` returns. It runs twice: a
//! different final state means that the game cannot be replayed.

use crate::{Game, build};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    case: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    steps: Vec<Step>,
    expect: Vec<Expect>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    /// Keys and mouse buttons held only during these steps.
    #[serde(default)]
    held: Vec<String>,
    /// The mouse, as in the `input` request.
    moved: Option<[f32; 2]>,
    cursor: Option<[f32; 2]>,
    wheel: Option<f32>,
    text: Option<String>,
    n: u64,
}

/// About every object with this name.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    object: String,
    /// Component and what is inside it, such as `Pos.2`.
    field: Option<String>,
    is: Option<Value>,
    above: Option<f64>,
    below: Option<f64>,
    count: Option<usize>,
}

impl Expect {
    fn valid(&self) -> bool {
        let compares = self.is.is_some() || self.above.is_some() || self.below.is_some();
        self.field.is_some() == compares && (compares || self.count.is_some())
    }

    /// What differs from the expected, one line each.
    fn failures(&self, state: &Value) -> Vec<String> {
        let name = &self.object;
        let objects: Vec<&Value> = state["objects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|o| o["Name"] == *name.as_str())
            .collect();
        let mut failures = vec![];
        if let Some(count) = self.count
            && count != objects.len()
        {
            failures.push(format!(
                "{name}: expected {count} objects, found {}",
                objects.len()
            ));
        }
        let Some(field) = &self.field else {
            return failures;
        };
        if objects.is_empty() {
            failures.push(format!("{name}.{field}: no object has this name"));
        }
        for object in objects {
            let Some(found) = look(object, field) else {
                let has: Vec<&String> = object
                    .as_object()
                    .into_iter()
                    .flat_map(|o| o.keys())
                    .collect();
                failures.push(format!("{name}.{field}: not found; it has {has:?}"));
                continue;
            };
            let mut expect = |ok: bool, wanted: String| {
                if !ok {
                    failures.push(format!("{name}.{field}: expected {wanted}, found {found}"));
                }
            };
            if let Some(value) = &self.is {
                expect(same(value, found), value.to_string());
            }
            if let Some(limit) = self.above {
                expect(
                    found.as_f64().is_some_and(|v| v > limit),
                    format!("above {limit}"),
                );
            }
            if let Some(limit) = self.below {
                expect(
                    found.as_f64().is_some_and(|v| v < limit),
                    format!("below {limit}"),
                );
            }
        }
        failures
    }
}

fn look<'a>(object: &'a Value, field: &str) -> Option<&'a Value> {
    field.split('.').try_fold(object, |value, key| match value {
        Value::Array(items) => items.get(key.parse::<usize>().ok()?),
        _ => value.get(key),
    })
}

/// Games store `f32`, so 2.2 in a case has to equal 2.200000047 from the game.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) if x.is_f64() || y.is_f64() => {
            x.as_f64().map(|v| v as f32) == y.as_f64().map(|v| v as f32)
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, x)| y.get(k).is_some_and(|y| same(x, y)))
        }
        _ => a == b,
    }
}

/// The first place where two runs differ.
fn difference(a: &Value, b: &Value, at: &str) -> Option<String> {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            x.iter().zip(y).enumerate().find_map(|(i, (x, y))| {
                let label = x["Name"].as_str().map_or(i.to_string(), str::to_owned);
                difference(x, y, &format!("{at}.{label}"))
            })
        }
        (Value::Object(x), Value::Object(y)) if x.keys().eq(y.keys()) => x
            .iter()
            .find_map(|(key, x)| difference(x, &y[key], &format!("{at}.{key}"))),
        _ => (a != b).then(|| format!("{} was {a}, then {b}", at.trim_start_matches('.'))),
    }
}

fn play(exe: &Path, case: &Case) -> Result<Value, String> {
    let mut game = Game::spawn(exe)?;
    for step in &case.steps {
        game.call(&json!({
            "op": "input", "held": step.held, "moved": step.moved, "cursor": step.cursor, "wheel": step.wheel,
            "text": step.text,
        }))?;
        game.call(&json!({"op": "step", "n": step.n}))?;
    }
    game.call(&json!({"op": "query"}))
}

fn run(exe: &Path, case: &Case) -> Vec<String> {
    let (first, second) = match (play(exe, case), play(exe, case)) {
        (Ok(first), Ok(second)) => (first, second),
        (Err(error), _) | (_, Err(error)) => return vec![error],
    };
    let mut failures: Vec<String> = case
        .expect
        .iter()
        .flat_map(|e| e.failures(&first))
        .collect();
    if let Some(difference) = difference(&first, &second, "") {
        failures.push(format!("not repeatable: {difference}"));
    }
    failures
}

fn load(project: &Path) -> Result<Vec<(String, Case)>, String> {
    let folder = project.join("tests");
    let mut paths: Vec<_> = std::fs::read_dir(&folder)
        .map_err(|e| format!("cannot read tests/: {e}"))?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "toml"))
        .collect();
    paths.sort();
    let mut cases = vec![];
    for path in paths {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{file}: {e}"))?;
        let read: File = toml::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        for case in read.case {
            let name = format!("{file}: {}", case.name);
            if case.expect.is_empty() || !case.expect.iter().all(Expect::valid) {
                return Err(format!(
                    "{name}: each `expect` needs `count`, or `field` with `is`, `above` or `below`"
                ));
            }
            cases.push((name, case));
        }
    }
    if cases.is_empty() {
        return Err("there are no cases; write them in tests/*.toml".into());
    }
    Ok(cases)
}

/// Runs every case. The error lists what failed.
pub fn test(project: &Path) -> Result<String, String> {
    let cases = load(project)?;
    let exe = build(project, |_| {})?;
    let mut report = String::new();
    let mut failed = 0;
    for (name, case) in &cases {
        let failures = run(&exe, case);
        report += &format!(
            "{} {name}\n",
            if failures.is_empty() { "ok  " } else { "FAIL" }
        );
        for failure in &failures {
            report += &format!("     {failure}\n");
        }
        failed += usize::from(!failures.is_empty());
    }
    report += &format!("{} passed, {failed} failed", cases.len() - failed);
    if failed == 0 { Ok(report) } else { Err(report) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failures(expect: &str) -> Vec<String> {
        let state = json!({"objects": [
            {"id": 1, "Name": "a", "Pos": [f64::from(2.2f32), 0.0, 3.0], "Life": 3},
            {"id": 2, "Name": "a", "Pos": [f64::from(2.2f32), 1.0, 3.0], "Life": 3},
        ]});
        let expect: Expect = toml::from_str(expect).unwrap();
        assert!(expect.valid());
        expect.failures(&state)
    }

    #[test]
    fn conditions_say_what_was_expected_and_found() {
        for passes in [
            "object='a'\nfield='Pos.0'\nis=2.2",
            "object='a'\nfield='Life'\nis=3",
            "object='a'\nfield='Pos.2'\nis=3",
            "object='a'\nfield='Pos.2'\nabove=2\nbelow=4\ncount=2",
            "object='b'\ncount=0",
        ] {
            assert_eq!(failures(passes), [""; 0], "{passes}");
        }
        for (fails, message) in [
            (
                "object='a'\nfield='Pos.1'\nabove=0.5",
                "a.Pos.1: expected above 0.5, found 0.0",
            ),
            (
                "object='a'\nfield='Life'\nis=4",
                "a.Life: expected 4, found 3",
            ),
            ("object='a'\ncount=1", "a: expected 1 objects, found 2"),
            (
                "object='b'\nfield='Life'\nis=3",
                "b.Life: no object has this name",
            ),
            (
                "object='a'\nfield='Pos.9'\nis=3",
                "a.Pos.9: not found; it has",
            ),
        ] {
            assert!(
                failures(fails)[0].starts_with(message),
                "{:?}",
                failures(fails)
            );
        }
    }

    #[test]
    fn a_condition_that_checks_nothing_is_refused() {
        for bad in [
            "object='a'",
            "object='a'\nfield='Pos'",
            "object='a'\nis=3\ncount=1",
        ] {
            assert!(!toml::from_str::<Expect>(bad).unwrap().valid(), "{bad}");
        }
        assert!(toml::from_str::<Expect>("object='a'\nabov=3").is_err());
    }
}
