# ADR 0004 — Scene state and local edits

> **Implementation status:** The initial format was extended by [0006](0006-scene-meshes.md), [0014](0014-scene-budget.md) and [0040–0043](0040-ready-shapes.md). The last reference of this format is [scenes](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md), including partial editing and delta replies.

- **Status:** Accepted
- **Date:** 2026-12-18

## Context and decision

T3.1 requires agents to control what the renderer draws. Keep the model in [runtime.rs](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/src/runtime.rs), without graphics types. A scene contains an ID, a perspective camera and a list of identified cubes with local transform. The tool receives a state and an ordered sequence of edits in [JSON](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md). It only publishes the result after validating all operations. Inspection does not initialize the GPU. The renderer sends data through a uniform buffer and uses depth to resolve overlapping objects.

## Alternatives and consequences

An ECS, an entity hierarchy and a persistent service are not yet justified. The limited list keeps linear search predictable. The limit of 32 objects keeps the uniform buffer and the approximate shadow cost small. It is a limit of this version, not a capacity goal of the engine.

Use serde with derive (MIT or Apache-2.0), already in the lockfile, to validate types, fields and vectors without duplicating the JSON parser. Serialization depends on serde, but transport stays in the tool. The process receives data on stdin and does not interpret files named by the document. There is no isolation for the local operator who chooses the capture path.

Reassess with new geometry types, larger scenes, persistence or real time operations. T4.1 shall establish the contract of projects and sessions, including request correlation. This editing format does not define the asset format.
