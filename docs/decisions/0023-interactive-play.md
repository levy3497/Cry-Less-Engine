# 0023 — Interactive project game

> **Implementation status:** Integrated. [0031](0031-remove-grid-game.md) removed the built in game; [0029](0029-screen-text.md) added text and [0050](0050-actor-movement.md) brought optional diagonal and jump.

Original status: Proposal, 2026-12-22. Complements 0018 and 0022.

## Decision

`cryless game play --project DIR [--backend vulkan|dx12]` opens the startup scene through the commanded `run.start` path and the keyboard becomes the client. WASD and arrows give one direction at a time, with the horizontal axis first and opposite keys cancelled. The program's `bindings` fire actions and take precedence over the engine keys. R restarts when it is not in a binding and, with the round over, even if it is; Esc and closing the window exit successfully.

The clock starts on the first direction or binding key and stops on the outcome. A suspended window pauses and releases the keys. `game play` without `--project` still opens the built in example.

## Alternatives considered

Extending hybrid `run.start` with movement would keep the need for JSON requests to open the game.

## Limits

There is no movement remapping, diagonal, mouse, controller or on screen text. The result shows in the window title. The key rules declared in `rules.keys` apply only to the built in example.
