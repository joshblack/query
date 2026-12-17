# AGENTS.md

## Commit messages

Use Conventional Commits by default for commit messages, such as `feat:`, `fix:`, `docs:`, or `chore:`. Include a scope when it adds useful context.

## Pull requests

Use the repository pull request template when creating a pull request. Keep any closing issue references (`Closes`, `Fixes`, or `Resolves`) at the top of the pull request body.

## Changesets

Add a changeset when a change affects consumers of the published `@joshblack/query` package. See the [changesets skill](.agents/skills/changesets/SKILL.md).

## Performance

Run `mise run perf:check` before finishing a change to project discovery, parsing, resolution, or query execution. Report the baseline, the workloads, and the time and peak RSS deltas. If the check cannot run, report the result as not measured, not as passed. As the last step before committing such a change, run `mise run perf:record` and commit the appended `benchmarks/results.jsonl` rows with it. See the [benchmark skill](.agents/skills/benchmark/references/regression-check.md).
