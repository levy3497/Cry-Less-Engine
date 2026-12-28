# 0029 — Text on screen

> **Implementation status:** Integrated. Text may use saved progress ([0036](0036-saved-progress.md)) and counters ([0044](0044-counters-and-conditions.md)).

Original status: Proposal, 2026-12-22. Complements 0018 and 0026.

## Context

A project had no way to show an instruction, warning or result inside the frame. Only the window title changed, and capture and package do not carry it.

## Decision

`program.texts` is a list of lines with position, size, color and conditions (`from`, `until`, `signal`, `outcome`). The contract is in [scenes](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#texto-na-tela).

- Text is drawn in the same pass as the scene, over it. Window, capture, offscreen and package share the path.
- The font is the 8x8 of crate `font8x8` 0.3.1 (MIT, public domain data, no dependencies), embedded in the binary. It covers ASCII and Latin-1. The accented lowercase letters of Portuguese are composed in `src/text.rs`, because the crate draws them with straight strokes.
- A line without `outcome` disappears when the round ends. This separates game, victory and defeat screens without a state field.
- A character without glyph and a too long line are refused on open, with the field.

## Compatibility

Optional field omitted when empty: existing scenes do not change and pixels without text do not either. Earlier versions refuse a scene that uses it. The `invalid_text` error code appears.

## Alternatives considered

- Render TTF with `fontdue` or `ab_glyph`: better typography, but asks to choose, license and distribute a font file, besides rasterizing and keeping an atlas. Worth it when a project needs its own font.
- Draw our own font: manual work with no gain over `font8x8`.
- Window title: does not show in full screen nor in capture.

## Limits

One line per item, without automatic wrap, alignment, background, image or project font. `font8x8` gets no new versions; replacing it stays restricted to `src/text.rs`.
