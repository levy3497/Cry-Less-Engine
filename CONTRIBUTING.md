# Contributing

Small pull requests are welcome, from people and from AI agents. You do not need to ask first, or to read anything besides this page. The project is in early alpha, so interfaces may still change.

## Your first pull request

1. Install what the [installation guide](docs/guides/installation.md) lists.
2. Fork the repository, then clone your fork and create a branch from `next`:

   ```sh
   git clone --branch next https://github.com/YOUR-USER/Cry-Less-Engine.git
   cd Cry-Less-Engine
   git switch -c my-change
   ```

3. Make one change. If it changes behaviour, add a test that fails without it.
4. Check it:

   ```sh
   cargo fmt --all
   cargo test --workspace --locked
   ```

   On a slow computer, run only the tests near your change, say so in the pull request and let CI do the rest. A change to documentation alone needs neither command.
5. Push and open a pull request **against `next`** (GitHub suggests `main`: change it). Say what changed and how you checked it.

CI then builds and tests on Windows and Linux. On your first pull request it may wait for the maintainer to start it. The maintainer reviews and merges.

## What to pick up

None of these needs an issue first. To avoid two people on the same one, open a draft pull request early.

**Without writing code**

- Run the [demo](README.md#try-it) on your graphics card, sound device or controller and send [test feedback](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=test_feedback.md). CI only has software graphics and no audio, so this is real help.
- Follow the installation guide on your system and fix whatever it gets wrong.
- Make a small game with [`cle`](crates/tool/README.md) and [open an issue](https://github.com/levy3497/Cry-Less-Engine/issues/new?template=feature_request.md) for what was missing or confusing.

**Small changes to the engine** (in `crates/engine/src`; each keeps today's behaviour as the default)

- Sound volume always halves 10 m from the camera (`HALF_VOLUME_AT` in `audio.rs`). Let the game choose the distance.
- Paths treat every walker as climbing 0.3 m (`navigation.rs`, the `shortcut:` comment above `climb`). A walker with a lower step can get a path it cannot walk.
- All controllers count as one (`input.rs`). Number them, so that two people can play on one screen.
- Decal pictures are all resized to 256 pixels (`SIDE` in `render/decals.rs`). Let a game ask for sharper ones.

More known limits are marked with `shortcut:` comments in the code. Bigger goals are in the [roadmap](docs/project/roadmap.md).

## A few rules

- The engine is general: nothing specific to one game, scene or asset.
- Ask in an issue before a broad change, a new dependency or a change to a [recorded decision](docs/decisions/README.md).
- Everything here is public: no secrets, personal paths, raw logs or screenshots of your desktop.
- Contributions are under the [MIT license](LICENSE).

How review, branches and releases work on the maintainer's side is in [maintenance](docs/project/maintenance.md); you do not need it to contribute.
