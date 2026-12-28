## Saving

```rust
use cryless::{Game, World};

fn keys(w: &mut World) {
    if w.just_pressed("k") {
        w.save("slot-1"); // at the end of this step
    }
    if w.just_pressed("l") {
        w.load("slot-1");
    }
    if let Some(error) = w.save_error() {
        eprintln!("{error}"); // of the last request; the game goes on as it was
    }
}

fn game() -> Game {
    Game::new().saves("my-game").tick(keys) // the folder name: never change it
}
```

Physics goes along: the loaded game goes on the same as the one that continued (velocity, spin, contacts).

It saves components and globals (all registered, or it fails), the changes the next step will read, the camera, the sky, gravity, randomness and the looped music (with `Sound::resume`, every sound, from where it was).

`w.has_save("slot-1")`, in a `tick`, tells whether the save exists, to show "Continue".

`Game::new().saves("my-game").options::<Options>()` remembers the master volume, full screen and the global `Options` (yours: keys, difficulty; needs `Default`). Saves do not touch them; the tool and tests do not write to disk.

An old file still loads when the game changes: a removed field is ignored, and a new field comes in as 0 (or empty) if it has `#[serde(default)]` or is an `Option`. Without that, `save_error` says which. Removing or renaming a component refuses the file; to rename a field, use `#[serde(alias = "old_name")]`.

For any other change (a type, a meaning, a component renamed, split in fields or removed), give the game a version and rewrite the old saves:

```rust
use cryless::Game;
use serde_json::{Value, json};

/// `from` is the version of the file: 0 for one made before this call existed.
fn upgrade(from: u32, name: &mut String, value: &mut Value) {
    match (from, name.as_str()) {
        (0, "Life") => *value = json!({ "now": value["points"], "most": 100 }),
        (0, "Unused") => name.clear(), // dropped
        _ => {}
    }
}

fn versioned(game: Game) -> Game {
    game.save_version(1, upgrade)
}
```

Raise the number with each change and keep the older arms. Two fields of the same type that swap places in a tuple struct are only caught this way.
