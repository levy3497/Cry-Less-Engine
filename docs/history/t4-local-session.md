# Local session contract T4.1

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../project/roadmap.md) for the state of the engine.

This historical plan gave rise to the local session. For the contract then in force, read the [MCP guide](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md) and [ADR 0005](../decisions/0005-local-session.md).

## Session contract

The process receives JSON operations per line and answers with the request's correlation. The operator controls local paths at the start of the session. Projects, scenes and runs are handled by ID. The MCP adapter forwards operations to the same Rust process.

## Functional acceptance

- Open the example project and create a valid scene.
- Reject invalid requests without losing the session.
- Start, query, capture and end a run.
- Release the scene with the expected revision and recover state after a lost reply.

See the [development commands](../guides/development.md) to repeat the tests.
