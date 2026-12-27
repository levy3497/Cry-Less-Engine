# Project

Cry Less Engine aims to be a general purpose engine in Rust for games programmed by AI agents: they create the game, run it, inspect its behaviour and repeat tests.

The idea is to keep the runtime reusable. The game is a program that uses the engine as a library, not a modified copy of it. The engine focuses on capabilities that different games share and answers in text, saving context.

## Principles

- **Operability:** CLI, structured interfaces, diagnosis and observation in text; images to judge looks.
- **Measurable efficiency:** measure RAM, VRAM, CPU, GPU and message volume before calling something a gain.
- **Generality:** systems combine in the game's code, with clear limits and regressions.
- **Public maintenance:** grounded decisions, reproducible tests, integration by PR and the [MIT](../../LICENSE) license.

## Scope of the current phase

Consolidate Windows and Linux and the basic systems, using maintained libraries before own code. The [roadmap](roadmap.md) has the next steps.

New platforms and a traditional editor are not priorities of this cycle. Maturity will be judged by reliable contracts and independent projects, not by the number of announced features.

## Participation

Maintainers set priorities and promote milestones; contributors and agents implement and verify delimited changes. The [contribution flow](../../CONTRIBUTING.md) describes integration. To understand the code, see [architecture](architecture.md); to try it, start with the [installation guide](../guides/installation.md).
