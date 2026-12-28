# 0021 — Cues with catalog audio

> **Implementation status:** Integrated. The step sound was generalized in [0035](0035-walk-step-cue.md).

Decision of 2026-12-21.

The manifest associates a cue name with a mono PCM WAV asset with optional volume. The catalog validates paths, stable file, version and size before decoding in the WASM worker. The host rereads and validates the output limits. Reuses of the same asset share the samples. Without a cue catalog, earlier games keep the synthesized action beep.

The device is opened on the audio thread only after a cue in a graphical run. Presentation uses the tick to consume the cue once. The mixer reads predecoded samples and an atomic command in each callback, with one voice that plays the most recent cue. Earlier cues may be replaced before playing under load. The logical queue preserves all retained events regardless of that policy. Pause, reset and stop silence and release the stream. Without a device, the game operation continues.

Kira and Rodio offer fuller mixers. For a single effects channel already compatible with CPAL output, the cut preserves the dependencies. An SPSC queue such as rtrb becomes relevant if the contract comes to require multiple voices or playback of every queued effect. This cut introduces no spatial audio.

The offline proof checks two distinct signals, silence, deduplication and failure without a device. The session proof loads the resources in the worker, tests invalid audio, lists cues, prevents publishing a scene with an unknown cue and checks the events without a window.
