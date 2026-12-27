# 0010 — Run recovery and capture publication

> **Implementation status:** The last reference of drawing and capture of this engine is [rendering](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/renderizacao.md).

Accepted on 2026-12-19 in T5-08.

## Context

A transient surface failure ended the run. Writing a capture could leave a partial PPM at the final destination. A blocked engine kept the MCP session busy after the client stopped waiting. IDs repeated after reconnection could hit a new run.

## Decision

- Defer the frame on `Timeout` and `Occluded` and try to reconfigure once on `Outdated`. End the run on terminal failure and preserve the scene while the process is available.
- Share the 10 second deadline between the frame request and capture readback in a session. Publish the complete capture with a hard link from a temporary file in the same directory.
- Answer the MCP timeout after 30 seconds. After 60 seconds without reply, end the child and warn that the result is unknown and the resident scene was lost. Reconnection is explicit.
- Return opaque run IDs with a session component, avoiding reuse between connections. Distinguish normal EOF from transport failure in the Rust process exit.

## Alternatives and consequences

Waiting indefinitely would preserve the process but block every following operation. Automatically repeating a mutation would risk duplicating its effects. The external deadline sets a limit and requires restoring the scene from a copy. In a direct session, a native block still requires supervision by the caller.

Renaming directly can replace an existing file. The hard link publishes without replacing and requires filesystem support. Completion is atomic in the namespace. The capture contract does not include durable synchronization to disk.

## Verification

Inject surface states, map failures, callback delay, closing and partial writing. Check EOF, broken pipe, stale ID and stopping of the unresponsive subprocess. Reassess the policy when there is scene persistence or renderer isolation. See the [recovery contract](../history/t5-meshes-and-replay.md#t5-08--failures-in-drawing-capture-and-transport).
