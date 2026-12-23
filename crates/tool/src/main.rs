//! MCP server over stdio. It stays up while the game is rebuilt underneath.

use base64::Engine as _;
use cle::Session;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ServiceExt, schemars, tool, tool_router, transport::stdio};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

#[derive(Deserialize, schemars::JsonSchema)]
struct Start {
    /// Folder of the game, the one with its Cargo.toml.
    project: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Step {
    /// Fixed steps to advance; 60 are one second.
    n: u64,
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
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Query {
    /// Only objects with this name.
    name: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Describe {
    /// Only what differs from the previous description.
    #[serde(default)]
    changes: bool,
    /// First object to list; take it from `next_offset`.
    #[serde(default)]
    offset: u64,
}

#[derive(Clone, Default)]
struct Server(Arc<Mutex<Session>>);

impl Server {
    fn with(&self, f: impl FnOnce(&mut Session) -> Result<Value, String>) -> CallToolResult {
        let mut session = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match f(&mut session) {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error)]),
        }
    }
}

#[tool_router(server_handler)]
impl Server {
    #[tool(description = "Build a game and run it from the start, without a window")]
    fn start(&self, Parameters(p): Parameters<Start>) -> CallToolResult {
        self.with(|s| s.start(p.project.as_ref()))
    }

    #[tool(description = "Rebuild after a code change and replay input up to the same point")]
    fn reload(&self) -> CallToolResult {
        self.with(Session::reload)
    }

    #[tool(description = "Advance the game by fixed steps")]
    fn step(&self, Parameters(p): Parameters<Step>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "step", "n": p.n})))
    }

    #[tool(description = "Set the keys and mouse buttons held down, and move the mouse")]
    fn input(&self, Parameters(p): Parameters<Input>) -> CallToolResult {
        self.with(|s| {
            s.call(json!({
                "op": "input", "held": p.held, "moved": p.moved, "cursor": p.cursor, "wheel": p.wheel,
            }))
        })
    }

    #[tool(
        description = "Read what the camera sees as text: where each object is on screen, what is out of view, what changed, and which sounds play or just played. Prefer it to shot"
    )]
    fn describe(&self, Parameters(p): Parameters<Describe>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "describe", "changes": p.changes, "offset": p.offset})))
    }

    #[tool(description = "See the current frame as an image")]
    fn shot(&self) -> CallToolResult {
        let mut session = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match session.shot() {
            Ok(png) => CallToolResult::success(vec![ContentBlock::image(
                base64::engine::general_purpose::STANDARD.encode(png),
                "image/png",
            )]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error)]),
        }
    }

    #[tool(description = "Read objects and their registered components")]
    fn query(&self, Parameters(p): Parameters<Query>) -> CallToolResult {
        self.with(|s| s.call(json!({"op": "query", "name": p.name})))
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    Server::default().serve(stdio()).await?.waiting().await?;
    Ok(())
}
