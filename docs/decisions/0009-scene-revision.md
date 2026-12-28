# 0009 — In memory scene revision

> **Implementation status:** Read by ID and delta return extend this contract in [0043](0043-read-and-edit-parts.md).

Accepted in the T1–T5 stabilization control.

## Context

The session allows recreating a scene with the same ID after releasing the previous one. When the client repeats a release whose reply was lost, the scene ID alone also identifies the replacement.

## Decision

`scene.create` returns an opaque revision for each successful installation. `scene.state` returns the revision and the state, even with the run stopped. `scene.release` requires `expected_revision` and only removes the matching stopped scene. Absence or mismatch preserves the resident scene. The revision is valid within the session and works as a concurrency check.

## Alternatives and consequences

Forbidding ID reuse would require keeping a tombstone history. Using the request ID to deduplicate would require a reply cache and delivery guarantees the current session does not offer. The revision adds a required argument to release. Existing clients must get it from creation or query. The query sends the whole scene.

## Verification

Create, release and recreate with the same ID. Repeat the old release and check that the revision and assets of the replacement remain available. Release using the current revision. The atomic edit test with expected revision is in [tests/session.rs](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/tests/session.rs).
