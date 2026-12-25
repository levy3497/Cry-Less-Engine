//! The demo's enemy, judged from outside the game.

use cle::Session;
use serde_json::{Value, json};
use std::path::Path;

fn enemy(session: &mut Session) -> Value {
    let query = json!({"op": "query", "name": "enemy"});
    session.call(query).unwrap()["objects"][0].clone()
}

#[test]
fn the_enemy_passes_the_gate_only_when_it_opens() {
    crate::share_build();
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo");
    let mut session = Session::default();
    session.start(&demo).unwrap();
    session.call(json!({"op": "step", "n": 200})).unwrap();
    let waiting = enemy(&mut session);
    assert!(waiting["Pos"][2].as_f64().unwrap() > 5.5, "{waiting}");
    assert_eq!(waiting["Follow"]["path"], json!([]));

    session.call(json!({"op": "input", "held": ["w"]})).unwrap();
    session.call(json!({"op": "step", "n": 45})).unwrap();
    session.call(json!({"op": "input", "held": []})).unwrap();
    session.call(json!({"op": "step", "n": 90})).unwrap();
    let coming = enemy(&mut session);
    assert!(coming["Pos"][2].as_f64().unwrap() < 4.5, "{coming}");
    assert_ne!(coming["Follow"]["path"], json!([]));

    // Another process, the same recorded input.
    session.reload().unwrap();
    assert_eq!(enemy(&mut session), coming);
}
