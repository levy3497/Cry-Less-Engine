# Roadmap

The priority is a general purpose engine in which an AI can make a whole game and check it through text. Continuous development happens on `next`; `main` receives series when the maintainer decides a milestone is ready. There is no release calendar.

What already exists is in the [README](../../README.md) and in the [`cle` guide](../../crates/tool/README.md); the limits, in [ADR 0063](../decisions/0063-rewrite-for-agents.md).

## Already delivered from earlier versions of this list

Large world (terrain drawn in blocks with levels of detail, regions, models with fewer triangles at a distance), animation poses computed on the graphics card, controller, lamps chosen per screen tile and particles.

## Next steps

1. **A small original game,** made by an AI with the tool only: title screen, enemies, damage, sound, saving and an ending. It serves to show what is missing.
   **Acceptance:** the test cases play from title to end, through text.
2. **Big crowds on screen:** equal animated objects drawn together.
   **Acceptance:** the image is the same as before, with fewer draw calls. Plan: [graphics card](gpu-plan.md).
3. **As games ask:** steering around enemies and network play.

Broad changes start in an [issue](https://github.com/levy3497/Cry-Less-Engine/issues). The [decisions](../decisions/README.md) record the criteria.
