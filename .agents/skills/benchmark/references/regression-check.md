# Regression check

`query-bench` measures the Query CLI on pinned real-world projects. Use
`perf:check` to catch large regressions in a change, and `perf:record` to
track how runtime and memory shift as features land.

## Table of contents

- [Run the check](#run-the-check), L:17
- [Read the result](#read-the-result), L:35
- [Record results](#record-results), L:54
- [Measure live component impact](#measure-live-component-impact)
- [Inputs and cache](#inputs-and-cache), L:71
- [Add a workload](#add-a-workload), L:89
- [Change an input revision](#change-an-input-revision), L:117
- [Synthetic inputs](#synthetic-inputs), L:128

## Run the check

```sh
mise run perf:check                              # every workload
mise run perf:check --only primer-react          # one project
mise run perf:check --only primer-react --runs 9 # more runs for a noisy result
mise run perf:check --baseline <rev>             # compare against another revision
mise run perf:check --only primer-react/component-render --trace /tmp/query-trace.json
```

- `--trace <path>` writes the benchmark process runs to a Chrome trace event
  file that can be opened in [Perfetto](https://ui.perfetto.dev/). Each Query
  command is a duration event; the category distinguishes `baseline` from
  `candidate`, and event arguments include the workload, command, binary,
  working directory, and Rayon thread setting. Warmups and baseline commands
  that exit unsuccessfully are included. `perf:record` also accepts `--trace`.
- The candidate is the working copy, including uncommitted changes. The
  baseline defaults to `HEAD`, which is `@-` in a jj checkout. In a Git
  checkout, `HEAD` already contains committed work, so pass
  `--baseline HEAD~1` after committing.
- Both binaries use the `benchmark` profile and this checkout's toolchain.
  Baseline builds are cached by commit.
- Each binary runs once to warm up, then the two binaries alternate. The
  report shows median and `[min..max]`.

## Read the result

| Exit code | Meaning |
| --- | --- |
| 0 | No metric exceeded the threshold. |
| 1 | `REGRESSION` on time or peak RSS. Rerun that workload with `--only` before treating it as real. |
| 2 | Not measured: a download, build, or candidate run failed. Report it as not measured, not as passed. |

- A regression needs the median to rise more than the threshold (default
  +20%) and by at least 10ms or 1MiB, so jitter in very short runs is not
  flagged.
- `new` means the baseline could not run the workload, usually because the
  command does not exist yet. Only candidate numbers are shown.
- `noisy baseline` means the baseline's range was wider than the threshold.
  Close other heavy processes and rerun with more `--runs`.
- `peak rss` is the maximum resident set size from `wait4`. It is not the
  macOS peak memory footprint in [Peak memory on macOS](./peak-memory-macos.md).
- Stderr from the last run of each binary is in `.bench/logs/`.

## Record results

`benchmarks/results.jsonl` is the history of how Query performs as features
land. Each row describes the code in the commit that adds it; `parent` is the
commit that code is based on.

```sh
mise run perf:record     # as the last step before committing a change
```

Commit the appended rows with the change they measure. Compare rows only when
`machine`, `input`, and `args` (or `steps`) match. Git keeps rows from both sides
when branches that append rows are merged or rebased locally (`merge=union` in
`.gitattributes`).

```sh
jq -c '{parent: .parent[:12], workload, ms: .time_ms.median, mib: (.peak_rss_bytes.median / 1048576 * 10 | round / 10)}' benchmarks/results.jsonl
```

## Measure live component impact

Use `query-bench impact-session` to time several selectors in the same Query
process. It checks every page and the diagnostics against a fresh `list-many`
call and reports the first and follow-up latencies separately, with peak RSS
for the entire session. It runs one warmup session before the measured runs.

```sh
cargo build --locked --profile benchmark -p query-cli -p query-bench
target/benchmark/query-bench impact-session --binary target/benchmark/query \
  --root crates/query/tests/fixtures/component-splash-zone \
  --package @fixture/ui Button Missing
```

For a real-world measurement, use `query-bench fetch --only kibana` and pass
its checkout as `--root` with `--package @elastic/eui EuiButton EuiFlexGroup`.

## Inputs and cache

- Inputs are GitHub archives at the pinned `rev`, downloaded with `gh` and
  extracted into `.bench/inputs/`.
- Private projects and workloads go in `benchmarks/workloads.local.toml`. It
  uses the same format as `workloads.toml`, can refer to its projects, and is
  ignored by Git. `perf:record` writes its rows to the ignored
  `benchmarks/results.local.jsonl`, so private names and results stay out of
  tracked files.
- Each extracted input gets an empty `git init`. Query applies `.gitignore`
  only inside a Git repository, so this makes an archive scan like a checkout.
- `.bench/` is ignored by Git. Remove it, including cached baseline builds,
  with:

```sh
mise run perf:clean
```

## Add a workload

Add a workload to `benchmarks/workloads.toml`, or the local manifest for a
private project, when a feature adds an expensive path that no existing
workload runs:

```toml
[[workload]]
name = "primer-react/error-list"
project = "primer-react"
args = ["error", "list"]
threads = [1, 8] # optional; omit to use Rayon's default
```

To measure a session of related queries against the same input, use `steps`
instead of `args`. Steps run in order as separate processes. Time is the sum
across steps, and peak RSS is the largest step's.

```toml
[[workload]]
name = "primer-react/session"
project = "primer-react"
steps = [
  ["workspace", "list"],
  ["workspace", "module", "list", "packages/react"],
]
```

## Change an input revision

Change `rev` only on purpose and in its own commit. A new revision changes
the input, so earlier results are no longer comparable.

```sh
gh api repos/primer/react/commits/HEAD --jq .sha
```

The manifest accepts only full 40-character SHAs.

## Synthetic inputs

Real projects come first. Add a generated input only when a workload needs a
shape that no pinned project has, such as many more modules than the largest
one. Add it as a new project source in
`crates/query-bench/src/manifest.rs`. Generate it deterministically into
`.bench/`, so the same manifest entry always produces the same input.
Projects name their generator with `generate` instead of `github` and `rev`:

```toml
[[project]]
name = "installed-icons"
generate = "installed-icons"
```

Bump the generator's version in `manifest.rs` when its output changes.
