# ADR 0002 — Platform, rendering and MVP boundaries

> **Implementation status:** The CLI, MCP, catalog, simulation and import implementation described by later records was replaced by [0063](0063-rewrite-for-agents.md). The platform boundaries remain valid; questions of the original decision already resolved are not backlog.

- **Status:** Accepted
- **Date:** 2026-12-18
- **Authority:** the maintainer delegated technical decisions to the agent. For those decisions, the grounded record in an ADR replaces the human approval step of item 9 of [ADR 0001](0001-project-principles.md). The delegation does not authorize commits or publication.

## Context

The [proof of concept](../history/proof-of-concept.md) requires a scene observable by agents on Windows and Linux. Native Wayland and X11 are independent validation targets. We need to identify the actual connection and device and explain initialization failures even without a window.

## Decision

- Use Rust, winit 0.30.13 for windows and events, wgpu 31.0.1 for drawing and texture readback and WGSL for shaders. These are the initial versions verified in the [experiment](../history/prototypes/wgpu-window/README.md).
- Validate Vulkan on both systems and D3D12 on Windows. On Linux, enable native Wayland with dynamic loading and X11. Prefer Wayland when both connections are available. Check the kind of connection the window opened. XWayland does not satisfy the Wayland test.
- Include in run results the window system, backend, adapter name and type. Failures must have code, cause and action. Preserve line and column when the shader compiler gives them. Avoid exposing private paths when exporting diagnostics.
- Start with one Rust package in the foundation. Create modules as there is implementation. The platform layer owns window and events. Rendering owns surface, device, pipelines and image readback. The runtime keeps scene identity and state. Tools translate operations and structured results without exposing winit or wgpu types. The runtime does not depend on the agent's transport.

## Alternatives and consequences

An integrated library would reduce the initial window and drawing code. With winit and wgpu, the engine separates events, backend and rendering and can emit structured window, device and shader errors. The cost is integrating more dependencies and controlling surface and buffer readback.

The tests covered Windows and virtualized Linux. Capture is of a parallel texture. The tests do not guarantee correct presentation on all compositors nor performance on real Linux. Reassess on reproducible failures on hardware, diagnostic limitations or resource measurements. Repeat with a Linux GPU when there is access.

## Implementation

The [rendering documentation](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/renderizacao.md) describes the runtime's drawing and capture. Backend selection is not a guarantee of compatibility with every device.

## Open

Minimum system and driver versions, fallback between APIs, device loss recovery, ECS, scripting, project and asset formats, CLI/API/MCP transport and future split into crates. The local diagnostic contract does not fix the scene editing protocol.
