# Capture and stability in T5 Nightly

> Historical record of the cycle named. Commands and limits reflect that revision; see the [current roadmap](../project/roadmap.md) for the state of the engine.

T5 Nightly was integrated in [PR #6](https://github.com/levy3497/Cry-Less-Engine/pull/6). [PR #10](https://github.com/levy3497/Cry-Less-Engine/pull/10) fixed the setup of the historical bench and adjusted the Pair comparison at the floor limit. The bench regressions passed on Linux with software Vulkan.

## Scope

- Preserve the complete publication of captures and the deadlines of the session contract.
- Exercise destination errors, window loss and resumption with reproducible regressions.
- Compare the default capture path with experimental alternatives without changing the default without review.
- Check Wayland and X11 separately and state the limits of automated coverage.

## Acceptance

The change must preserve the game script (removed in 12/2026), the session tests and the [recovery contract](../decisions/0010-run-recovery.md). Public results must come from reproducible tests or CI, without raw artifacts, profiles or data from personal computers.
