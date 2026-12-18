# AGENTS.md

## Commit messages

Use Conventional Commits by default for commit messages, such as `feat:`, `fix:`, `docs:`, or `chore:`. Include a scope when it adds useful context.

## Pull requests

Use the repository pull request template when creating a pull request. Keep any closing issue references (`Closes`, `Fixes`, or `Resolves`) at the top of the pull request body.

## Changesets

Add a changeset when a change affects consumers of the published `@joshblack/query` package. See the [changesets skill](.agents/skills/changesets/SKILL.md).

## Crate boundaries

Implement query functionality in `crates/query`. Keep `crates/query-cli` as a thin wrapper for argument parsing and output; do not put query logic in the CLI.

## Docs

Keep the docs in sync with the code in the same change. When a change affects the public API or behavior of a published package, update the docs that describe it:

- `@joshblack/query`: the matching reference in `packages/query/docs/references/`, the task table in `packages/query/docs/AGENTS.md` when you add or remove a topic, and the usage in `packages/query/README.md`
- `@joshblack/query-cli`: the [Commands](packages/query-cli/README.md#commands) table and the command's section in `packages/query-cli/README.md`, including its usage line, arguments and options, and example output. Mark each example with `<!-- fixture: <name> -->` so `cargo nextest run -p query-cli -E 'binary(readme)'` checks it against `crates/query/tests/fixtures/<name>`
- Package READMEs, the packages table in the root `README.md` when you add, rename, or remove a published package, and `.github/CONTRIBUTING.md` when setup, tasks, or the repository layout change

Check that the examples you touch still run against our fixtures and that relative links still resolve.

## Crate boundaries

Keep query behavior and analysis in `crates/query`. `query-cli` should only
parse CLI inputs, call `query`, and format output.

## Performance

Run `mise run perf:check` before finishing a change to project discovery, parsing, resolution, or query execution. Report the baseline, the workloads, and the time and peak RSS deltas. If the check cannot run, report the result as not measured, not as passed. As the last step before committing such a change, run `mise run perf:record` and commit the appended `benchmarks/results.jsonl` rows with it. See the [benchmark skill](.agents/skills/benchmark/references/regression-check.md).
