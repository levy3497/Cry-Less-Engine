# 0016 — Logical history with cursor

> **Implementation status:** The later cursor carries run scope besides generation and sequence. Grid events left with [0031](0031-remove-grid-game.md); physics and triggers were extended by [0017](0017-entity-colliders.md), [0046](0046-scene-change.md) and [0049](0049-game-logic.md).

History integrated in #35. Complements ADR 0015.

## Problem and decision

The existing envelopes of `game.action` and `game.step` show the last batch. Losing a reply loses the observation of that batch. Preserving those fields and adding `game.events` as an independent, limited and non destructive read allows reconciling replies without repeating a mutation.

Each run keeps up to 1024 typed records with `generation`, `seq`, `tick`, `kind` and `payload`. Generation starts at 1; reset increments generation and empties retention, without publishing old events. Sequence starts at 0 and grows within the generation. The cursor always refers to the next record. Its scope is the tuple run_id + generation + seq: do not reuse a cursor in another run.

`game.events` takes run_id, limit from 1 to 128 and a strict optional cursor `{generation,seq,run_id}`. Omitting the cursor asks from seq 0 of the current generation. The reply states previous, next, earliest, dropped, total_dropped, reset=false and events. If the cursor precedes retention, reading starts at earliest and dropped counts exactly the gap up to that point. Independent readers get the same page for the same cursor while retention does not change. A cursor ahead returns event_cursor; a different generation returns event_generation with reset=true and the current earliest. Querying an error changes no state and consumes no history. Returned cursors carry run_id. Using them in another run returns event_run. Legacy requests without run_id in the cursor remain accepted within the run stated in the request.

Game reports, including mutations and `game.state`, add event_cursor, to query only the tail if wanted and to keep reset equivalence with the following query. Capabilities describes capacity, page and non destructive read. The three roles may read events of the run they can already query; roles remain fixed by the operator. The new MCP tool introduces no transport nor changes schema 1 or project persistence. Legacy mutation fields still represent the last batch.

## Semantics and order

InputAction happens once on the first tick of an accepted action, even with steps=120. Declarative Signal and PresentationCue are distinct records and are not physical contact. Outcome may happen on the last tick of duration. Continuous movement in game.step produces Move per tick actually moved, in the controller's existing deterministic order. GridContact and TerrainContact identify the old contracts, without inventing another entity, normal or collider. Future physics will add its own typed contact payload in another contract.

An edge action repeated sixty times is not the same input as a single action with sixty ticks. The tests compare held walking inputs at 60x1, 30x2 and 1x60, including the same order of cues and movements. Replay and logical state are compared separately from presentation. Validation of progress, permission and action precedes any publication. Errors create no partial events.

## Consequences and limits

The history is transient memory per run; it is not event sourcing, does not keep inputs forever and does not replace expected_step. A late client observes the gap and reconciles with game.state. Presentation events do not authorize replaying sound on requery; existing audio keeps consuming the legacy envelope. History is not saved in the project nor changes the authored scene.

Tests cover lost reply, repetition without double mutation, idempotent query, independent readers, overflow, reset, invalid cursor, MCP roles and equivalence of walking batches. The per record limit follows from validated IDs, cues and programs; pages stay below the protocol limit. Integrating action+collider, per resource audio and replay persistence is left to later contracts.
