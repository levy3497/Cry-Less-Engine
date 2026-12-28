# Installation

The engine is built from source, on Windows or Linux.

## 1. Prepare the environment

Install [Git](https://git-scm.com/downloads) and [stable Rust via rustup](https://rustup.rs/). To open the window, use a desktop with Vulkan drivers or, on Windows, D3D12.

**Windows:** install the [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/) with the *Desktop development with C++* workload and the Windows SDK. Use the MSVC option of Rust and open a new terminal.

**Linux:** on Ubuntu 24.04, install the compiler and the window, sound and Vulkan libraries. For another distribution, find the equivalent packages.

```sh
sudo apt update
sudo apt install git build-essential pkg-config libasound2-dev libwayland-client0 libxkbcommon0 libxkbcommon-x11-0 libx11-6 libx11-xcb1 libxi6 libxrandr2 libxcursor1 libvulkan1
```

The Vulkan loader needs the driver your distribution indicates for your GPU.

## 2. Download and play the demo

```sh
git clone --branch next https://github.com/levy3497/Cry-Less-Engine.git
cd Cry-Less-Engine
cargo run --locked -p cle-demo
```

The first build downloads the dependencies. WASD walks, space jumps and Esc opens the pause menu. Without `--branch next`, the clone uses `main`, the milestone line.

## 3. Connect the agent

```sh
cargo build --locked -p cle
```

The executable is at `target/debug/cle` (`cle.exe` on Windows). Without arguments it is an MCP server over **stdio**. In your AI client, register a local server named `cle`, with the full path of this executable as the command and no arguments. The client starts the process when needed; there is no port or key. On Linux, also pass the variables of the graphical session if you want the game to open a window.

The path identifies your machine: do not publish this configuration.

## 4. Create a game

Ask the agent to use the `new` tool, or create it from the command line:

```sh
cargo run --locked -p cle -- new ../my-game
```

The created game points to this engine folder, so do not move it afterwards. The [`cle` guide](../../crates/tool/README.md) explains the work loop, the tools and the tests.

## If something goes wrong

| Symptom | How to fix |
| --- | --- |
| Command not found | Reopen the terminal and check `cargo --version`. |
| Linker error | Check the C++ tools and SDK on Windows, or `build-essential` on Linux. |
| `no window system` or failure to create the window | Run on a graphical desktop. On Linux, check `WAYLAND_DISPLAY` or `DISPLAY`. |
| `no GPU adapter` | Install the graphics driver of your card. |
| No tool in the client | Check that it accepts local stdio servers and that the executable path is complete. |

To update, close the server, run `git pull --ff-only`, build again and reconnect the client.
