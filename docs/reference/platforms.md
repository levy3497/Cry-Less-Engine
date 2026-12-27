# Platforms

## Targets

[ADR 0002](../decisions/0002-mvp-platform.md) sets Windows and Linux with Vulkan, plus D3D12 on Windows. Validate native Wayland and X11 separately on Linux. In a mixed session, check whether the actual connection is Wayland.

[CI](../../.github/workflows/ci.yml) checks build and tests on Windows and Linux. Graphics coverage on Linux uses software and does not amount to certifying physical GPUs.

## Portability requirements

- Isolate operating system specific calls behind platform interfaces.
- Document the graphics and hardware features required.
- Keep configuration and saved games independent of the system whenever possible.
- Validate build and execution on both targets before declaring support.
- Distinguish support for the development environment from support for the distributed runtime.

The game window does not turn graphics validation on, also in development builds; `WGPU_VALIDATION=1` does. Windowless drawing (`shot`, tests) keeps validating.

## Open items

- Minimum Windows and toolchain versions.
- Linux distributions and system libraries.
- Driver versions and recovery from backend failures.
- Distribution in independent environments and physical validation of the package `cle pack` produces.

## Failures in the published game

In a release build, the first error or panic goes to `crash-<executable>.log`, in the data folder (`CryLessEngine` under `%LOCALAPPDATA%` on Windows, `cryless` under `$XDG_DATA_HOME` or `~/.local/share` on Linux; `CRYLESS_DATA_DIR` changes it). On Windows without a console, a window also shows it. Under `CLE_AGENT` and in development builds, nothing changes.

The card is requested with the default `wgpu` limits, or with its own when lower, and in the window the high performance one is preferred. A texture larger than the card accepts is taken in reduced.
