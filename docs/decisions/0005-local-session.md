# ADR 0005 — Local session of projects and runs

> **Implementation status:** Later protocol added roles, catalog, events and selective queries. See the last [MCP reference](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md) before using the original operations.

- **Status:** Accepted
- **Date:** 2026-12-18

## Context

[ADR 0004](0004-scene-state.md) allows editing and rendering one scene per process. The [proof of concept](../history/proof-of-concept.md) requires querying successive frames and recovering from errors during the same run.

## Decision

Add `cryless session` with JSON per line on stdin and stdout. The operator chooses the project directory and the capture destination when starting the process. The agent controls in memory state by IDs. Keep drawing and mutations on the main thread, without blocking the window waiting for input. Preserve the current commands.

The optional adapter in `tools/mcp` uses the official MCP SDK for Node.js and Zod. Each client starts an engine process and keeps the session open via stdio. The SDK handles negotiation, discovery and argument validation. Rust keeps state validation, diagnostics and window control. The tool contract is in the [MCP guide](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md).

An input and output thread forwards one request at a time through bounded channels. The main thread calls winit's `pump_app_events` during a run and waits for requests when there is no window. The same loop instance serves restarts. The renderer receives the validated state on creation, without copying the batch mode validation logic.

## Alternatives

Independent CLI invocations lose state between queries. An HTTP service or local socket requires managing discovery, permissions and lifecycle of another endpoint. Implementing JSON-RPC by hand would increase maintenance surface. Integrating an SDK into the main binary would couple the runtime's distribution to the agent's protocol.

## Consequences

The client must keep the process and pipes open. One request in flight simplifies reply order, but a slow capture can delay later commands. The session does not isolate the operator from the filesystem. Bounding inputs, avoiding overwrite and testing disconnections are requirements of the contract. Only the adapter requires Node.js. Linux clients that filter the environment need to forward the graphical session data. Waiting for redraw and GPU readback have their own limits, which do not interrupt a driver blocked inside a native call.

## Reassessment

The [session contract](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md) documents recovery, restart and use of the adapter. Reassess if it becomes necessary to serve simultaneous clients or interrupt operations in progress.
