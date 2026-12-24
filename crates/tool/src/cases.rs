//! Expectations kept outside the game, in `tests/*.toml`. Each case starts a new
//! game, plays its steps and checks what `query` returns, and the menus and
//! sounds of `describe`. It runs twice: a different state after any step
//! means that the game cannot be replayed.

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
    /// Label of a menu item to press in the first step and release in the second.
    click: Option<String>,
    n: u64,
}

impl Step {
    fn valid(&self) -> bool {
        self.click.is_none() || (self.n >= 2 && self.cursor.is_none())
    }
}

/// About every object with this name, every menu item with this label or role,
/// every playing of this sound, or the game itself.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    object: Option<String>,
    menu: Option<String>,
    role: Option<String>,
    /// Its number, in the order that the game loaded them.
    sound: Option<u64>,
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
        let menu = self.menu.is_some() || self.role.is_some();
        let kinds = [self.object.is_some(), menu, self.sound.is_some()];
        let kinds = kinds.into_iter().filter(|k| *k).count();
        self.field.is_some() == compares
            && (compares || self.count.is_some())
            && (kinds == 1 || (kinds == 0 && self.count.is_none()))
    }

    /// What it is about, for messages, and all that matches.
    fn subject<'a>(&self, state: &'a Value) -> (String, Vec<&'a Value>) {
        let entries = |key: &str| state[key].as_array().into_iter().flatten();
        if let Some(name) = &self.object {
            let named = entries("objects").filter(|o| o["Name"] == *name.as_str());
            (name.clone(), named.collect())
        } else if let Some(sound) = self.sound {
            let same = entries("sounds").filter(|s| s["sound"] == sound);
            (format!("sound {sound}"), same.collect())
        } else if self.menu.is_some() || self.role.is_some() {
            let mut items = match &self.menu {
                Some(label) => labelled(state, label),
                None => entries("ui").collect(),
            };
            items.retain(|i| self.role.as_ref().is_none_or(|r| i["role"] == *r.as_str()));
            let name = [&self.role, &self.menu].map(|n| n.as_deref().unwrap_or_default());
            (format!("menu {}", name.join(" ").trim()), items)
        } else {
            ("game".into(), vec![state])
        }
    }

    /// What differs from the expected, one line each.
    fn failures(&self, state: &Value) -> Vec<String> {
        let (name, found) = self.subject(state);
        let mut failures = vec![];
        if let Some(count) = self.count
            && count != found.len()
        {
            failures.push(format!("{name}: expected {count}, found {}", found.len()));
        }
        let Some(field) = &self.field else {
            return failures;
        };
        if found.is_empty() {
            failures.push(format!("{name}.{field}: there is none"));
        }
        for object in found {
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

/// The menu items with this label, or else the plain texts that say it.
fn labelled<'a>(state: &'a Value, label: &str) -> Vec<&'a Value> {
    let items = || state["ui"].as_array().into_iter().flatten();
    let found: Vec<&Value> = items().filter(|i| i["label"] == label).collect();
    if !found.is_empty() {
        return found;
    }
    items()
        .filter(|i| i["role"] == "Label" && i["value"] == label)
        .collect()
}

/// The middle of a menu item, as `input` takes the cursor.
fn middle(seen: &Value, label: &str) -> Result<[f64; 2], String> {
    let mut items = labelled(seen, label);
    // Its title may repeat the text of a button.
    items.retain(|i| i["role"] != "Window");
    let [item] = items[..] else {
        let all = seen["ui"].as_array().into_iter().flatten();
        let has: Vec<&Value> = all.filter_map(|i| i.get("label")).collect();
        return Err(format!(
            "click `{label}`: {} items have this label; the labels are {}",
            items.len(),
            json!(has)
        ));
    };
    if item["disabled"] == true {
        return Err(format!("click `{label}`: it is disabled"));
    }
    let at = [0, 1].map(|axis| {
        let number = |v: &Value| v.as_f64().unwrap_or(f64::NAN);
        let rect = &item["rect"];
        (number(&rect[axis]) + number(&rect[axis + 2]) / 2.0) / number(&seen["frame"][axis])
    });
    if !at.iter().all(|v| (0.0..=1.0).contains(v)) {
        return Err(format!("click `{label}`: it is outside the screen"));
    }
    Ok(at)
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

/// The first step after which two runs differ: the nearest to the cause. The last
/// state is the end of the last step once more, with menus and sounds.
fn diverges(first: &[Value], second: &[Value]) -> Option<String> {
    let mut states = first.iter().zip(second).enumerate();
    let (i, difference) = states.find_map(|(i, (a, b))| Some((i, difference(a, b, "")?)))?;
    let step = (i + 1).min(first.len() - 1);
    Some(format!("not repeatable: in step {step}, {difference}"))
}

/// What `query` told after each step of the case, and at the end also the menus and
/// the sounds.
fn play(exe: &Path, project: &Path, case: &Case) -> Result<Vec<Value>, String> {
    let mut game = Game::spawn(exe, project)?;
    let mut states = vec![];
    for step in &case.steps {
        let mut input = json!({
            "op": "input", "held": step.held, "moved": step.moved, "cursor": step.cursor, "wheel": step.wheel,
            "text": step.text,
        });
        let mut n = step.n;
        if let Some(label) = &step.click {
            let seen = game.call(&json!({"op": "describe"}))?;
            input["cursor"] = json!(middle(&seen, label)?);
            let pressed = step.held.iter().map(String::as_str).chain(["mouse1"]);
            input["held"] = pressed.collect();
            game.call(&input)?;
            game.call(&json!({"op": "step", "n": 1}))?;
            input = json!({"op": "input", "held": step.held});
            n -= 1;
        }
        game.call(&input)?;
        game.call(&json!({"op": "step", "n": n}))?;
        states.push(game.call(&json!({"op": "query"}))?);
    }
    let mut state = game.call(&json!({"op": "query"}))?;
    let mut seen = game.call(&json!({"op": "describe"}))?;
    for key in ["ui", "sounds"] {
        state[key] = seen[key].take();
    }
    states.push(state);
    Ok(states)
}

fn run(exe: &Path, project: &Path, case: &Case) -> Vec<String> {
    let (first, second) = match (play(exe, project, case), play(exe, project, case)) {
        (Ok(first), Ok(second)) => (first, second),
        (Err(error), _) | (_, Err(error)) => return vec![error],
    };
    let mut failures: Vec<String> = case
        .expect
        .iter()
        .flat_map(|e| e.failures(&first[first.len() - 1]))
        .collect();
    failures.extend(diverges(&first, &second));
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
                    "{name}: each `expect` is about one of `object`, `menu` with or without `role`, or `sound`, and needs `count`, or `field` with `is`, `above` or `below`; about the game itself it has only `field`"
                ));
            }
            if !case.steps.iter().all(Step::valid) {
                return Err(format!(
                    "{name}: a step with `click` needs `n` of 2 or more and no `cursor`"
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
        let failures = run(&exe, project, case);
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
        ], "paused": true, "window": {"fullscreen": false}, "ui": menu()["ui"],
        "sounds": [{"sound": 1, "volume": 0.5}, {"sound": 0, "ended": 9}, {"sound": 1, "volume": 0.4}]});
        let expect: Expect = toml::from_str(expect).unwrap();
        assert!(expect.valid());
        expect.failures(&state)
    }

    fn menu() -> Value {
        json!({"frame": [200, 100], "ui": [
            {"role": "Window", "label": "Play", "rect": [0, 0, 200, 100]},
            {"role": "Button", "label": "Play", "rect": [20, 40, 40, 20]},
            {"role": "Label", "value": "Name", "rect": [0, 0, 10, 10]},
            {"role": "TextInput", "label": "Name", "value": "Ana", "rect": [0, 0, 10, 10]},
            {"role": "Label", "value": "Score", "rect": [180, 80, 20, 20]},
            {"role": "Button", "label": "Off", "disabled": true, "rect": [0, 0, 10, 10]},
            {"role": "Button", "label": "Twice", "rect": [0, 0, 10, 10]},
            {"role": "Button", "label": "Twice", "rect": [0, 20, 10, 10]},
            {"role": "Button", "label": "Far", "rect": [0, 300, 10, 10]},
        ]})
    }

    #[test]
    fn a_click_goes_to_the_middle_of_the_only_item_with_the_label() {
        assert_eq!(middle(&menu(), "Play"), Ok([0.2, 0.5]));
        assert_eq!(middle(&menu(), "Score"), Ok([0.95, 0.9]));
        for (label, message) in [
            ("Quit", "0 items have this label; the labels are [\"Play\""),
            ("Twice", "2 items"),
            ("Off", "disabled"),
            ("Far", "outside the screen"),
        ] {
            let error = middle(&menu(), label).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
        for (step, valid) in [
            ("click='Play'\nn=2", true),
            ("click='Play'\nn=1", false),
            ("click='Play'\nn=2\ncursor=[0.5,0.5]", false),
        ] {
            assert_eq!(
                toml::from_str::<Step>(step).unwrap().valid(),
                valid,
                "{step}"
            );
        }
    }

    #[test]
    fn a_run_that_differs_only_for_a_while_is_told_with_its_step() {
        let run = |xs: [i32; 4]| xs.map(|x| json!({"objects": [{"Name": "a", "x": x}]}));
        let same = run([1, 2, 3, 3]);
        assert_eq!(diverges(&same, &same), None);
        let told = |other| diverges(&same, &run(other)).unwrap();
        assert_eq!(
            told([1, 5, 3, 3]),
            "not repeatable: in step 2, objects.a.x was 2, then 5"
        );
        assert!(told([1, 2, 3, 4]).starts_with("not repeatable: in step 3, "));
    }

    #[test]
    fn conditions_say_what_was_expected_and_found() {
        for passes in [
            "object='a'\nfield='Pos.0'\nis=2.2",
            "object='a'\nfield='Life'\nis=3",
            "object='a'\nfield='Pos.2'\nis=3",
            "object='a'\nfield='Pos.2'\nabove=2\nbelow=4\ncount=2",
            "object='b'\ncount=0",
            "field='paused'\nis=true",
            "field='window.fullscreen'\nis=false",
            "menu='Play'\nrole='Button'\ncount=1",
            "menu='Play'\ncount=2",
            "menu='Name'\nfield='value'\nis='Ana'",
            "menu='Score'\nfield='value'\nis='Score'",
            "role='TextInput'\nfield='label'\nis='Name'",
            "sound=1\nfield='volume'\nabove=0.3\ncount=2",
            "sound=7\ncount=0",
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
            ("object='a'\ncount=1", "a: expected 1, found 2"),
            ("object='b'\nfield='Life'\nis=3", "b.Life: there is none"),
            (
                "object='a'\nfield='Pos.9'\nis=3",
                "a.Pos.9: not found; it has",
            ),
            (
                "field='paused'\nis=false",
                "game.paused: expected false, found true",
            ),
            (
                "menu='Name'\nfield='value'\nis='Eva'",
                "menu Name.value: expected \"Eva\", found \"Ana\"",
            ),
            (
                "menu='Quit'\nrole='Button'\ncount=1",
                "menu Button Quit: expected 1, found 0",
            ),
            (
                "sound=0\nfield='volume'\nabove=0",
                "sound 0.volume: not found; it has",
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
            "count=1",
            "menu='Play'",
            "object='a'\nmenu='Play'\ncount=1",
            "object='a'\nsound=1\ncount=1",
        ] {
            assert!(!toml::from_str::<Expect>(bad).unwrap().valid(), "{bad}");
        }
        assert!(toml::from_str::<Expect>("object='a'\nabov=3").is_err());
    }
}
