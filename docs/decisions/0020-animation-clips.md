# 0020 — Animation clips per rig

> **Implementation status:** Integrated. Clip changes and transitions at run time were added by [0038](0038-clip-transitions.md).

Decision of 2026-12-21.

## Contract

A skinned GLB may declare 1 to 16 clips. Each clip offers up to 64 LINEAR channels of local rotation or translation, with up to 4096 keys per channel and 8192 per rig. Times are finite, increasing and limited to one hour. A channel may write only one property of one joint. An animation may use a constant key, and shorter channels hold their last key. Names, when present, must be unique and up to 64 bytes. Animated scale, other interpolators, morph targets and multiple skins are rejected.

`playback` selects a clip by existing index or name and a mode per entity. Index zero and ping-pong preserve earlier projects. There are also play once, repeat and rest pose. The clock is the run's fixed tick. A new round restarts the initial phase.

## Implementation and alternatives

The decoder stays in the WASM worker. The host validates weights, keys, hierarchy, bindings and transforms. The hierarchy is evaluated in parent order, with slerp rotation and linear translation. Instances share clip data and keep their own selection and phase. Color and depth use the same deformed vertices. The ceiling of 250 thousand deformed vertices in the scene is separate from the static triangle quota.

Ozz-animation-rs (MPL-2.0) was a reference for separating sampling and pose propagation. Blade (MIT) was a reference for validating hierarchy. Extending the current evaluator preserves the worker, the primitive cache and the lockfile. No third party code was incorporated. Clip blending, GPU skinning and compression are left for cycles with a cost profile.

## Verification

The Clips fixture uses three synthetic triangles, a first rotation channel and another clip with two translations in the chain. Tests exercise resolution in the worker, invalid reference, pose transform on the CPU, two instances of the same rig and Vulkan pixel comparison on advance and reset.
