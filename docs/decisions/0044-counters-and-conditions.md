# ADR 0044 — Counters and conditions

> **Implementation status:** Integrated; conditions and triggers got extensions in [0049](0049-game-logic.md).

- **Original status** Proposed on 2026-12-22
- Extends [ADR 0018](0018-composed-simulation.md).

## Context

`signal` and `requires` only say on or off. "The door opens with three keys" could not be written. A physics trigger only turned a signal on, so walking to a key executed nothing.

## Decision

- `program.counters`: up to 16 names with the initial value, from 0 to 1,000,000. Each round starts at these values.
- Action `add: ["keys", 1]` adds (accepts negative; the counter stays between 0 and 1,000,000).
- Action `at_least: ["keys", 3]` only runs if the counter reached the value. It holds together with `requires`.
- A physics trigger names `signal` **or** `action`. The action runs when the actor enters the sensor, if the conditions hold. The event is `trigger_action`.
- In `texts`, `{keys}` shows the counter value.
- The game report carries `counters` when the program declares any.

Order within a step: player input, triggers, timeline marks.

## Alternatives considered

- `if` and expressions in JSON: they become a language without tools. An isolated script is for another ADR.
- Sensors that count by themselves: solve only the key case.

## Consequences

- Old projects do not change. A trigger with `signal` stays the same.
- The trigger repeats on each new entry. To pick up once, the object must leave the game (next ADR) or the action needs a condition.

## Criterion

The door opens with three keys and not with two; restarting zeroes; the same sequence repeats the same history.
