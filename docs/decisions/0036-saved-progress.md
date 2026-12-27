# 0036 — Saved progress

> **Implementation status:** Integrated in the scope of saved names; it is not a full savegame.

Original status: Proposal, 2026-12-22.

## Context

A game kept nothing between openings.

## Decision

- `actions.*.save` stores a name. `texts[].saved` shows the line when the name is stored. Up to 32 names per program.
- R does not erase progress.
- Only keyboard play (`game play` and the package) reads and writes. Session, `game auto` and tests start empty, to give the same result on any computer.
- The file lives in the user data folder, by project ID, because the package folder may not allow writing: `%LOCALAPPDATA%\CryLessEngine\<id>\progress.json` on Windows and `$XDG_DATA_HOME/cryless/<id>/` on Linux. `CRYLESS_DATA_DIR` changes the folder.
- A corrupted, too large, other project or unknown schema file does not prevent opening, produces a console warning and is not overwritten.

## Alternatives

Writing inside the package fails in a protected folder and mixes the player's progress with the project. A free JSON state would give the project more power, but asks for read rules no current game needs.

## Limits

Two projects with the same ID share progress. There is no command to erase; delete the file.
