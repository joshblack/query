# Recipes

Command chains for common tasks. Each recipe uses `jq` to keep output small.

## Table of Contents

- [Orient in a project](#orient-in-a-project), L:15
- [Find where a package export is used](#find-where-a-package-export-is-used), L:31
- [Find unused package exports](#find-unused-package-exports), L:53
- [Check downstream effects of a design-system component change](#check-downstream-effects-of-a-design-system-component-change), L:83
- [Check the impact of a prop change](#check-the-impact-of-a-prop-change), L:120
- [Check the impact of a CSS Modules change](#check-the-impact-of-a-css-modules-change), L:133
- [Understand a component](#understand-a-component), L:147

## Orient in a project

```bash
query workspace list | jq -r '.rows[] | "\(.path)\t\(.name)"'
query package list | jq -r '.rows[] | "\(.name)@\(.version)"'
query component reuse list --page 1 --per-page 20
```

For one workspace:

```bash
query workspace entrypoint list <workspace>
query workspace dependency list <workspace>
query workspace component list <workspace> | jq -r '.rows[] | "\(.path)#\(.binding)"'
```

## Find where a package export is used

1. Get the exact version: `query package list | jq '.rows[] | select(.name == "<pkg>")'`
2. List the used subpaths, including namespace imports and star re-exports:

   ```bash
   query package entrypoint list-used <pkg> <version> | jq -r '.rows[].subpath'
   ```

3. Trace the export at each relevant subpath, then resolve module IDs to paths:

   ```bash
   query package export dependent list <pkg> <version> <subpath> <name> \
     | jq -r '.rows[] | select(.kind == "module") | .id' \
     | while IFS= read -r id; do
         query module source "$id" | jq -r .path
       done
   ```

Use `package import-dependent list` instead to skip modules that only reach
the export through a local re-export.

## Find unused package exports

Find candidates by comparing what an entrypoint exports with explicitly named
imports and re-exports. The external package must be installed in `node_modules`.
This is not proof that an export is unused: `package export list` omits namespace
member usage and star re-exports, and package scans silently skip invalid modules.

```bash
(
  set -o pipefail
  tmp=$(mktemp -d) || exit 1
  trap 'rm -rf -- "$tmp"' EXIT
  query package entrypoint export list <pkg> <version> <subpath> \
    | jq -r '.rows[].binding' | sort > "$tmp/all" &&
  query package export list <pkg> <version> --subpath <subpath> \
    | jq -r '.rows[].binding' | sort > "$tmp/used" &&
  comm -23 "$tmp/all" "$tmp/used"
)
```

For each candidate, trace its users with
`query package export dependent list <pkg> <version> <subpath> <name>`.
Manually verify the source, including namespace access, re-export chains, and
skipped invalid modules, before removing anything; an empty trace is not proof
of absence.

Do not use this comparison for a linked workspace: `package export list` excludes
imports resolved to project modules. Replacing only the first list with
`workspace entrypoint export list` does not make the comparison workspace-aware.

## Check downstream effects of a design-system component change

Run these queries in each consuming project you can access, preferably before
renaming or removing the component or prop. Query only sees the project rooted
at `--root`; results do not cover other repositories or deployed consumers.

1. Identify the component and its public surface. For a workspace component,
   inspect its props and relevant published entrypoints:

   ```bash
   query component props '<module>#<Binding>'
   query workspace entrypoint list <workspace>
   query workspace entrypoint export list '<workspace>#<subpath>'
   ```

2. Find all direct and downstream renderers before narrowing to a changed prop:

   ```bash
   query component impact list '<module>#<Binding>' \
     | jq '.rows[] | {degree, evidence, path, binding, span}'
   ```

   For an installed design-system package in a consuming project, use
   `query component impact list <Name> --package <pkg>` instead. Check each
   relevant public import specifier or subpath.

3. Inspect the returned JSX sites and their surrounding components. Prioritize
   direct callers, then downstream wrappers and screens; use their existing
   tests, stories, and examples to plan behavioral, accessibility, and visual
   regression checks. Verify those checks manually: a render relationship does
   not establish runtime behavior or identify all affected tests.

For a specific prop or CSS change, narrow the review with the recipes below.
Inspect stderr for skipped invalid modules, and independently check dynamic
usage, non-JSX consumers, and consumers outside the scanned project. An empty
result is not proof that a change is safe.

## Check the impact of a prop change

```bash
query component impact list '<module>#<Binding>' --prop <prop> \
  | jq '.rows[] | {degree, evidence, path, binding, span}'
```

For an installed package, replace the selector with `<Name> --package <pkg>`.
`--prop` filters the first render hop, so also use the unfiltered query above
for default, behavior, or visual changes that can affect every caller.
`degree` 1 is direct; higher degrees are downstream. Check `possible-spread`
and `possible-downstream` manually: a spread may not include the prop.

## Check the impact of a CSS Modules change

```bash
query style impact src/Button.module.css '.root:hover' --property background-color \
  | jq '{rules, rows: [.rows[] | {degree, at: "\(.path)#\(.binding)", overrides: (.overrides | length)}]}'
```

- `degree` `0` rows use a class from the selector directly.
- Rows with `overrides` have competing declarations for the same property on
  the same element; inspect them and verify the actual cascade in a browser.
- Quote the selector so the shell does not expand it.
- Dynamic class names, CSS nesting, and third-party implementations may not
  be traced. Inspect affected states, themes, and responsive conditions manually.

## Understand a component

```bash
query component props <module>#<Binding> | jq '.props[] | {name, type, optional, default}'
query component render <module>#<Binding> --output tree
query component dependency list <module>#<Binding> --max-depth 1
```

`props` also has `type` and `resolved` fields that describe where the props
type comes from.
