# Maintaining Cry Less Engine

This page is for who maintains, reviews and integrates; to send a change, [CONTRIBUTING](../../CONTRIBUTING.md) is enough. It describes responsibility by area and the integration cycle. The model takes after the subsystem integration of the Linux kernel, without requiring permanent repositories or maintainers for each area.

## Review areas

| Area | Main paths | Specific check |
| --- | --- | --- |
| World, saved game and requests | `crates/engine/src/{lib,save,random,pause}.rs` | Replay, identity, saved file and text contract |
| Rendering and platforms | `crates/engine/src/render/`, `window.rs`, `ui.rs`, `ci/display.sh` | Geometry, passes, shadows, menus, windowless image and backends |
| Models and animation | `crates/engine/src/{model,textures}.rs` | Invalid file, pose, normals and transparency |
| Simulation and physics | `crates/engine/src/{physics,navigation,terrain}.rs` | Step, collisions, paths and replay |
| Audio | `crates/engine/src/audio.rs` | Voices, volume and running without a device |
| Tool | `crates/tool` | Protocol, test cases, creating and packaging games |
| Integration and documentation | `.github/`, `ci/`, `docs/`, manifests and lockfile | CI, independent tests, dependencies, ADRs and documentation |

The map does not change code ownership nor create crates. Changes that cross areas must identify the consumers and review the contract with the affected areas.

## Roles

- **Author:** implements a small change on their own branch and checkout. States scope, revision, tests, gaps and how to revert.
- **Reviewer:** assesses the diff and reproduces the evidence in a separate context. Does not accept the author's account alone; checks negative cases and contracts. An agent cannot be both author and only reviewer of the same change.
- **Integrator:** orders dependencies between PRs, confirms CI and the up to date state of the base, resolves conflicts without silently changing contracts.
- **Maintainer:** decides scope, compatibility and promotion. While there is a single maintainer account, review by another agent is recorded as technical evidence, not as a fictitious independent GitHub approval.

## Engineering principles

- Do not turn old recommendations into approved decisions without recording the choice.
- Do not claim that the engine builds, runs or reaches a performance level without reproducible evidence.
- Avoid empty modules that only anticipate a future structure.
- Compare maintenance, license, portability, performance and cost of replacement before adding a dependency.
- Preserve the separation between development tools and runtime, and treat agent tools as a public interface, validated and documented.

## Integration cycle

Continuous integration goes through `next` in every area, including urgent fixes, documentation and maintenance. `main` only receives milestones promoted by the maintainer; lagging behind `next` between promotions is expected. Branches in this repository are named as below (the integration gate checks it; branches from forks are free). The first part of the name groups work by subsystem, for example `physics`, `render`, `runtime`, `simulation`, `assets`, `audio` or `infra`. The accepted types are `feat`, `fix`, `docs`, `test`, `refactor`, `ci`, `chore`, `perf`, `build` and `revert`. Use lowercase letters without accents, digits and hyphens. The subsystem starts with a letter and the subject with a letter or digit.

```text
<subsystem>/<type>/<subject> -> PR -> next -> promotion PR -> main
physics/feat/collision       -> PR -> next
render/fix/shadows           -> PR -> next
```

1. **Proposal:** an issue for broad changes; a small fix may be described in the PR. Define the problem, the missing general capability and the observable criterion. If the capability exists, use it in the game without editing the engine.
2. **Implementation:** a short branch per task, from the right base. A change of API, persistence, graphics representation or security needs an ADR when it changes an architectural decision. Identify migration and consumers.
3. **Verification:** a small PR, with area review and positive and negative tests. Protect the oracles against silent changes; intentional contract changes need explicit review. Green CI on the last head does not replace behaviour validation.
4. **Integration:** merge features one at a time, validating the combination with the current base. If a regression shows up, stop new integrations and fix or revert the cause.
5. **Promotion:** freeze new changes of the candidate series; open a `next` → `main` PR. Validate the exact revision and, if the base or the head changes, repeat the affected checks. Use a merge commit to preserve the ancestry of the integration branch; do not squash or rebase the whole series. Check the CI on `main` after integration and sync `main` → `next` by PR before the next series. Do not publish a release from a candidate with regressions.
6. **Published regression:** stop promotions, open a fix or revert from `next` and validate the series before promoting. Urgency does not waive the checks.

Keep the protection of the permanent branches, including against automatic deletion. Do not rewrite their history. A new permanent tree per subsystem is only justified when there is enough volume and real maintainers.

On `next`, update a branch only when there is a conflict or the change depends on what went in; after merging a series, check the CI of the push. GitHub may remove task branches after integration. Do not implement a broad rewrite in a fix or documentation PR.

## Protection and decisions

The maintainer is responsible for triage, for decisions on scope and compatibility and for merges, and may delegate with explicit scope. The author of a change is not its only reviewer.

The protection of `main` and `next` requires a pull request, green CI and resolved conversations; for `main`, the branch must also be up to date with the base. It blocks direct push, force push and deletion, including for administrators. The rule is set to zero required approvals while there is a single maintainer, who can then merge their own pull requests through the protected flow. When there is a second maintainer with write access, review this policy and consider requiring an independent approval.

## Quality gates

The four [CI](../../.github/workflows/ci.yml) checks are required on both lines: Rust / ubuntu-24.04, Rust / windows-2025, Vulkan / wayland and Vulkan / x11. The [development guide](../guides/development.md#continuous-integration) describes how to reproduce them. The [integration workflow](../../.github/workflows/integration.yml) requires `Integration source` on `next` and `Promote from next` on `main`. To sync after a promotion, use `main` itself as the source of the PR to `next`.

- Render: positive and negative image results; culling, shadows and counts in `describe`.
- Models and saved games: malformed file, invalid reference and rejection with a clear error, without overwriting.
- Tool: structured errors, time limits and cases that fail when they should.
- Simulation, audio and animation: the same input gives the same result in a new process; works without a device.
- Dependencies and CI: lockfile, license, portability and independent review of changes to the checkers. Keep workflow permissions minimal.

Distinguish headless tests, software Vulkan, physical GPUs and audio devices. Do not count as run a test skipped for lack of an adapter. State coverage gaps without publishing personal specifications, absolute paths, raw logs or results from personal computers.

## Generality and pilot criterion

The goal is that each game uses the engine as a library, without rewriting the core. Engine changes must add general purpose capabilities. Integrate short series of verifiable features and fixes. Assess regressions, conflicts and rework after promotions before adding bureaucracy.

Process reference: [Linux kernel documentation](https://docs.kernel.org/process/2.Process.html).
