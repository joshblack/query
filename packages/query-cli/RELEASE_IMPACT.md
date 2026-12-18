# Design-system release impact with `query`

`query` can locate static evidence of component usage in a consumer checkout.
It is a way to find what to inspect and test, not a way to certify an update
as safe. Run it against each consumer repo you intend to update.

## Find the affected consumers today

| What changed? | Where to start | What the result means |
| --- | --- | --- |
| A published export or import path was removed, moved, or renamed | Start with [`package list`](README.md#query-package-list), then use [`package export impact list`](README.md#query-package-export-impact-list) with the exact old version, public subpath, and exported name. | The report combines version-specific import/re-export dependents and JSX evidence. `traceSites` includes source spans; `coverage` lists skipped paths. |
| A published component changed rendering or props | Use [`package export impact list`](README.md#query-package-export-impact-list) with its exact package, version, subpath, and exported binding. Omit `--prop` for general behavior or new required props; use it for an existing prop. | Keeps same-named exports from other versions and entrypoints separate. The legacy [`component impact list`](README.md#query-component-impact-list) remains a package-prefix project search without version isolation. |
| A component belongs to a workspace in this repo | Use [`component lookup list`](README.md#query-component-lookup-list) with `--workspace` to connect a public alias to its defining selector. Use [`workspace component list`](README.md#query-workspace-component-list) to inventory local JSX components. | Lookup returns every matching public entrypoint and resolvable local definition rather than selecting one same-named component. |
| Styling, theming, or markup changed | Use component impact without a prop filter to pick consumer surfaces for visual and interaction checks. For a project CSS Modules selector, use [`style impact`](README.md#query-style-impact) to find JSX uses and possible overrides. | Selector-level evidence does not establish runtime cascade, theme or token behavior, or accessibility. Test the affected variants and states in consumers. |

For example, the
[package export fixture](../../crates/query/tests/fixtures/package-export-dependents)
exercises a breaking change to `Button` at `@fixture/ui/controls`. Run this
against that checkout:

```bash
query package export dependent list @fixture/ui 1.2.0 ./controls Button
```

Use the **exported** name `Button`, not a consumer alias such as
`PublicButton`. The fixture's [`base.ts`](../../crates/query/tests/fixtures/package-export-dependents/base.ts)
re-exports it, and
[`consumer.tsx`](../../crates/query/tests/fixtures/package-export-dependents/consumer.tsx)
renders it through another local module. The output mixes workspace, module,
and component rows: group by `kind` rather than treating `totalRows` as a
count of call sites. Use `workspace get` and `module source` to resolve IDs
when you need names, paths, or source.

For a project-wide exploratory prop search, the
[component usage fixture](../../crates/query/tests/fixtures/component-splash-zone)
exercises a broader, version-agnostic query:

```bash
query component impact list Button --package @fixture/ui --prop size
```

For a version-specific release review, use the exact export selector instead:

```bash
query package export impact list @fixture/ui 1.0.0 ./controls Button --prop size
```

[`direct.tsx`](../../crates/query/tests/fixtures/component-splash-zone/direct.tsx)
passes `size` explicitly in `A` and uses a spread in `Spread`. Inspect
`explicit-prop` rows first; a `possible-spread` row requires checking the
spread's values. `downstream` and `possible-downstream` identify components to
exercise in tests, not proof that they forward that prop. This legacy query
returns a **consumer component** with one representative JSX span. `A`, for
example, has two explicit sites but only one row. The exact export report also
provides a paginated site view; inspect source before editing calls.

For automated release review, pin the CLI version, record the checkout and
commit, keep stdout and stderr separately, and fetch every page you rely on.
Use the baseline checkout to find old usages before upgrading; rerun the
relevant queries and checks against the candidate upgrade.
Report direct and possible evidence separately. If a scan fails, warns, or
returns nothing, do not report the release as safe. An empty result means no
match was reported by that query, not that the repo is unaffected: ignored or
unparseable files, dynamically selected components, and runtime styling or
behavior can escape the static analysis. Run the relevant type checks and
consumer tests; add visual or interaction checks for UI behavior changes.
For several repositories, [`batch export impact list`](README.md#query-batch-export-impact-list)
accepts a manifest and keeps a separate report, repository name, commit, and
exact target for each checkout.

## CLI API review and implementation

Keep JSON on stdout, errors on stderr, opaque IDs for composition, and the
shared list envelope. Those are good defaults for agents. The biggest gains
are in **identity, coverage, and evidence**, not fewer words in command names.
The release-impact API recommendations below are implemented by the exact
export report, public-export lookup, site view, and batch command.

| Priority | Finding | Implemented behavior |
| --- | --- | --- |
| P0 | **An empty success can hide incomplete coverage.** Export usage can skip malformed modules, while component-impact names can be unresolved or have no consumers. | `package export impact list` returns `target.resolution` and structured `coverage.filesSkipped` entries. `--strict` rejects unresolved exports or incomplete scans; a resolved zero-consumer export remains distinguishable. |
| P0 | **Version-specific JSX impact cannot be expressed by the general selector.** A package-prefix search can combine versions and subpaths. | The new report resolves `package + version + subpath + exported binding` and uses that tuple for package dependency and JSX traces. Existing package-wide component impact remains available for discovery. |
| P1 | **Discovery starts at the wrong level.** Public aliases can differ from defining bindings. | `component lookup list` searches package versions or one workspace, returns each matching public entrypoint, and includes a defining selector when it can be resolved. |
| P1 | **A consumer row is not a migration site.** One representative span cannot identify every edit. | `traceSites` and `sites` are paginated. They include repo-relative paths, spans, local names, evidence, re-export routes, and component-wrapper traces; `components` remains the concise view. |
| P2 | **A release spans repos and versions.** One `--root` value cannot preserve repo identity when results are merged. | `batch export impact list` reads per-repository exact targets and emits isolated reports with repository name, root, commit, target, and coverage. Opaque IDs remain scoped to each nested report. |

In a three-workspace probe, `component impact list Button --package
@fixture/ui/controls` returned consumers on both `1.0.0` and `2.0.0`, including
one importing from `@fixture/ui/controls/nested`. The export-dependent query
for `1.0.0 ./controls Button` returned only the `1.0.0` workspace, module, and
component. Adding a malformed TSX file produced a warning for component
impact but none for the export-dependent query.

The report answers: **Did we resolve the intended export, what files could we
not analyze, which uses are confirmed or possible, and where should someone
look next?** Batch reports preserve the individual answers rather than
flattening them into one result set.
