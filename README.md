<div align="center">
  <img src="assets/logo.png" alt="Cry Less Engine logo" width="180">
  <h1>CRY LESS ENGINE</h1>
  <p><a href="docs/referencia/rua.md">Street sample</a> · <a href="docs/guias/empacotar.md">Packaging a project</a></p>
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

Cry Less Engine is in early alpha. The current focus is a reproducible Windows and Linux build and a reliable 3D runtime, not a complete game-production toolset. See the [roadmap](docs/projeto/roadmap.md) for capabilities and proposals.

Contributions follow a protected pull request workflow. Feature and fix pull requests target `next`. The maintainer promotes a validated series from `next` to `main`. See the [contribution guide](CONTRIBUTING.md) for the review process and required CI checks, and the [maintainer guide](docs/projeto/manutencao.md) for review areas and regression handling.

## Contributors

Levy3497 maintains the project and its integration. OpenAI Codex contributed
implementation, testing, documentation, and repository workflow planning through
reviewable pull requests. Repository maintainers approve and merge changes.

## Features

- Rust game runtime with a modular foundation.
- 3D rendering with wgpu and a desktop window.
- JSON scene creation and editing for repeatable agent workflows.
- Local MCP tools to open projects, run scenes, inspect state, and capture frames.

## Getting started

See the **[Getting Started guide](docs/guias/instalacao.md)** for prerequisites, setup, and MCP client configuration.

```sh
rustup target add wasm32-unknown-unknown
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

To check the replay against its expected checkpoints, see the [external replay verifier](docs/validacao/ensaios-com-agentes.md#verificador-externo-de-it-was-right-there).

## Try the current 3D systems

On `next`, the [Systems example](examples/projects/systems/README.md) opens in a window and demonstrates a rigged actor, collision, a sensor, a material change, and an audio cue. Follow [the Systems walkthrough](docs/guias/testar-systems.md) to send the commands from the terminal.

## Repository structure

```text
Cry-Less-Engine/
├── .github/workflows/  # Continuous integration
├── assets/             # Project branding
├── ci/                 # Automated platform and graphics checks
├── docs/               # Guides, reference, validation, and project history
├── examples/           # Sample projects, scenes, and reference game data
├── src/                # Rust engine and runtime
├── tests/              # Automated tests
├── tools/              # Local MCP adapter and benchmarks
├── Cargo.toml          # Rust package and dependencies
├── LICENSE             # MIT License
└── README.md           # Project overview
```

## Documentation

See the [documentation index](docs/README.md) for the complete map.

| Guide | Description |
| --- | --- |
| [Getting started](docs/guias/instalacao.md) | Install, build, and run your first scene |
| [Scenes](docs/referencia/cenas.md) | Scene JSON, objects, and operations |
| [MCP](docs/referencia/mcp.md) | Connect an AI agent and use its tools |
| [Development](docs/guias/desenvolvimento.md) | Local development and build commands |
| [Performance analytics](docs/guias/analytics.md) | Collect and compare frame and capture timings |
| [Architecture](docs/projeto/arquitetura.md) | Runtime design and structure |
| [Project](docs/projeto/visao.md) | Goals, scope, and current state |
| [Roadmap](docs/projeto/roadmap.md) | Proposed milestones and open work |
| [Architecture decisions](docs/decisoes/README.md) | Recorded technical decisions |
| [Contributing](CONTRIBUTING.md) | Contribution guidelines |

## License

Open source under the [MIT License](LICENSE). Contributions are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
