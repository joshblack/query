# Design-system release impact with `query`

`query` can locate static evidence of component usage in a consumer checkout.
It is a way to find what to inspect and test, not a way to certify an update
as safe. Run it against each consumer repo you intend to update.

## Find the affected consumers today

| What changed? | Where to start | What the result means |
| --- | --- | --- |
| A published export or import path was removed, moved, or renamed | Start with [`package list`](README.md#query-package-list) to get the versions in use. Use [`package export dependent list`](README.md#query-package-export-dependent-list) with the old version, public subpath, and exported name. Repeat for each affected version and public subpath. | Finds static importers and local re-exports, including modules that do not render JSX. The shorter [`package import-dependent list`](README.md#query-package-import-dependent-list) is direct-only. |
| A published component changed rendering or props | Use [`component impact list`](README.md#query-component-impact-list) with the exported name and `--package` set to the public import specifier. Omit `--prop` for a general behavior change or a new required prop; use it for an existing prop whose callers you want to inspect. | Finds JSX consumers and their downstream JSX consumers, but does **not** isolate the installed version. Keep these results separate from version-specific export dependents. |
| A component belongs to a workspace in this repo | Use [`workspace entrypoint list`](README.md#query-workspace-entrypoint-list) and [`workspace entrypoint export list`](README.md#query-workspace-entrypoint-export-list) to inspect the public API, and [`workspace component list`](README.md#query-workspace-component-list) to find the source definition. Trace impact with the defining component ID or `path#binding`. | The public export name may differ from the defining binding. Use an exact source selector so same-named components do not get mixed into the result. Inspect the barrel source if you need to connect a re-export to its definition. |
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

For a prop change, the
[component usage fixture](../../crates/query/tests/fixtures/component-splash-zone)
exercises a different question:

```bash
query component impact list Button --package @fixture/ui --prop size
```

[`direct.tsx`](../../crates/query/tests/fixtures/component-splash-zone/direct.tsx)
passes `size` explicitly in `A` and uses a spread in `Spread`. Inspect
`explicit-prop` rows first; a `possible-spread` row requires checking the
spread's values. `downstream` and `possible-downstream` identify components to
exercise in tests, not proof that they forward that prop. Each row represents
a **consumer component**, with one representative JSX span. `A`, for example,
has two explicit sites but only one row. Inspect its source before editing
calls.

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

## CLI API review

Keep JSON on stdout, errors on stderr, opaque IDs for composition, and the
shared list envelope. Those are good defaults for agents. The biggest gains
are in **identity, coverage, and evidence**, not fewer words in command names.

| Priority | Finding | Recommended API behavior |
| --- | --- | --- |
| P0 | **An empty success can hide incomplete coverage.** Component impact forwards parse warnings to stderr, but [package usage skips invalid modules](../../crates/query/src/package_usage.rs#L215-L225) without reporting them. Component impact [selects from the usage graph](../../crates/query/src/insights.rs#L159-L189), so an unknown target and a target with no observed consumers can look the same. | Include structured target-resolution and coverage metadata (including skipped paths and reasons) in a versioned JSON report. Provide a strict mode that fails on unresolved targets or incomplete analysis; keep a resolved, fully scanned zero distinct. Test a typo, a known unused export, and a syntax error. |
| P0 | **Version-specific JSX impact cannot be expressed.** [The CLI selector](../../crates/query-cli/src/bin/query.rs#L219-L231) has no version, and [the matcher](../../crates/query/src/insights.rs#L164-L186) treats `--package` as a specifier *prefix*. It can combine multiple subpaths and versions in the same checkout. Export dependents can scope a version, but do not return prop or downstream JSX evidence. | Resolve the explicit tuple `package + version + subpath + exported binding` once and use it in both traces. Make exact subpath matching the default for that selector; make a package-wide search explicit. Test two versions of the same export and the same binding on multiple entrypoints. |
| P1 | **Discovery starts at the wrong level.** [`component list`](../../crates/query/src/components.rs#L74-L92) inventories project source, while [entrypoint export rows](../../crates/query/src/exports.rs#L23-L29) expose a name, kind, and span but not the defining module or component. A practitioner starting with a library and the name “Button” has to join inventories and resolve public aliases manually. | Offer a package- or workspace-scoped component lookup by public name. Return candidate versions and public entrypoints, export aliases, and a defining selector where resolvable. Show all candidates rather than silently picking one. |
| P1 | **The output identifies where to investigate, not what to migrate.** [Impact selects one site per edge](../../crates/query/src/insights.rs#L63-L78) and [returns a representative span per consumer](../../crates/query/src/insights.rs#L210-L240). [Export-dependent rows](../../crates/query/src/packages.rs#L25-L41) serialize kind and ID without source paths or import sites. | Keep the concise consumer view, but offer a paginated site view with repo-relative path, span, local name, evidence, and a trace through re-exports or wrappers. An agent should be able to cite each proposed edit, and a practitioner should be able to open the exact call site. |
| P2 | **A release spans repos, versions, and multiple changes.** [`--root` takes one checkout](../../crates/query-cli/src/bin/query.rs#L10-L18); each command [opens a new project](../../crates/query-cli/src/bin/query.rs#L453-L459). The current shell workflow repeats scans and asks callers to reconcile rows. | Once identity and coverage are reliable, allow batch queries against one checkout and aggregate per-repo reports outside the scan. Preserve repo and commit identity, exact target, and coverage for each result instead of merging opaque IDs across roots. |

In a three-workspace probe, `component impact list Button --package
@fixture/ui/controls` returned consumers on both `1.0.0` and `2.0.0`, including
one importing from `@fixture/ui/controls/nested`. The export-dependent query
for `1.0.0 ./controls Button` returned only the `1.0.0` workspace, module, and
component. Adding a malformed TSX file produced a warning for component
impact but none for the export-dependent query.

The first release-facing milestone should be a report for one exact public
component export in one consumer checkout. It should answer: **Did we resolve
the intended export, what files could we not analyze, which uses are
confirmed or possible, and where should someone look next?** A multi-repo
summary is only as trustworthy as those individual reports.
