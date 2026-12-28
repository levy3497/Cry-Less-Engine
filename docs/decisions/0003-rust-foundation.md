# ADR 0003 — Rust foundation and local diagnostics

> **Implementation status:** Replaced by the current workspace; see [0063](0063-rewrite-for-agents.md). At the time, the workspace came to include the WASM importer of [0013](0013-import-isolation.md).

- **Status:** Accepted
- **Date:** 2026-12-18

## Context and decision

T1.1 needs an executable testable on Windows and Linux before initializing graphics. Apply [ADR 0002](0002-mvp-platform.md) with a single Rust 2024 package at the root, a versioned lockfile and a [local diagnostic contract](../guides/development.md). Experiments stay independent. Initial configuration uses process arguments. Results and logs use separate channels.

## Alternatives and consequences

Use the standard library for arguments and exit codes. The single command does not justify a CLI framework or a configuration system. For JSON, adopt serde_json 1, MIT or Apache-2.0, already used in the prototypes and verified on both targets. Keeping serialization at the process boundary allows replacing the library without affecting the runtime. Writing JSON by hand would avoid dependencies but require keeping our own escaping and validation. The extra cost includes transitive dependencies and allocations per reply, outside the frame loop.

Reassess the organization when a second application or a reusable boundary appears. Reassess the format before the scene interface. Graphics adapter choice must consider capabilities and diagnostics, without filtering by vendor.
