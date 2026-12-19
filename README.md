<div align="center">
  <img src="assets/logo.png" alt="Cry Less Engine logo" width="180">
  <h1>CRY LESS ENGINE</h1>
  <p><strong>Less engine. More game.</strong></p>
  <p>A general-purpose Rust game engine with structured tools for developers and AI agents.</p>
</div>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-stable-D94E28?style=flat-square&logo=rust&logoColor=F4F6F8" alt="Rust stable">
  <img src="https://img.shields.io/badge/OS-Windows%20%26%20Linux-121417?style=flat-square&labelColor=121417&color=D94E28" alt="Windows and Linux">
  <img src="https://img.shields.io/badge/License-MIT-F4F6F8?style=flat-square&labelColor=121417&color=F4F6F8" alt="MIT License">
  <a href="https://github.com/levy3497/Cry-Less-Engine/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/levy3497/Cry-Less-Engine/ci.yml?style=flat-square&label=build&color=D94E28" alt="Build status"></a>
</p>

## Project status

Cry Less Engine is in early alpha. The default branch includes the Orbit demo, JSON scene loading and editing, and a local MCP session. Start with the [installation guide](docs/GETTING_STARTED.md) or see the [roadmap](docs/ROADMAP.md) for work under review and proposed next steps.

Contributions go through a pull request to the protected `main` branch. See the [contribution guide](CONTRIBUTING.md) for the review process and required CI checks, and the [maintainer guide](MAINTAINERS.md) for review areas and regression handling.

## Features

- Rust game runtime with a modular foundation.
- 3D rendering with wgpu and a desktop window.
- JSON scene creation and editing for repeatable agent workflows.
- Local MCP tools to open projects, run scenes, inspect state, and capture frames.

## Getting started

See the **[Getting Started guide](docs/GETTING_STARTED.md)** for prerequisites, setup, and MCP client configuration.

```sh
cargo build --locked
cargo run --locked -- info
cargo run --locked -- scene
```

To capture a few frames:

```sh
cargo run --locked -- scene --frames 3 --capture orbit.ppm
```

## First validation game

Play [It Was Right There](docs/games/it-was-right-there/README.md) with WASD or the arrow keys and restart with R.

```sh
cargo run --locked -- game play
cargo run --locked -- game replay
```

## Repository structure

```text
Cry-Less-Engine/
├── .github/workflows/  # Continuous integration
├── assets/             # Project branding
├── docs/               # Guides, design, and decisions
├── examples/           # Sample projects and scenes
├── src/                # Rust engine and runtime
├── tests/              # Automated tests
├── Cargo.toml          # Rust package and dependencies
├── LICENSE             # MIT License
└── README.md           # Project overview
```

## Documentation

| Guide | Description |
| --- | --- |
| [Getting started](docs/GETTING_STARTED.md) | Install, build, and run your first scene |
| [Scenes](docs/SCENES.md) | Scene JSON, objects, and operations |
| [MCP](docs/MCP.md) | Connect an AI agent and use its tools |
| [Development](docs/DEVELOPMENT.md) | Local development and build commands |
| [Architecture](docs/ARCHITECTURE.md) | Runtime design and structure |
| [Project](docs/PROJECT.md) | Goals, scope, and current state |
| [Roadmap](docs/ROADMAP.md) | Proposed milestones and open work |
| [Architecture decisions](docs/adr/README.md) | Recorded technical decisions |
| [Contributing](CONTRIBUTING.md) | Contribution guidelines |

## Contributors

- **OpenAI Codex** contributed to technical audits, engine research, documentation, and validation planning.

## License

Open source under the [MIT License](LICENSE). Contributions are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
