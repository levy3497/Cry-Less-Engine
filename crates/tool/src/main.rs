//! MCP server over stdio. It stays up while the game is rebuilt underneath.
//! With arguments it is a command line, without the server.

use base64::Engine as _;
use cle::{Look, Session};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ServiceExt, schemars, tool, tool_router, transport::stdio};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Deserialize, schemars::JsonSchema)]
struct Page {
    /// A page the guide lists, such as `menus`. Leave it out for the guide itself.
    #[serde(default)]
    page: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Spawn {
    /// Registered components by name, such as {"Name": "box", "Pos": [0, 1, 0]}.
    #[serde(default)]
    parts: Option<serde_json::Map<String, Value>>,
    /// Start from the components of this object, by name; `parts` go over them.
    #[serde(default)]
    copy: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Despawn {
    /// Removes every object of this name.
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    id: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Keep {
    /// Letters, numbers, `-` or `_`.
    name: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Back {
    /// A state saved by `keep`; without it, this run.
    #[serde(default)]
    name: Option<String>,
    /// Stop at this tick.
    #[serde(default)]
    tick: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Project {
    /// Folder of the game, the one with its Cargo.toml.
    project: String,
    /// Build for release: slower to build, and the times of `profile` count.
    #[serde(default)]
    release: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Step {
    /// Fixed steps to advance; 60 are one second.
    n: u64,
    /// Stop early when this comes true: `door.Door.open=true`, `hero.Pos.1<0`
    /// (also `>`), or an event: `hit`, `enter`, `leave` or a text of `World::tell`.
    #[serde(default)]
    until: Option<String>,
    /// Fields to follow, such as `hero.Pos`: the reply lists each change.
    #[serde(default)]
    watch: Vec<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Profile {
    /// Fixed steps to measure.
    n: u64,
    /// Size of the frame measured, in pixels: that of the player's window. 960×540
    /// without it.
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Click {
    /// The text of the button or menu item.
    label: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Input {
    /// Keys and mouse buttons ("mouse1" left, "mouse2" right, "mouse3" middle) held
    /// from now on; an empty list releases all. Left out, they stay as they are.
    held: Option<Vec<String>>,
    /// Mouse movement in pixels, right and down, for the next step only.
    moved: Option<[f32; 2]>,
    /// Cursor position as fractions of the screen from the top left.
    cursor: Option<[f32; 2]>,
    /// Wheel notches for the next step only, positive away from the player.
    wheel: Option<f32>,
    /// Text typed into the menu field that has the keyboard. Keys such as "enter",
    /// "tab" and "backspace" go in `held`.
    text: Option<String>,
    /// Left stick of the controller, right and up, -1 to 1, until told again.
    /// Its buttons, such as "pad_south", go in `held`.
    left_stick: Option<[f32; 2]>,
    right_stick: Option<[f32; 2]>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Query {
    /// Only objects with this name.
    name: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Set {
    /// Every object with this name. Without it and `id`, the world is changed.
    name: Option<String>,
    /// One object.
    id: Option<u64>,
    /// Component and what is inside it, such as "Walker.speed", "Pos.1" or "Pos". Of
    /// the world: `sky`, `camera`, `shadows`, `passes` or what is inside, such as
    /// "sky.bloom", "sky.fog.end" or "camera.eye".
    field: String,
    /// The new value, as `query` shows it, or for the world as `describe`
    /// shows it.
    value: Value,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Shot {
    /// Draw help lines over the frame: colliders, paths and `World::line`.
    #[serde(default)]
    lines: bool,
    /// Show only the first object with this name, seen up close.
    name: Option<String>,
    /// Show only this object, seen up close.
    id: Option<u64>,
    /// Where the camera is, for this image only.
    eye: Option<[f32; 3]>,
    /// Where the camera looks, for this image only.
    target: Option<[f32; 3]>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Compare {
    /// One to eight images. Each is a list of changes as `set` takes them, such as
    /// [{"field": "sky.bloom", "value": 1}]; an empty list shows the game as it is.
    variations: Vec<Vec<Set>>,
    #[serde(flatten)]
    shot: Shot,
}

impl Set {
    fn request(&self) -> Value {
        json!({
            "op": "set", "name": self.name, "id": self.id, "field": self.field, "value": self.value,
        })
    }
}

impl Shot {
    fn request(&self) -> Value {
        json!({
            "lines": self.lines, "name": self.name, "id": self.id,
            "eye": self.eye, "target": self.target,
        })
    }
}

fn image(png: Vec<u8>) -> ContentBlock {
    ContentBlock::image(
        base64::engine::general_purpose::STANDARD.encode(png),
        "image/png",
    )
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Describe {
    /// Only what differs from the previous description.
    #[serde(default)]
    changes: bool,
    /// First object to list; take it from `next_offset`.
    #[serde(default)]
    offset: u64,
    /// Also `map`, the frame as rows of letters with `key` saying whose each is, and on
    /// each object `covers` (percent of the frame) and `shows` (percent of it not hidden).
    #[serde(default)]
    map: bool,
    /// List only what is in view.
    #[serde(default)]
    visible: bool,
}

#[derive(Clone, Default)]
struct Server(Arc<Mutex<Session>>);

impl Server {
    fn with(&self, f: impl FnOnce(&mut Session) -> Result<Value, String>) -> CallToolResult {
        let mut session = self.0.lock().unwrap_or_else(|e| e.into_inner());
        answer(f(&mut session))
    }
}

fn answer(result: Result<impl ToString, String>) -> CallToolResult {
    match result {
        Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
        Err(error) => CallToolResult::error(vec![ContentBlock::text(error)]),
    }
}

#[tool_router(server_handler)]
impl Server {
    #[tool(
        description = "Read this first: how to work with this tool and what a game can use from the engine. Without `page`, the guide and its list of pages; with `page`, one subject, to read before programming it"
    )]
    fn guide(&self, Parameters(p): Parameters<Page>) -> CallToolResult {
        answer(cle::guide(p.page.as_deref()))
    }

    #[tool(
        name = "new",
        description = "Create a small game that runs, in a new or empty folder"
    )]
    fn create(&self, Parameters(p): Parameters<Project>) -> CallToolResult {
        answer(cle::create(p.project.as_ref()))
    }

    #[tool(
        description = "Run the game's Rust tests (src/tests.rs), each played twice; says which failed and why"
    )]
    fn test(&self, Parameters(p): Parameters<Project>) -> CallToolResult {
        answer(cle::test(p.project.as_ref()))
    }

    #[tool(description = "Build for release and write dist/ with a folder and a .zip for players")]
    fn pack(&self, Parameters(p): Parameters<Project>) -> CallToolResult {
        answer(cle::pack(p.project.as_ref()))
    }

    #[tool(
        description = "Build a game and run it from the start, without a window. `build_s` is the seconds the build took"
    )]
    fn start(&self, Parameters(p): Parameters<Project>) -> CallToolResult {
        self.with(|s| {
            s.release = p.release;
            s.start(p.project.as_ref())
        })
    }

    #[tool(
        description = "Rebuild after a code change and replay input up to the same point. `build_s` is the seconds the build took"
    )]
    fn reload(&self) -> CallToolResult {
        self.with(Session::reload)
    }

    #[tool(
        description = "Advance the game by fixed steps. `overwritten` lists what `set` changed in the world and the game's code wrote over: change the code there"
    )]
    fn step(&self, Parameters(p): Parameters<Step>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "step", "n": p.n, "until": p.until, "watch": p.watch})))
    }

    #[tool(
        description = "Advance the game by fixed steps and tell the time of the steps and how many spiked, of each stage, of one frame and its GPU parts, and the video memory in use. For times that count, `start` with `release`"
    )]
    fn profile(&self, Parameters(p): Parameters<Profile>) -> CallToolResult {
        self.with(|s| {
            s.call(json!({"op": "profile", "n": p.n, "width": p.width, "height": p.height}))
        })
    }

    #[tool(
        description = "Click a button or menu item by its label; waits for it and advances the steps the click takes"
    )]
    fn click(&self, Parameters(p): Parameters<Click>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "click", "label": p.label})))
    }

    #[tool(description = "Set the keys and mouse buttons held down, move the mouse and type text")]
    fn input(&self, Parameters(p): Parameters<Input>) -> CallToolResult {
        self.with(|s| {
            s.call(json!({
                "op": "input", "held": p.held, "moved": p.moved, "cursor": p.cursor, "wheel": p.wheel,
                "text": p.text, "left_stick": p.left_stick, "right_stick": p.right_stick,
            }))
        })
    }

    #[tool(
        description = "Read what the camera sees as text: where each object is on screen, what is out of view, what changed, the menus with their buttons, which sounds play or just played, and the current `camera`, `sky`, `shadows` and `passes` as `set` takes them. With `map`, a picture in letters: what is ahead of what. Prefer it to shot"
    )]
    fn describe(&self, Parameters(p): Parameters<Describe>) -> CallToolResult {
        self.with(|s| {
            s.call(json!({
                "op": "describe", "changes": p.changes, "offset": p.offset,
                "map": p.map, "visible": p.visible
            }))
        })
    }

    #[tool(
        description = "Change a component of a running game, or the sky, camera, shadows and screen passes of its world, without rebuilding. The code does not change: reload repeats it, start drops it. When the game's code writes over a change of the world, `step` says so in `overwritten`"
    )]
    fn set(&self, Parameters(p): Parameters<Set>) -> CallToolResult {
        self.with(|s| s.call(p.request()))
    }

    #[tool(
        description = "Make an object in the running game, new or a copy. The code does not change"
    )]
    fn spawn(&self, Parameters(p): Parameters<Spawn>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "spawn", "parts": p.parts, "copy": p.copy})))
    }

    #[tool(description = "Remove objects from the running game, by name or id")]
    fn despawn(&self, Parameters(p): Parameters<Despawn>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "despawn", "name": p.name, "id": p.id})))
    }

    #[tool(
        description = "Keep this point of the game under a name, to come back with `back`. Stays on disk, in states/ of the game"
    )]
    fn keep(&self, Parameters(p): Parameters<Keep>) -> CallToolResult {
        self.with(|s| s.keep(&p.name))
    }

    #[tool(
        description = "Go back to a kept state, or to an earlier tick: the same input is played again, exactly. To try two ways from one point, `keep` it, try one, `keep` that, and `back` to the first"
    )]
    fn back(&self, Parameters(p): Parameters<Back>) -> CallToolResult {
        self.with(|s| s.back(p.name.as_deref(), p.tick))
    }

    #[tool(
        description = "Read again the files of resources/, and the engine's shaders, that changed on disk, with the game running"
    )]
    fn files(&self) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "files"})))
    }

    #[tool(
        description = "See the current frame as an image, with help lines if asked, or one object alone"
    )]
    fn shot(&self, Parameters(p): Parameters<Shot>) -> CallToolResult {
        let mut session = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match session.shot(p.request()) {
            Ok(png) => CallToolResult::success(vec![image(png)]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error)]),
        }
    }

    #[tool(
        description = "Try several looks at once: one image of each variation, a list of changes as `set` takes them that holds for that image only. The game stays as it was. The text before each image tells what was set, `changed` (percent of the pixels that differ from the game as it is) and `mean` (the mean color, `was` and `now`)"
    )]
    fn compare(&self, Parameters(p): Parameters<Compare>) -> CallToolResult {
        let lists = p.variations.iter();
        let lists = lists.map(|sets| sets.iter().map(Set::request).collect());
        let mut session = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let made = match session.compare(lists.collect(), p.shot.request()) {
            Ok(made) => made,
            Err(error) => return CallToolResult::error(vec![ContentBlock::text(error)]),
        };
        let failed = made.iter().all(Result::is_err);
        let mut blocks = vec![];
        for (i, one) in made.into_iter().enumerate() {
            match one {
                Ok((reply, png)) => {
                    blocks.push(ContentBlock::text(format!("{}: {reply}", i + 1)));
                    blocks.push(image(png));
                }
                Err(error) => {
                    blocks.push(ContentBlock::text(format!("{}: error: {error}", i + 1)));
                }
            }
        }
        if failed {
            return CallToolResult::error(blocks);
        }
        CallToolResult::success(blocks)
    }

    #[tool(description = "Read objects and their registered components")]
    fn query(&self, Parameters(p): Parameters<Query>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "query", "name": p.name})))
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [] => None,
        ["guide"] => Some(cle::guide(None)),
        ["guide", page] => Some(cle::guide(Some(page))),
        ["new", folder] => Some(cle::create(folder.as_ref())),
        ["test"] => Some(cle::test(".".as_ref())),
        ["test", folder] => Some(cle::test(folder.as_ref())),
        ["pack"] => Some(cle::pack(".".as_ref())),
        ["pack", folder] => Some(cle::pack(folder.as_ref())),
        ["cook", folder, from, to] => Some(cle::cook(folder.as_ref(), from, to)),
        ["describe", folder, ref words @ ..] => {
            Some(cle::look(folder.as_ref(), Look::Describe, words))
        }
        ["profile", folder, ref words @ ..] => {
            Some(cle::look(folder.as_ref(), Look::Profile, words))
        }
        ["shot", folder, image, ref words @ ..] => Some(cle::look(
            folder.as_ref(),
            Look::Shot(image.as_ref()),
            words,
        )),
        _ => Some(Err(
            "usage: cle guide [PAGE] | cle new FOLDER | cle test [FOLDER] | cle pack [FOLDER] | cle cook FOLDER MODEL.glb COOKED.glb | cle describe FOLDER [WORDS] | cle shot FOLDER FILE.png [WORDS] | cle profile FOLDER [WORDS]; without arguments, an MCP server".into(),
        )),
    };
    match result {
        None => {}
        Some(Ok(text)) => {
            println!("{text}");
            return Ok(());
        }
        Some(Err(text)) => {
            eprintln!("{text}");
            std::process::exit(1);
        }
    }
    Server::default().serve(stdio()).await?.waiting().await?;
    Ok(())
}
