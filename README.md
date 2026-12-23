<div align="center">
  <img src="assets/logo.png" alt="Cry Less Engine logo" width="180">
  <h1>CRY LESS ENGINE</h1>
  <p><strong>Less engine. More game.</strong></p>
  <p>A general-purpose Rust game engine built for developers and AI agents.</p>
</div>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-stable-D94E28?style=flat-square&logo=rust&logoColor=F4F6F8" alt="Rust stable">
  <img src="https://img.shields.io/badge/OS-Windows%20%26%20Linux-121417?style=flat-square&labelColor=121417&color=D94E28" alt="Windows and Linux">
  <img src="https://img.shields.io/badge/License-MIT-F4F6F8?style=flat-square&labelColor=121417&color=D94E28" alt="MIT License">
  <a href="https://github.com/levy3497/Cry-Less-Engine/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/levy3497/Cry-Less-Engine/ci.yml?branch=next&style=flat-square&label=next%20build&color=D94E28" alt="Development build status"></a>
</p>

[Get started](docs/guias/instalacao.md) · [Agent guide](docs/guias/agentes.md) · [Help test the engine](docs/guias/testadores.md) · [Roadmap](docs/projeto/roadmap.md) · [Milestones](https://github.com/levy3497/Cry-Less-Engine/milestones)

## Why Cry Less?

Changing a game should not mean rebuilding its engine. Cry Less Engine keeps game content in small, structured project files and provides a runtime that developers and agents can inspect, run and test. An agent can query a scene, change a single object or read events without loading the entire project into its context. Images are useful when judging appearance; structured state and events are better suited to checking game behavior.

The project is in early alpha. We are concentrating on making the foundation reliable and reusable before pursuing complex games, showcases or broader platform support.

## What works today?

The development branch, `next`, includes:

- A Rust 3D runtime with wgpu, desktop windows, headless simulation and frame capture.
- Declarative projects with compact JSON scenes, reusable models, actions, counters, sensors, timers and scene transitions.
- Rapier-based kinematic movement, primitive colliders and a limited set of dynamic rigid bodies.
- Materials, directional shadows, ambient and point lights, GLB assets with a restricted texture and skeletal animation format.
- Named animation clips and transitions, WAV cues, on-screen text and limited saved progress.
- Local CLI and MCP interfaces for editing, running and observing projects, including selective reads, structured diagnostics and recoverable event history.
- A portable project package that can be opened without the source checkout.

These are working foundations with explicit limits, not claims of production readiness. Windows and Linux build and test coverage is automated; Linux graphical CI uses software Vulkan. Physical GPU and audio-device testing still matters.

`next` is the rolling development branch. `main` contains milestones promoted by the maintainer. Read the documentation from the branch you use. See the [roadmap](docs/projeto/roadmap.md) for current scope and the [contribution guide](CONTRIBUTING.md) for the integration process.

## Help test the engine

**Testing on a different computer is one of the most useful things you can do for CLE right now.** Follow the [quick tester guide](docs/guias/testadores.md) to build, try a project and collect a short analytics report on Windows or Linux. The [analytics tutorial](docs/guias/analytics.md) explains longer comparisons.

A reproducible bug or a simple note that a build and scene worked is valuable too. Send [test feedback](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=test_feedback.md), even for a successful run, or file a [bug report](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=bug_report.md). Keep raw analytics and any machine-specific details private.

## Getting started

Install Rust stable, the native build dependencies in the [installation guide](docs/guias/instalacao.md) and the WASM target, then run:

```sh
git clone https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
rustup target add wasm32-unknown-unknown
cargo build --locked
cargo run --locked -- info
cargo run --locked -- scene
```

To try the development branch, clone with `--branch next`. To play a small example:

```sh
cargo run --locked -- game play --project examples/projects/reach
```

[Reach](examples/projects/reach/README.md) is made of data. Use WASD or the arrow keys, press E near the goal and R to restart. [Systems](examples/projects/systems/README.md) and [Keys](examples/projects/keys/README.md) are small technical examples of composition and scene transitions. For creating your own project, packaging it or connecting an agent, see the guides below.

## Documentation

| Start here | Guide |
| --- | --- |
| Build and run | [Installation](docs/guias/instalacao.md), [development](docs/guias/desenvolvimento.md), [packaging](docs/guias/empacotar.md) |
| Create with agents | [Short guide](docs/guias/agentes.md), [scenes](docs/referencia/cenas.md), [MCP](docs/referencia/mcp.md) |
| Test and report | [Tester guide](docs/guias/testadores.md), [functional tests](docs/guias/testes-funcionais.md), [analytics](docs/guias/analytics.md) |
| Understand the runtime | [Architecture](docs/projeto/arquitetura.md), [rendering](docs/referencia/renderizacao.md), [animation](docs/referencia/animacao.md) |
| Follow the project | [Vision](docs/projeto/visao.md), [roadmap and milestones](docs/projeto/roadmap.md), [ADRs](docs/decisoes/README.md), [contributing](CONTRIBUTING.md) |

The [documentation index](docs/README.md) includes historical records and the remaining reference material.

## Repository layout

```text
src/          Rust runtime, rendering, physics, simulation and session
importer/     Isolated WebAssembly asset decoder
examples/     Small projects and scene fixtures
tools/        MCP adapter and verification tools
tests/        Rust integration tests
ci/           Automated graphical checks
docs/         Guides, reference, roadmap and decision records
```

## Contributors

Levy3497 maintains the project and its integration. OpenAI Codex contributed
implementation, testing, documentation and repository workflow planning through
reviewable pull requests. Repository maintainers approve and merge changes.

## License

[MIT](LICENSE). Contributions are welcome.
