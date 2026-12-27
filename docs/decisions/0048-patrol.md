# ADR 0048 — Patrol

> **Implementation status:** Integrated; patrol by points is not navigation or path finding.

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0017](0017-entity-colliders.md) and [ADR 0044](0044-counters-and-conditions.md).

## Context

Only the actor and pushed boxes moved. There was no enemy.

## Decision

`physics.patrols` (up to 16): `entity`, `to` (1 to 16 points) and `speed_m_s`. The object leaves the declared place, passes through the points and returns, in a loop. Position is a function of the step only, so replay and restart agree. The collider, if any, is a `sensor` (or `kinematic`, [ADR 0061](0061-kinematic-patrols.md)) and moves along; a trigger decides what touching does. The report carries `patrols`.

## Alternatives considered

- Chase the actor: asks for navigation around obstacles. Left for later.
- Solid body in motion: would push the actor and boxes; requires another collision rule.

## Consequences

- The enemy goes through walls: the author lays out the path.
- It does not turn to where it walks.
- Out of the game (`remove`), it does not touch; on return, it is where the clock says.
- Old projects do not change.

## Criterion

The patrol passes the same points on the same steps; touching it loses.
