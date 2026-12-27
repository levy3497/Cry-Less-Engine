# Contributing

Cry Less Engine is in early alpha. Interfaces and formats may change while technical proofs validate the engine. When changing a contract, describe the impact on consumers and how to migrate.

## Before proposing a change

1. Read the [repository overview](README.md), the [project vision](docs/project/vision.md) and the [engine architecture](docs/project/architecture.md).
2. Check the [decision records](docs/decisions/README.md).
3. See whether the proposal changes an already recorded decision. Architectural changes must include or update an ADR.
4. Describe the problem and the observable completion criterion before proposing an implementation.

## Principles for changes

- Do not turn old recommendations into approved decisions without recording the choice.
- Do not claim that the engine builds, runs or reaches a performance level without reproducible evidence.
- Prefer small changes with a clear goal and scope.
- Avoid adding empty modules only to anticipate a future structure.
- Do not introduce dependencies without comparing maintenance, license, portability, performance and cost of replacement.
- Preserve the separation between development tools and runtime.
- Treat agent tools as a public interface, validated and documented.
- Use the public interfaces to create projects and content. Change the runtime only to implement missing general capabilities, with a contract and a regression test.

## Code and validation

Every change must say how it was validated. Use tests, builds and inspections suited to the scope. Report the commands, the sanitized results and the coverage gaps. Do not hide known failures.

## Public information

Issues, pull requests, commits and attachments are public. Include only the revision, a minimal reproduction and sanitized results. State system and backend only if needed to understand the problem.

Do not publish personal configuration, collection reports, performance tests of personal computers, raw logs or desktop captures. Use relative paths or placeholders. Also review the diff, the attachments and the commit message before publishing.

## Pull requests

1. Open an issue to discuss broad changes and agree on scope before implementing. For a small fix, the pull request itself may describe the problem.
2. Work on your own branch, from the correct base stated below. If you contribute from outside, use a fork.
3. Fill in the pull request template with the goal, the tests run and links to related issues and ADRs. Changes to contracts between modules must identify consumers and compatibility impact.
4. Resolve review conversations. The required CI checks Rust on Ubuntu and Windows and Vulkan on Wayland and X11. For `main`, the branch must be up to date with the base before merging; for `next`, it need not. Changes after review must be assessed again.

## Branches

- `main` is the line of milestones promoted by the maintainer, not the development base.
- `next` is the continuous development line and receives every change, including urgent fixes, documentation and maintenance. Create the branch from `origin/next` and open the PR against `next`.
- Only the `next` of this repository may promote a series to `main` by PR. After the promotion, sync `main` with `next` by PR before starting another series.
- Use `subsystem/type/subject` in lowercase, for example `physics/feat/collision`, `render/fix/shadows` or `infra/ci/next-promotion`. See the types in [maintenance](docs/project/maintenance.md).
- On `next`, update the branch only when there is a conflict or the change depends on what went in; after merging a series, check the CI of the push. GitHub may remove task branches after integration. Preserve the permanent branches `main` and `next`; never use force push to fix a regression on them.

## Maintenance during alpha

The maintainer is responsible for triage, for decisions on scope and compatibility and for merges. Anyone may report a problem, propose a change, open a pull request or take part in review. People and agents who prepare patches follow the same contribution flow. The author of a change is not its only reviewer. The maintainer decides the integration and promotion of each series, and may delegate responsibilities with explicit scope.

The protection of `main` and `next` requires a pull request, green CI and resolved conversations. It blocks direct push, force push and deletion, including for administrators. The rule is set to zero required approvals while there is a single maintainer, who can then merge their own pull requests through the protected flow. When there is a second maintainer with write access, the maintainers should review this policy and consider requiring an independent approval.

The [maintenance guide](docs/project/maintenance.md) shows how to route changes by area and follow regressions after merging a PR.

Tie behaviour changes to their acceptance criteria. Do not implement a broad rewrite in a fix or documentation PR.

The current license of the repository is MIT. Contributions must be compatible with it.
