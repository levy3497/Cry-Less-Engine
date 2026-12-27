# Development

The workspace has three packages: the library in `crates/engine`, the `cle` tool in `crates/tool` and the demo in `crates/demo`. The [historical graphics experiment](../history/prototypes/wgpu-window/README.md) has its own manifest and lockfile and stays outside the workspace.

## Setup

Follow the [installation](installation.md) and, at the repository root:

```sh
rustup component add rustfmt clippy
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --locked -- --ignored
```

The last line runs the image tests. They do not open a window, but need a GPU or a software Vulkan driver. The tool's cycle test creates, builds and packages a whole game, so it takes a while. `WORLDS=300` raises the number of random maps in the navigation tests.

Every new test must catch a planted defect: break the code on purpose, see the test fail and undo.

## Continuous integration

The [workflow](../../.github/workflows/ci.yml) answers to pull requests, pushes to `next` and `main` and manual runs. The Rust and Vulkan jobs are required on both lines, besides the integration gate of the branch; `Game / windows-2025` does not block the merge, so check its result.

| Job | What it checks |
| --- | --- |
| Rust / ubuntu-24.04 | formatting, Clippy, unit tests and the guide examples |
| Rust / windows-2025 | formatting and unit tests; Clippy only runs here when the target is `main` |
| Vulkan / wayland | real window on Weston and image tests |
| Vulkan / x11 | real window on Xvfb and the test that creates, checks and packages a game |
| Game / windows-2025 | that same test on Windows; in a pull request to `next`, only when the tool, the demo, the dependencies or the workflow change |

The [AI benchmark](../../bench/README.md) has its own workflow, which does not block the merge.

The build cache uses `actions/cache`, pinned by SHA; the key includes the system, the compiler version and `Cargo.lock`. Only pushes to `next` and `main` save it. A new push to the same pull request cancels the previous run, and one failure does not cancel the other jobs.

When a change only touches inert documentation Markdown, the same jobs validate the diff and UTF-8 without building. Any other file, a change to the classifier or an uncertain comparison goes through the full CI. The rule is in [`ci/docs_only.py`](../../ci/docs_only.py), with tests next to it.

### Real window on Linux

```sh
sudo apt-get install -y weston xvfb libasound2-dev libvulkan1 mesa-vulkan-drivers libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1
sh ci/display.sh wayland
sh ci/display.sh x11
```

The [script](../../ci/display.sh) uses lavapipe, a software Vulkan, and runs [`examples/window.rs`](../../crates/engine/examples/window.rs), which opens the window, takes 30 steps and exits with an error if no frame was presented. First it checks that the same program fails without a display server. For X11, display `:91` must be free. The test does not check the window's pixels, and no job covers a physical GPU.
