<div align="center">
  <img src="assets/logo.png" alt="Cry Less Engine logo" width="180">
  <h1>CRY LESS ENGINE</h1>
  <p><strong>Less engine. More game.</strong></p>
  <p>A general-purpose Rust game engine for games programmed by AI agents.</p>
</div>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-stable-D94E28?style=flat-square&logo=rust&logoColor=F4F6F8" alt="Rust stable">
  <img src="https://img.shields.io/badge/OS-Windows%20%26%20Linux-121417?style=flat-square&labelColor=121417&color=D94E28" alt="Windows and Linux">
  <img src="https://img.shields.io/badge/License-MIT-F4F6F8?style=flat-square&labelColor=121417&color=D94E28" alt="MIT License">
  <a href="https://github.com/levy3497/Cry-Less-Engine/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/levy3497/Cry-Less-Engine/ci.yml?branch=next&style=flat-square&label=next%20build&color=D94E28" alt="Development build status"></a>
</p>

[Try it](#try-it) · [Contribute](CONTRIBUTING.md) · [Guide for the agent](crates/tool/README.md) · [Roadmap](docs/project/roadmap.md)

## Why Cry Less?

A game is a Rust program that uses the engine as a library. There is no scene file, script language or editor: an AI agent writes the code, and the compiler tells it what is wrong. The `cle` tool builds the game, runs it without a window and answers in text: where each object is on screen, what changed, what plays, which menus are open. Images are there for when appearance is the question. The same input always gives the same game, so a test can play it from start to end.

The project is in early alpha. Interfaces and saved games may break between versions.

## Try it

Install stable Rust and the native dependencies in the [installation guide](docs/guides/installation.md), then play the demo:

```sh
git clone --branch next https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
cargo run --locked -p cle-demo
```

WASD walks, space jumps and Esc opens the pause menu. To create a game of your own:

```sh
cargo run --locked -p cle -- new ../my-game
```

Then connect your agent to `cle` and hand it the [guide](crates/tool/README.md).

## Contribute

Fork, change, open a pull request against `next`: [CONTRIBUTING](CONTRIBUTING.md) has the steps on one page and a list of [things to pick up](CONTRIBUTING.md#what-to-pick-up). You can work with any AI agent or by hand, and you do not need to open an issue first for a small change.

No code needed: a reproducible bug, or a note that the build and the demo worked on your computer, is valuable: send [test feedback](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=test_feedback.md) or a [bug report](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=bug_report.md). Keep machine-specific details private.

## What works today?

- **World:** entities and components, a fixed step of 60 per second, exact replay, saved games and repeatable random numbers.
- **Physics:** solids, bodies, walkers that climb steps, sensors, collision groups, contacts with their impulse, rays and sweeps, on Rapier.
- **Graphics:** GLB models with skeletal animation, textures and cutouts, materials, normal maps, a sun with shadows, lamps and spot lights, sky and weather, particles, decals and beams, image effects, your own shaders and terrain with levels of detail, on wgpu.
- **Menus and text:** egui widgets, listed as text for the agent.
- **Enemies:** paths around obstacles, over stairs and terrain.
- **Sound, keyboard, mouse and controller,** pause, volume and full screen.
- **Large worlds:** regions built and erased as the camera moves, joints and ragdolls.
- **The `cle` tool:** an MCP server and a command line that create, run, inspect, test and package a game.

These foundations have explicit limits, listed in [ADR 0063](docs/decisions/0063-rewrite-for-agents.md). CI builds and tests on Windows and Linux and opens a real window on Wayland and X11 with software Vulkan. Physical GPUs and audio devices still need testing by people.

`next` tracks development; `main` holds versions promoted by the maintainer. Read the documentation from the branch you use.

## Documentation

[Installation](docs/guides/installation.md) · [Development](docs/guides/development.md) · [Architecture](docs/project/architecture.md) · [Decisions](docs/decisions/README.md) · [Contributing](CONTRIBUTING.md) · [Full index](docs/README.md)

## License

[MIT](LICENSE). Contributions are welcome.
