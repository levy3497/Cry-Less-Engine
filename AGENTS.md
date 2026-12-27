# Contribution instructions for agents

Read [CONTRIBUTING.md](CONTRIBUTING.md) and [maintenance](docs/project/maintenance.md) before working. These documents define the branch flow, the contracts and the integration criteria.

- Check `origin/next`, branch, current revision, checkout state and scope. Preserve other people's changes; do not reset, clean, force rebase or destructively check out shared work. Use a separate branch/worktree per task.
- Use the public interfaces to develop games; prefer `describe`, `query` and test cases when the question does not depend on pixels. Do not change the engine to insert a rule specific to a game, scene or asset. A missing capability must be handled as a general change, with an acceptance criterion.
- Keep changes small and limited to the agreed area. When crossing contracts, identify the consumers and record the decision and migration. Do not change test conditions to hide regressions.
- Run the applicable tests with the existing lockfile. Report commands, results, gaps and negative controls. Do not claim physical graphics coverage from a software test.
- Open development PRs against `next`; `main` only receives milestone promotions decided by the maintainer. Check the diff and the conversations; do not push directly, force push or merge your own change without the maintainer's decision and the required checks.
- Never publish data from a personal computer, absolute paths, credentials, raw logs or local performance reports. Documentation must distinguish current contracts from proposals and not duplicate existing policies.
