# Overview

**Use when:** you need the mental model behind the queries: what a project,
workspace, module, component, entrypoint, and package mean here.

`@joshblack/query` reads a JavaScript or TypeScript project from disk and
answers questions about it. It parses source with [oxc](https://oxc.rs), and it
does not run your code or your build. Each query function opens the
project fresh, runs on a background thread, and resolves with plain objects.

## How the pieces fit together

```mermaid
flowchart TD
  project["Project root"] --> workspaces["Workspaces"]
  workspaces --> modules["Modules"]
  workspaces --> entrypoints["Entrypoints"]
  workspaces --> dependencies["Manifest dependencies"]
  modules --> imports["Imports and exports"]
  modules --> components["Components"]
  components --> props["Props"]
  components --> render["Render trees"]
  dependencies --> packages["Packages"]
  imports --> packages
```

| Item       | What it is                                                                            |
| :--------- | :------------------------------------------------------------------------------------ |
| Project    | The directory you pass as `root`. Paths in results are relative to it, with `/`.      |
| Workspace  | A directory with a `package.json`: the root, or a match for its workspace patterns.   |
| Module     | A `.js`, `.jsx`, `.cjs`, `.mjs`, `.ts`, `.tsx`, `.cts`, or `.mts` file.               |
| Component  | A JSX-producing function or wrapper, identified by its module and local binding.      |
| Entrypoint | A public subpath (`.` or `./x`) of a workspace or package and the module behind it.   |
| Package    | An external dependency declared in a manifest, with a resolved version.               |

## Workspaces

The root directory is a workspace when it has a `package.json`. Child
workspaces come from the root's `workspaces` patterns in `package.json` or its
`packages` patterns in `pnpm-workspace.yaml`, and each must have a
`package.json`. Exclusion patterns (`!pattern`) are supported.

A module belongs to its nearest workspace. Modules from nested workspaces are
not counted in their parent. A module outside every workspace has no owner.

## Modules

Module discovery respects `.gitignore` and `.ignore` files. It skips hidden
files and directories unless an ignore rule explicitly includes them, and
always skips `node_modules` and `.git`. Entrypoints can still point at ignored
files, such as build output, and those modules can be queried by ID.

Imports resolve relative paths, aliases from the nearest `tsconfig.json`, and
package entrypoints from `node_modules` or from a workspace with that package
name. Only static imports and re-exports are followed; dynamic `import()` calls
are not.

## Components

A component is an exported function or value that returns JSX, plus the
components it references in the same file. `memo`, `forwardRef`, and `lazy`
from `react` are recognized, including aliased imports. Props come from the
declared props type, destructuring, and (when a `tsconfig.json` applies) the
TypeScript checker. See [Components](components.md).

## Packages

Packages are direct external dependencies from every workspace manifest
(`dependencies`, `devDependencies`, `optionalDependencies`, and
`peerDependencies`). Versions come from the npm, pnpm, or yarn (v1 or berry)
lockfile when there is one, and from the manifest range otherwise. Workspace links (`workspace:` and
`link:`) are not packages. See [Packages](packages.md).

## IDs

Results identify items with opaque IDs, such as `w_q4qBWj1zWtM` for a
workspace or `m_61D7T4YOmFUSWyauif-jcA` for a module. IDs are derived from
project-relative paths, so they stay the same across calls as long as files do
not move. See [IDs](ids.md).

## What results look like

- List functions resolve with `{ rows, totalRows, page, pageSize, diagnostics }`.
- Single-item functions (`lookupWorkspace`, `moduleSource`, `componentProps`,
  and `componentRender`) resolve with their own shape.
- `diagnostics` lists modules that component queries skipped because they
  could not be parsed.

See [Queries](queries.md) for the full function and result reference.
