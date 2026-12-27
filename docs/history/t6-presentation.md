# T6 · Resolution and verifiable presentation

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../project/roadmap.md) for the state of the engine.

**First delivery integrated.** T6-01 fixed the baseline. T6-02 and T6-03 delivered the opening resolution in the scope of [issue #13](https://github.com/levy3497/Cry-Less-Engine/issues/13). The reference game (removed in 12/2026) provides the functional criteria. T6-04 handled resizing and resumption in a separate PR after the T6-02–03 base.

## Problems and order of work

| Observed problem | Evidence in the baseline | Delivery |
| --- | --- | --- |
| 768 × 512 image with no user adjustment | CLI and session created the same fixed window. Surface, depth, readback and report used constant dimensions; the shader projected with 3:2 aspect. | T6-02 and T6-03 in the same initial resolution PR. |
| Window with reduced space at high scale or monitor change | Both paths used a fixed physical size and there was no contract for change during execution. | T6-04 in its own PR with resizing, DPI and resumption. |
| Player and goal have close colors on victory | T5 captures show the cube turning green over the already green area. The structured state reports victory. | T6-06a, victory feedback distinguishable in the capture itself. |
| Strong shadow under the marker and an approximation that ignores the real outline | The floor shadow uses the box dimensions and an offset. The shape does not follow rotation. | T6-06b, fix the marker case first and measure cost. |
| Lighting and materials give little presentation freedom | Floor and objects use fixed lighting rules. Scenes have a panel texture and game specific styles. | T6-06c and T6-06d, each with its own scene and visual goal. |
| The game has no victory sound | The script checks state, capture and reset. No audio subsystem takes part in the transition. | T6-06f, a game event with an audible signal and verifiable lifetime. |
| Capture depends on drawing, readback and writing | The runtime uses a separate capture target. | Validate the functional contract before choosing any optimization. |

## T6-01 · Fix the baseline

On a clean checkout, run Orbit, Pair, the MCP demonstration and the replay. Check steps, capture and reset by the game script (removed in 12/2026). Use CI as the public reference; do not attach profiles, raw logs, hardware inventory or measurements from personal machines.

## T6-02 and T6-03 · First resolution delivery

T6-02 prepares projection, targets and readback with internal tests. T6-03 connects the public paths and checks compatibility with existing callers.

### Configuration contract

- The graphical CLI of `scene` and `game play` accepts `--width N --height N`. Use `width` and `height` in `run.start` in the JSON session and in `run_start` in MCP. The pair is optional. Omission uses `768 × 512`. The configuration belongs to the run and the schema 1 scene remains reusable.
- Each dimension is an integer from 1 to 4,096 physical pixels of client area. The area may have up to 2,073,600 pixels. CLI and session reject partial pairs, invalid values and overflow. MCP validates the individual fields in the SDK and passes the pair to the area validation in Rust. Graphics configuration also checks the device's texture and buffer limit.
- The renderer uses the physical client area given at opening. The `width` and `height` fields describe the effective size. When there is an adjustment, the report includes `requested_width` and `requested_height`. An empty or out of limits initial area returns `surface_size`. When the start fails, the scene stays stopped and can be started again.
- In this first delivery the window stayed fixed. Windowless readback, replay and scene format remained independent of graphics configuration.

### Projection, depth and capture

Derive surface, depth, capture target and metadata from the same effective dimension. Preserve the camera's vertical FOV and compute the horizontal one from the width/height ratio. The same projection serves procedural cubes, meshes and floor rays. Change projection parameters without resending geometry or invalidating static object data.

In the PPM, header and content must agree with the size of the captured frame. Align the GPU readback stride per row and discard the excess of each row before converting RGBA/BGRA to RGB. For `641 × 480`, each row has 2,564 useful bytes in RGBA readback and 2,816 bytes with 256 alignment. The final RGB has `641 × 480 × 3` bytes. Check the last columns and the passage between rows. Preserve atomic publication and behaviour on write errors.

### Acceptance matrix of the first delivery

| Check | Passing result |
| --- | --- |
| Omission and compatibility | CLI, JSON session and SDK stay at 768 × 512. Orbit, Pair and T4.2 pass. The default image preserves framing and reference regions on the same backend. |
| Size and aspect | 641 × 480, 1280 × 720 and 1920 × 1080 on environments that fit the client area. Window, report and PPM agree with the granted size. A frontal calibration geometry preserves the side ratio. Player, passage and goal stay identifiable at the accepted aspects. |
| Invalid inputs and recovery | Partial pair, zero, negative, fractional, above limits and out of range computation get a structured error. A following valid request starts the same scene with no partial state. |
| Game control | At 191, `em_jogo` at XZ `[0.5625, -2.5]`. At 192, `vitoria` at `[0.5, -2.5]` and position frozen until reset. Reset advances the round and returns to step 0, XZ `[0, 3]`. Capture and query keep round, step and position. |
| Memory and regression | Run the Rust and MCP suites and the available graphics matrix. Record every configuration adjusted by the system. Measure start, frame and capture at the accepted resolutions and note any increase not explained by area or readback. |

### Evidence of the first delivery

| Environment | Result |
| --- | --- |
| Baseline `e16703b` | Orbit, Pair, session and T4.2 demo on Wayland and X11 with software Vulkan. Windowless replay reproduced the seven checkpoints. |
| Linux on WSL, Wayland and X11 | The CLI matrix passed at the three resolutions with software Vulkan. Default PPMs of Orbit and Pair matched the baseline byte for byte. Replay matched too. The two Rust graphics tests, the MCP suite and the T4.2 demo passed on both displays. |
| Windows, D3D12 and Vulkan | The CLI matrix and the windowed MCP suite passed on both backends. Calibration checked cube and mesh proportions at all resolutions. |
| Contract and capture | Regressions cover rejected inputs, preservation of a stopped scene, new valid start, 641 pixel alignment in RGBA/BGRA and PPM size. In the commanded game, capture and query preserve round, step and position. |

The matrix uses [ci/resolution.mjs](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/ci/resolution.mjs), also run by the [CI graphics script](../../ci/display.sh). Requested sizes matched effective ones in the default matrix, including with initial scale 2 on Weston. In another trial, headless Weston with `kiosk-shell.so` and a 1024 × 768 output replaced the 641 × 480 request with 1024 × 768. CLI and session reported the request and the effective area. The MCP suite and the T4.2 demo also passed on that compositor, using the effective area to validate captures. PPM headers reflected the effective area, and the session confirmed the size of the whole file. The matrix checks visibility of player and goal. Visual inspection on Windows with D3D12 confirmed the passage reads at steps 0, 96 and 152 at the three resolutions. The commanded script confirmed positions and steps. Validation on Linux with a physical GPU remains open.

For cost collection, repeat Orbit with 1 frame to measure process duration up to first presentation and end. In another run, use 12 frames and capture on the last, with `CRYLESS_STAGE_PROFILE=1`. The `readback_wait`, `convert` and `publish` stages isolate the work after presenting the captured frame. In the local collection on D3D12, five runs per resolution were made, including the default. Cadence stayed close to vertical sync and capture cost grew with area. The collection is exploratory. A performance budget requires measurements on reference hardware.

## T6-04 · Resizing, DPI and resumption

The window started accepting resizing. The renderer applies the last valid physical area before the next frame, updates surface, depth and projection and avoids reconfiguring repeated sizes. Report and PPM use the dimensions of the presented frame. The client area remains subject to the budget of 4,096 pixels per side and 2,073,600 pixels, besides device limits; an empty or over budget area suspends presentation until it is valid again.

Suspension detected by zero size, occlusion or minimization prevents new frames. In the session, capture runs out its deadline with a recoverable error without publishing a partial file; restoring preserved the ID. On the keyboard, suspension clears input and clock. Commanded state stayed unchanged during resize, suspension and capture. Detection depends on the notifications and queries available in the window system: on Wayland, `is_minimized` gives no state and minimization may not be communicated. In that case the engine cannot guarantee suspension until it gets a usable signal from the compositor.

On Windows, the trial (removed in 12/2026) passed with Vulkan and D3D12: resized 641 × 480 to 803 × 521 at step 191, checked header and size of captures, minimized, confirmed timeout with no file, restored, and checked victory and reset. Existing tests checked input and clock clearing and projection update. On X11 with Xvfb and software Vulkan, an independent trial passed resize, total occlusion, capture timeout, restore and the 191/192/reset sequence. On Wayland, Weston nested in Xvfb adjusted the client area from 1024 × 768 to 803 × 521 at step 191; capture, report, victory and reset passed. On headless Sway, changing scale from 1 to 2 took the capture from 480 × 300 to 960 × 600 at step 191; after moving the window to the scratchpad, the capture expired without publishing a file and restoring preserved the ID until victory and reset. The CI graphics script on Wayland also passed with presentation notification on. Physical moves between monitors and visual inspection of extreme aspects are still missing.

## Borderless full screen

The mode was added to the CLI and to run opening by JSON and MCP. **F11** toggled between full screen and window. Trials on Windows with Vulkan and D3D12, Weston on Wayland and Openbox on X11 checked direct opening, transitions, PPM size, return to the 641 × 480 client area and preservation of the game from step 191 to victory and reset. A full screen opening regression was also added to the Wayland graphics script.

## T6-06 · Audiovisual deliveries

Use the reference scene as the starting point. Deliveries 06a–d and 06f have independent criteria; 06e is only considered if 06a shows the need. Each delivery uses fixed scenario, camera, step and backend, with visual comparison and measurement of frame and capture. The first reading of the problem may use the 768 × 512 reference captures.

| Delivery | Smallest verifiable change | Acceptance |
| --- | --- | --- |
| T6-06a · Victory feedback | An outline or marker in the victory state with shape and luminance contrast. | Present at 192, absent at 191 and after reset. Player and goal distinguishable in the capture, by shape too. No change to replay states. |
| T6-06b · Shadows | Adjust the goal's contribution to the contact shadow and check the barrier reads. | Compare floor regions at start, contact and passage. Measure capture and frame with few instances and with a larger reference scene. Only change technique if the approximation blocks the result. |
| T6-06c · Lighting | Set the intensity or position of the main light to improve contrast at the opening. | Paired captures show the opening and the barrier outline without losing the goal. Compatible reference in Orbit and Pair. Measure cost per frame. |
| T6-06d · Materials | Expose the minimum properties needed to tell player, barrier and goal apart. | Reference scene and old scenes load with the expected defaults. Compare material regions, resource bytes and cost of the change. |
| T6-06e · Animation and effects | Add brief motion to the feedback if the static version has an observable gap. | Duration and pose verifiable at a known step. Pause and reset end the effect predictably. Measure update and render time. |
| T6-06f · Audio | Emit a victory signal from the logical transition, with a test audio device or output. | Silence at 191, one shot at 192, silence on repeated frames and a new shot in the next round. Test pause, reset and unavailable device. Measure latency and processing. |

T6-06a added a light pink diamond over the purple player on victory. The MCP regression with D3D12 found pixels of the diamond at step 192 and confirmed absence at 191. The capture after reset matched the initial one. The script preserved positions, steps and restart. The static distinction of shape and luminance was enough in that trial. T6-06e stayed conditional on an observable gap.

T6-06b removed the goal marker's contribution to the contact shadow. D3D12 captures of start, contact and passage showed a lighter floor region beside the goal. Barrier and passage samples kept the same values. The MCP regression now checks the floor at these three points of the script. The exploratory collection included three 24 frame runs with the game scene and a 32 object scene, with drawing, copy and readback separated. Samples varied between runs. It served to compare the frame and capture path.

T6-06c added fill light concentrated at the barrier opening. The passage floor got lighter in D3D12 captures of start, contact and passage. Barrier and goal samples stayed stable. Orbit and Pair produced captures identical to the previous ones on the same backend. The frame and capture collection was repeated with the game scene and the 32 object load.

T6-06d allowed choosing panel, barrier or goal per object in the CLI and the MCP session. The D3D12 trial told the blue and green samples apart and checked the configuration was preserved in the scene report. The test confirmed the same 144 uniform bytes for two cubes and zero mesh bytes. The frame and capture collection was repeated at both loads.

T6-06f added a signal of about 250 ms to the victory transition. Opening the audio device was delegated to a thread. The in memory test confirmed silence at step 191, one signal at 192, silence on repeated frames, cancellation during pause and a new signal after reset. Absence of a device was also tested. On Linux, a test ALSA output recorded PCM through the session's normal path. Three runs confirmed silence before victory and measured the interval between the step 192 command and the first non zero PCM. Latency to the physical output and device cost remain pending.

## T6-08 · Capture observability

The local collection investigated whether CPU work after readback justified changing the capture path. Three D3D12 runs of 24 frames with capture on the last were used, at 768 × 512. The trial compared the game scene and a 32 object scene with the same camera. The second added 29 cubes to the reference scene and was run by the scene CLI.

The collection used the existing `pass_ns` and `copy_ns` events to separate drawing and copy on the GPU. The `readback_wait`, `convert` and `publish` events separated waiting, RGB conversion and publication on the CPU. Conversion was the largest CPU stage in the debug captures tried. The result motivated keeping a comparison in release mode and on reference hardware before proposing an engine optimization.

To repeat the collection, use `CRYLESS_STAGE_PROFILE=1` and `CRYLESS_GPU_TIMESTAMPS=1` and run `cryless game play --backend dx12 --frames 24 --capture FILE.ppm` with a new file per repetition. Copy samples depended on the device's timestamp support.

## T6-05 and T6-07 · Experimental trial for agents

T6-05 calibrated the procedure with It Was Right There. T6-07 repeated it on a second scene. The agent received the report and the defective revision, and the evaluation input stayed in a separate copy. In both rounds, the evaluator reapplied the test and the patch separately and confirmed failure before the fix and success after. The [results and limits](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/validacao/ensaios-com-agentes.md) were recorded with the protocol.
