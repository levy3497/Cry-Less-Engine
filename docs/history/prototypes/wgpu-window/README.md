# Window and drawing experiment with winit and wgpu

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../../../project/roadmap.md) for the state of the engine.

Independent prototype used to assess the choice recorded in [ADR 0002](../../../decisions/0002-mvp-platform.md). It is not part of the main executable. The prototype's results do not define the engine's requirements.

## Run

With Rust, a linker and a graphical session set up, run in this folder:

```
cargo build --locked
cargo run --locked -- vk
```

The program draws a fixed scene, records the result in JSON and produces a PPM. Run it in a disposable working folder. The `bad-shader` argument after the backend causes the shader failure used to check the diagnosis. The output may contain environment details; do not publish the raw JSON.

To check the engine, follow the [development guide](../../../guides/development.md).
