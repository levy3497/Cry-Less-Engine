# ADR 0008 — Summary query and error history

> **Implementation status:** For selective textual observation of a run, see also [0030](0030-describe-run.md); for simulation events, [0016](0016-simulation-events.md).

**Accepted on 2026-12-18.** Complements [0005](0005-local-session.md) and [0007](0007-scene-replay.md).

## Context

An agent following frames received the scene in every query. The SDK provides the JSON as text and as structured object. Even after the decimal fix, volume grows with the mesh. The history of 128 events dropped stage, action and reference to the invalid resource.

## Decision

Accept `summary: true` in the existing `run.state` operation. Generate the summary directly from the session's scene and frame, without calling the renderer's full report, materializing positions or serializing the state to filter it afterwards. Check the run ID before choosing the reply. Preserve the full report by default. The SDK only forwards the new argument. There is no cache nor runtime dependency on the adapter.

The history records an explicit selection of diagnostic fields. Keep the controlled message, action, code, stage and available identifiers or indices. Exclude state objects, free driver outputs, long compiler diagnostics and paths. For failures that may embed platform text, use a generic message and preserve code and action. The immediate reply remains the detailed source. The history is limited by count and is not persistent storage.

## Alternatives and consequences

A separate tool would duplicate the contract and the run validation. Filtering in the adapter would still pay the cost of the internal reply. Keeping the whole error could retain private data. The [contract of the time](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md#consultas-frequentes-e-diagnósticos) preserves both SDK formats and the full query by default.
