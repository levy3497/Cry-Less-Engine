# 0024 — Generic project package

> **Implementation status:** Integrated. The package also includes scenes reachable by change actions ([0046](0046-scene-change.md)). See [packaging](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/guias/empacotar.md).

- **Original status:** Proposal
- **Date:** 2026-12-22

## Context and problem

There was no way to deliver a project to someone without the repository. The only packager served the test street.

## Decision

- A package is the executable beside a `project/` folder. Without arguments, the executable plays that folder like `game play --project`. The search uses the executable's directory, never the current one. Without the folder, the `invalid_command` error remains.
- Package mode opens and validates the project before creating the window. Read failures report the file in `error.file`, relative to the project. If input is a terminal, the process shows the reason and waits for Enter. The same applies to running without arguments without a `project/` folder.
- `tools/package-project.py PROJECT OUTPUT` builds the package. It validates source and copy without a window, through the local session, and only then publishes the output. Output with content is refused.
- The package takes the executable, `cryless.json`, the startup scene, the declared assets, license files at the project root, the engine license and third party notices. Other snapshots stay out.
- The package executable is compiled separately, with machine paths remapped. On Windows the C runtime is static.

## Alternatives considered

- **Rust command `project pack`:** would spare the author Python. Third party notices depend on Cargo, so the author already needs the repository. Reassess when ready made binaries are distributed, with embedded notices.
- **Single file with the project embedded:** requires another format and reading without a filesystem.
- **Native dialog for errors:** requires a new dependency or `unsafe` code.

## Consequences

- Whoever builds the package needs Rust, the WASM target and Python. Whoever plays needs none of that.
- The console shows along with the window on double click.
- Running `cryless` without arguments in a terminal now waits for Enter after the error.
- The package is valid for the system and architecture it was built on.

## Reassessment criterion

Need for an installer, signing, icon, hidden console or a package for another system.
