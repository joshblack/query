# Recipes

Command chains for common tasks. Each recipe uses `jq` to keep output small.

## Table of Contents

- [Orient in a project](#orient-in-a-project), L:14
- [Find where a package export is used](#find-where-a-package-export-is-used), L:30
- [Find unused package exports](#find-unused-package-exports), L:52
- [Check the impact of a component or prop change](#check-the-impact-of-a-component-or-prop-change), L:82
- [Check the impact of a CSS Modules change](#check-the-impact-of-a-css-modules-change), L:99
- [Understand a component](#understand-a-component), L:111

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

## Check the impact of a component or prop change

```bash
query component impact list <Name> --package <pkg> --prop <prop> \
  | jq -r '.rows[] | "\(.degree)\t\(.evidence)\t\(.path)#\(.binding)"'
```

- `degree` `1` rows render the component directly. Higher degrees render it
  through other components.
- `evidence` tells how a row matched. `possible-spread` means the caller
  spreads props, so it may pass the prop. Check these by hand.
- Omit `--package` for a project component, or select it by
  `<module>#<Binding>`.

Before you remove or rename a prop, read the current props with
`query component props <module>#<Binding>`.

## Check the impact of a CSS Modules change

```bash
query style impact src/Button.module.css '.root:hover' --property background-color \
  | jq '{rules, rows: [.rows[] | {degree, at: "\(.path)#\(.binding)", overrides: (.overrides | length)}]}'
```

- `degree` `0` rows use a class from the selector directly.
- Rows with `overrides` have competing declarations for the same property on
  the same element.
- Quote the selector so the shell does not expand it.

## Understand a component

```bash
query component props <module>#<Binding> | jq '.props[] | {name, type, optional, default}'
query component render <module>#<Binding> --output tree
query component dependency list <module>#<Binding> --max-depth 1
```

`props` also has `type` and `resolved` fields that describe where the props
type comes from.
