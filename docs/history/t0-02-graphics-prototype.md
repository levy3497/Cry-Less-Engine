# Choosing window and drawing libraries

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../project/roadmap.md) for the state of the engine.

This document records an architecture decision, not the current state of the product. The choice is recorded in [ADR 0002](../decisions/0002-mvp-platform.md).

The prototype assessed an integrated window and drawing library and the combination of winit with wgpu. The second separates events from rendering, favours backend selection per platform and allows turning initialization and shader failures into structured diagnostics. In return, it requires explicit control of surface, device and capture readback.

The [winit/wgpu experiment](prototypes/wgpu-window/README.md) is independent of the runtime. To test the current engine, use the [development guide](../guides/development.md).
