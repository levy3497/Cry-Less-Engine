# 0030 — Observing a run through text

> **Implementation status:** Integrated. Selective textual query is the path for observing state; visual appearance requires capture.

Original status: Proposal, 2026-12-22. Complements 0012 and 0029.

## Context

To know what was on screen, an agent needed captures. They cost many tokens in a long session and do not exist without a window.

## Decision

A new operation, `run.describe`, and the `texts` field in game replies. The contract is in [MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md#o-que-está-na-tela-sem-captura).

- Projection repeats on the CPU the shader's camera over the presented state. No graphics adapter needed.
- Warnings are computed by the engine, so the agent does not have to deduce them.
- The list is paged and may bring only what changed. The session keeps only the last description.

## Compatibility

Additive: new operation and a new field in game replies. A consumer that refuses unknown fields must accept `texts`.

## Alternatives considered

- Read back an ID buffer from the GPU: would solve occlusion, but requires an adapter and one more pass.
- Put everything in `run.state`: the reply already carries the whole scene and would get larger.

## Limits

No occlusion, no lighting and, for skinned meshes, only the rest pose.
