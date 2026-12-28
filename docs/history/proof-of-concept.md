# Cry Less Engine proof of concept

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../project/roadmap.md) for the state of the engine.

T0.1 specifies the acceptance test of the first milestone. The T4.2 script uses the local MCP client. The names below describe the expected behaviour and serve as examples for the test. The project follows the [project principles](../decisions/0001-project-principles.md) and the [agent tools](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/projeto/ferramentas-para-agentes.md).

## Input and operations

The contributor provides the local path of a minimal example project, valid and with no scenes, and a free destination for the image. The demonstration uses scene creation so the agent can check the effect of a change without editing internal files. The scene only needs to last until the end of the session.

Each request identifies the schema version, the operation and the request. Each reply repeats those fields and states success with data or failure with a diagnostic. The returned identifiers are stable during the session and must be used in the following steps.

| Operation | Input | Observable result |
| --- | --- | --- |
| Open project | Project path | Project identifier and empty scene list |
| Create scene | Project identifier, name `principal` and object `alvo` at the center | Scene and object identifiers, with effective name and position. The default camera frames a simple shape that contrasts with the background |
| Run | Project and scene identifiers | Run identifier and running state after rendering the first frame |
| Query state | Run identifier | Project, scene, object, name, position, run state and integer counter of frames rendered since the start |
| Query diagnostics | Project identifier | List of session events, possibly empty, with severity, operation, request, code, message and run when applicable |
| Capture | Run identifier and image destination | Image written, path, format, width and height in pixels, run and scene identifiers and number of the captured frame |
| End | Run identifier | Confirmation that the run ended |

Every failure includes a stable code, context of the affected input, probable cause and suggested action. The error must come in the reply itself even when the project did not open. Failures of operations on the open project also show in the diagnostics query.

## Validation on Windows and Linux

Repeat the script on Windows, Linux with native Wayland and Linux with X11, checking connection and backend per [ADR 0002](../decisions/0002-mvp-platform.md). Use the same revision and the same example project, in a graphical environment. Use only the structured interface to operate the engine.

1. Open the project and create the scene. Check the initial list and keep the returned identifiers.
2. Try to run a nonexistent scene. Check that the reply identifies the invalid reference, suggests using an existing scene and creates no run. Find the error in the diagnostics by request.
3. Run the created scene without reopening the project. Query the state and compare identifiers, name and position with the creation data. Confirm the counter is positive and advances between successive queries.
4. Capture and query the state again. Check that the captured frame is between the earlier and later counters, inclusive, in the same run. Open the image, check the declared dimensions and that the shape appears at the center on the contrasting background. An image with only the background fails the test.
5. Check there are no unexpected errors in the diagnostics and end the run. For a public report, state the revision, the affected step and the expected result, without attaching raw data. The milestone requires success on both systems.

The counter proves progress. There is no FPS, time or memory threshold, nor a requirement of pixel identical images.

## Outside the first milestone

Creating the project from scratch, persistence and reloading of the created scene, visual editor, asset import, physics, audio, animation, scripting and integration with AI models are left out. The script does not require windowless execution. The chosen transport is recorded in [ADR 0005](../decisions/0005-local-session.md).

## Reproduce the demonstration via MCP

Follow steps 1 and 2 of the [installation guide](../guides/installation.md) in a clean Git clone. At the root, with the desktop active and after building the current revision, run:

```sh
node tools/mcp/demo.mjs
```

For a ZIP or an environment without Git, use `node tools/mcp/demo.mjs REVISION_SHA`, replacing the placeholder with the full SHA of the built commit. The client does not check whether the binary is up to date. On Linux with both connections available, use one of the commands below to require a specific display.

```sh
env -u DISPLAY EXPECT_DISPLAY=wayland node tools/mcp/demo.mjs
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET EXPECT_DISPLAY=x11 node tools/mcp/demo.mjs
```

The client checks the empty project, the `principal` scene, the intentional error, the correlation of diagnostics, the state of the `alvo` object, frame advance, the capture and the end. It checks the PPM header, the file size and the contrast of three samples near the center against the corners. This test detects an empty image, without assessing full visual fidelity.

Each run produces its own folder in `target/evidence/`. The result `T4.2 OK` means success. The folder holds the arguments and structured replies in `calls.jsonl`, the PPM capture and, on success, `result.json` with revision, environment, checks and frames. Keep these files locally. They may include device and driver data. Do not publish them in issues or commits. The test uses a deterministic SDK client, without depending on an AI model.

## Coverage

The [CI workflow](../../.github/workflows/ci.yml) is the reference for automated results per revision. Graphics CI on Linux uses software rendering. The script sets no performance target nor certifies physical hardware.
