# 0011 — Instance capacity independent of transport

> **Implementation status:** Integrated in the initial scope. The layout and limits below are historical; ADRs [0014](0014-scene-budget.md), [0019](0019-local-materials.md) and [0037](0037-ambient-and-point-lights.md) extended the buffer and budgets.

Original proposal of 2026-12-20.

Schema 1 limits the scene to 32 objects and the old shader repeated that limit. Growing the array would keep a fixed reservation and would not solve the message or geometry limits.

The pass receives a read buffer with 48 bytes of camera, 48 per object and 48 of lighting at the end. The count is exact in f32 up to 2²⁴. Preparation applies the smaller of the device's buffer size and storage binding limits before allocating. Geometry and the 65,536 byte control have separate budgets. Schema 1 keeps its previous limits.

Contiguous instances of the same mesh use one range in one call. The current material is an object attribute. Preserving order avoids changing depth tie breaks. Materials with textures or own pipelines will require separating batches. The legacy procedural floor still walks the objects per fragment. Measure cost in release before admitting large external scenes.

The public fields uniform_bytes and uniform_writes keep measuring logical bytes and writes of scene parameters. The change of binding type may affect hardware with few storage buffers. To revert, restore together the binding, the shader and the internal limit. The tests shared_instances_batch_without_duplicating_vertices and offscreen_pixels exercise preparation and reading of slots above 32.
