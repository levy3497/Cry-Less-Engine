# 0018 — Composition of actions, kinematic control and time

> **Implementation status:** The original contract was extended by ADRs [0031](0031-remove-grid-game.md), [0039](0039-dynamic-bodies.md) and [0044](0044-counters-and-conditions.md) to [0050](0050-actor-movement.md). Do not use grid rules or conclude that dynamics are still absent.

Composed schedule integrated in #38. Complements 0015–0017.

## Decision

When physics and program are both present, run a small schedule of systems, without game variant, ECS or new runtime. The same program used in earlier projects offers actions, bindings, material and camera, visual teleport, signals, outcome and duration. Physics keeps sole ownership of poses with a collider. Grid/rules and the old walking controller remain separate compatibility modes.

The program is validated before starting. A move_to action pointing at any entity with a collider is rejected: no controller may write that pose in another phase. Teleport of an entity without a collider stays allowed and passable. Materials and camera are presentation data; changes to them do not affect queries.

## Schedule and events

For each request, validate IDs, progress, limits and the action condition before clearing batches or publishing events. `requires` reads signals existing at the start of the request, before physics. Apply the intent only once; publish InputAction on the first accepted tick. In each 60 Hz tick:

1. Run the controller and produce pose and ordered contacts.
2. Publish physics/physics_move in the single history.
3. Convert sensor_enter through the declarative mappings physics.triggers.
4. Finalize signals, cue, outcome and program clock; extract presentation afterwards.

`physics.triggers` is a strict list, limited to 32, of `{sensor,signal}`. Sensor must be an existing sensor collider, only once in the list; signal must be declared in the program. The signal is kept until reset, like the earlier declarative signal. sensor_exit is a separate physical event and does not clear the signal. A client that needs current occupancy must follow enter/exit; the mapping represents "entry observed", not permanent proximity. Conditions of a following action may use the signal produced on the previous tick.

game.step holds direction for N ticks and also advances the program clock, without fabricating wait actions. game.action applies the edge once and runs N neutral physics ticks, until duration or outcome interrupts the batch. Both return the real applied_steps and the same step/round. Capabilities lists both in inputs; the earlier input field stays for compatibility. Hybrid bindings can fire declared actions; they add no implicit WASD controller.

The authoritative history belongs to the physics schedule and keeps ADR 0016. The program returns typed events to the scheduler; its legacy history stays empty in composed mode. So there are no cumulative copies of the same log. Cue and outcome are published on the matching tick, even when the batch has many ticks. A rejected condition, unknown action, invalid batch or stale progress neither clears nor publishes partial state.

## State, reset and compatibility

The extract combines program and physics after the schedule. The authored scene and snapshot do not change. The report keeps the batch's physical events and adds action_events, signals, materials, outcome and logical audio; status is finished when terminal. Reset restores poses, camera, materials, visual teleport, signals and clocks, empties envelopes and changes the cursor generation. The budget reserves a fixed 1 MiB for the schedule besides the per collider estimate; it is not an RSS limit.

Projects without physics use the earlier action path, now through the same intent and finalize phases. They do not change schema or mutation commands. Triggers are optional, omitted when empty. Persistence keeps only the authoring document; handles and transient log are not saved.

## Proof and limits

The synthetic systems project combines kinematic body, wall, trigger, interaction, material change, visual teleport, logical cue and timer. The same copy of the binary runs kinematic and systems in the three roles, with equal history for held inputs 1/2/60. Earlier gates preserve Switches/Inspection and replay. The graphics proof compares pixel change and restoration on reset.

The Systems proof also uses the clip and audio resources of ADRs 0020 and 0021. It checks opening the same snapshot in another folder, varying project data and comparing poses without moving the actor. There is no rigid dynamics, scripting, simultaneous grid rules, concurrent collider writing, HTTP/WS or mandatory ECS. The physics interface still knows nothing of cue, victory or shader; the scheduler connects only typed events and declarative data.
