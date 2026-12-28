# ADR 0001: Project principles

> **Implementation status:** The principles remain valid. The current integration flow is in [CONTRIBUTING](../../CONTRIBUTING.md).

- **Status:** Accepted as initial direction
- **Date:** 2026-12-18

## Context

The project aims at a general purpose engine that AI agents can operate, keeping resource use observable and controlled. The original documentation recorded high level principles, but no implemented architecture.

## Decision

Adopt as project direction:

1. Rust as the planned main language.
2. Windows and Linux as target platforms.
3. Operability by agents as a central requirement.
4. RAM and VRAM efficiency as an architectural concern, with goals based on measurement.
5. Modular architecture and a runtime separate from development tools.
6. External libraries allowed with technical justification.
7. Assembly outside the current scope.
8. General purpose support, assessed with functionally distinct cases.
9. Architectural changes and replacements of fundamental technologies must be documented and escalated for approval.

This ADR does not approve wgpu, ECS, physics, scripting, asset formats or specific AI models.

## Consequences

- Prototypes must produce evidence before irreversible technical decisions.
- The Rust structure will be created after useful boundaries are identified, avoiding empty crates.
- Subsystem documents must explicitly mark pending decisions.
- Technical comparisons must use equivalent method and conditions.

## Reassessment

Review when the initial prototypes reveal limits of performance, portability or operability that conflict with these principles.
