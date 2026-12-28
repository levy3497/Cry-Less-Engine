# ADR 0007 — Resending state and request integrity

> **Implementation status:** The compact representation and revision based editing were extended in [0040–0043](0040-ready-shapes.md). This ADR is about resending a scene, not the replay command of the grid game, removed by [0031](0031-remove-grid-game.md).

**Accepted on 2026-12-18.** Complements [0004](0004-scene-state.md), [0005](0005-local-session.md) and [0006](0006-scene-meshes.md).

## Context

Promoting f32 to f64 in Value made it impossible to resend a mesh of 500 faces. Even with short decimals, clients expand exponents. In the other direction, turning the line into a map before validating discarded repeated keys and could pick a destructive operation. See the [resend contract](../history/t5-meshes-and-replay.md#p0-control).

## Decision

Serialize the borrowed state and camera directly into the success envelope. Metadata stays dynamic. In the session, the input thread validates the original line as a typed request and extracts the correlation separately. The main one applies the operation and serializes the reply while it owns the scene. The bounded channel takes the line ready to write. The runtime knows neither Node, SDK nor transport IDs.

Preserve lists in output and also accept Base64 of little-endian f32 in triangle input. The decoder uses the base64 0.22.1 crate, with no new transitive dependencies, with fixed blocks per face. The same model and validator serve both forms. The prefix identifies the encoding. It is a schema 1 option to carry the complete state, without a mandatory file, cache or session. Earlier binaries require lists.

## Guarantee and cost

For currently valid scenes, the compact resend **without ops**, with all meshes packed, fits in 65,536 bytes. The conservative count uses ASCII without optional escapes, 64 byte IDs, 32 objects with references, 32 meshes, 1,024 faces, complete camera and up to 18 characters per number outside meshes. A finite f32 in these ranges can be written with up to nine significant digits and a short exponent. Use that writing if the client expands numbers too much.

Faces add 49,152 characters plus 32 prefixes of six. Replacing each of the 295 remaining scalars by 18 characters gives 64,557 bytes with the CLI envelope and 64,737 with `scene.create` and both external IDs of 64. These are limits derived from the JSON structure, not sizes measured in production. There is no guarantee for spaces, extra escapes, arbitrary decimal lists or extra batches. Recompute when extending the schema. See [recovery](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#continuar-uma-edição-perto-do-limite).

The encoding can enlarge meshes of small integers. That is why it is optional. Raising the ceiling would only move the failure. Fixed rounding would lose data, and rejecting in advance every scene whose output list exceeds the ceiling would break existing inputs. The cost of serializing on the main thread, the extra read of the operation tag and the duplication in the SDK must be assessed if serialization becomes a bottleneck. Reassess with persistent editing, new attributes or changed limits.
