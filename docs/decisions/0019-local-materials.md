# 0019 — Local materials resolved before the passes

> **Implementation status:** Integrated. Compatibility with material names of games was removed by [0032](0032-remove-named-materials.md); defaults became neutral in [0033](0033-neutral-defaults.md).

Decision of 2026-12-21. Complements ADRs 0014 and 0015.

## Decision and precedence

The graphics test reproduced N04: an explicit material lost precedence to Facade windows. Resolving a material table per run and an index per instance before the passes removes legacy returns that ignored color and flags. An explicit assignment has priority over a preset, including Goal/highlight. Without assignment, legacy effects remain. Color, depth and floor shadow read the same cast/receive classification; unlit is an explicit data choice.

Finish preserves rgb/checker/cast/receive and adds unlit and up to 4 ordered layers. The old checker equals a UV layer of scale 8 and factor 0.6 and counts within that limit. Limited types: checker, band, rect, side, edges and grid, with validated scales, colors and masks. UV is the local default; world_xz/world_vertical are global coordinates chosen explicitly in the material, not rules by object name. There is no project shader code, PBR or new importer.

The Street project now declares its patterns and assignments in data. Compatibility of the asphalt/sidewalk/facade presets is an explicit conversion in runtime/materials.rs to the same definitions; the generic shader keeps no street coordinates or names. Legacy colors go through RGB8, with subpixel color rounding. Eureka (MIT, e23fa025ae6c639c44566521cd99f2231a9e9744, render_extract_system) and Blade (MIT, 1c7ed041cb24b707ed84fb986df366e36425989c, parse_shaders) were references for separation and testing, with no code or backend incorporated.

The alternative of adding conditionals to the street shader would keep divergences between passes. A material table with limited operations gives the same contract to the passes and avoids loading project code on the GPU. The trade off is a new GPU layout and the need for a newer binary for scenes with layers.

## Limits and layout

At most 4096 definitions and 4 layers per material, with numeric quotas in runtime/materials.rs. The budget charges an estimated 2048 bytes per definition; it is not RSS/VRAM. The GPU table is immutable during the run, shared between instances, with 416 bytes per definition and a device limit check before allocating. Assignments may change by action without resending all definitions.

The GPU object stays 48 bytes and the instance stride stays count+1. The old finish padding carries an index with a normal float marker, avoiding FTZ; color and flags stay in the table. Depth and color receive the same buffer. No GPU culling, indirect draw, new math library or full copy RenderSnapshot was introduced.

## Proofs, compatibility and limits

Offscreen Vulkan proof: explicit assignment over Facade/Goal and other presets; UV invariant after translating object and camera; world coordinates explicitly vary; cast affects shadows and agrees between depth and fallback; receive changes shaded pixels of a receiving mesh. The precedence failure was observed before the fix. The Street proof runs on the real binary in two portable copies, compares all pixels of the migration on Vulkan and validates windowless walking in both versions. The render unit uses synthetic scenes to test addressing of 2050 slots and fur.

New fields are optional and old binaries reject them explicitly. Old projects stay accepted through conversion; the updated Street needs this binary. Clips, per resource audio and scale profiles are later cuts. Local Vulkan coverage does not imply parity across all GPUs or general production.
