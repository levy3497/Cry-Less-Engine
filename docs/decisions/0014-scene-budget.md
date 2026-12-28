# 0014 — Scene budget and batched loading

> **Implementation status:** Effective budgets in [scenes](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#orçamento-de-cena); materials, textures and physics added their own charges.

Decision of 2026-12-20 implemented in #22. Complements 0011–0013 and replaces the per origin quotas of scenes and meshes.

## Problem

The protocol restricted authoring to 32 objects and 32 meshes and the renderer confused indices from 2,048 up with fur layers. Raising only the constant would leave quadratic validation, large messages and a cost proportional to the scene in every floor pixel.

## Decision

The operator configures the estimated budget and the geometric work before starting the process. Validation uses ID tables, counts instances and charges deformation separately. Adding objects reuses the validated index. Geometry changes and removals by prefix validate a copy before the swap. Each batch has its own revision. Loading can be interrupted between batches and resumed by the application.

Visibility uses conservative spheres and preserves object position in the buffer. The camera may exclude static objects from the color pass without removing those that cast shadows. Layer encoding uses a stride equal to count + 1, including the reserved slot, and validates the maximum capacity of 2²⁴ objects before applying budgets. Paging avoids repeating all geometry in large replies.

## Alternatives and risks

Removing the per message limit would raise the cost of a single request and make recovery harder. Discarding occluders outside the camera would break shadows. The memory estimate does not include all driver allocation, temporary buffers, transactional copies, files or serialization. Real memory must be observed separately. Mesh and cutout changes may still cost a full copy. Loading is explicit, with the run stopped. There is no automatic swap of regions during a match.

## Criteria

Exercise budget below and above quota, old revision, GLB with shared nodes, paged editing and reading via MCP, reopening and camera culling. Use tools/benchmarks/scene_scale.py in release and repeat with --shared. Reassess if fragmentation of visible draws, deformation or shadow work dominate frame time.
