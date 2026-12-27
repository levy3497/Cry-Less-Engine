# Cry Less Engine documentation

| Subject | Where to find it |
| --- | --- |
| First steps | [Installation](guides/installation.md) and [development](guides/development.md) |
| Making a game | [`cle` guide](../crates/tool/README.md), for the AI that programs the game |
| Measuring an agent | [AI benchmark](../bench/README.md), game requests with automatic grading |
| Reference | [Platforms](reference/platforms.md) |
| Project | [Vision](project/vision.md), [architecture](project/architecture.md), [roadmap](project/roadmap.md) and [maintenance](project/maintenance.md) |
| Plans (proposals) | [Graphics card](project/gpu-plan.md) and [optimization](project/optimization-plan.md) |
| Technical decisions | [Decision records](decisions/README.md); the current contract is [ADR 0063](decisions/0063-rewrite-for-agents.md) |

## History

The first engine, with JSON scenes, left the repository when the current one replaced it. Its code and guides remain in the [last commit that had them](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab).

Records of closed cycles. They are not the current contract: [graphics prototype](history/t0-02-graphics-prototype.md), [proof of concept](history/proof-of-concept.md), [T4](history/t4-local-session.md), [T5](history/t5-meshes-and-replay.md), [T5 Nightly](history/t5-nightly-capture.md) and [T6](history/t6-presentation.md).
