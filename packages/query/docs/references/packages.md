# Packages

**Use when:** listing external dependencies and their versions, reading the
entrypoints and exports of an installed package, or finding where a package
version and its exports are used.

Package functions take the package `name` (such as `@fixture/ui`) and
`version` (an exact version, such as `1.2.0`) after `root`. Use the `name` and `version`
from a [`listPackages`](#listpackages-and-listworkspacepackages) row so they match what
the project declares.

## Choosing a query

| Question                                                    | Query                                                                |
| :---------------------------------------------------------- | :------------------------------------------------------------------- |
| Which packages and versions does the project use?           | [`listPackages`](#listpackages-and-listworkspacepackages)                       |
| Which packages does one workspace use?                      | [`listWorkspacePackages`](#listpackages-and-listworkspacepackages)             |
| What entrypoints and exports does an installed version have? | [`listPackageEntrypoints`](#listpackageentrypoints), [`listPackageEntrypointExports`](#listpackageentrypointexports) |
| Which workspaces and modules depend on a version?           | [`listPackageDependents`](#listpackagedependents)                          |
| Which modules import one export directly?                   | [`listPackageImportDependents`](#listpackageimportdependents)            |
| Which entrypoints and exports does the project actually use? | [`listUsedPackageEntrypoints`](#listusedpackageentrypoints), [`listUsedPackageExports`](#listusedpackageexports) |
| What uses an export, including through local re-exports?    | [`listPackageExportDependents`](#listpackageexportdependents)            |
| Where is every export of one or more packages imported and rendered? | [`listPackageUsage`](#listpackageusage)                         |

## How versions match

A module uses a package version when:

- The nearest installed copy of the package (`node_modules/<name>`, searching
  up from the module's directory) has that exact `version`, or
- No copy is installed and the module's workspace declares the package at
  that version.

This lets usage queries work before `npm install`, and keeps two versions of
the same package apart in a monorepo.

## `listPackages` and `listWorkspacePackages`

`listPackages` lists direct external dependencies from every workspace manifest.
`listWorkspacePackages` takes a workspace selector and lists only that
workspace's declarations.

```ts
const data = await listPackages({
  root,
});
```

```json
{
  "rows": [
    {
      "name": "mod",
      "version": "1.2.0"
    },
    {
      "name": "mod",
      "version": "2.3.0"
    },
    {
      "name": "mod-optional",
      "version": "~1.0.0"
    },
    {
      "name": "mod-root",
      "version": "1.1.0"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4,
  "diagnostics": []
}
```

- Rows sort by name, then version, and identical rows appear once.
- `version` is the resolved version from the project's npm, pnpm, or yarn
  lockfile. Without a resolution, it is the manifest range as written (such as
  `~1.0.0` above). In a two-document pnpm lockfile, Query uses the project
  dependency document, not the boot document.
- Query reads yarn v1 and yarn berry (v2 and later) lockfiles. It matches the
  manifest range against each range in a lockfile entry, so
  `"mod@npm:^1.0.0, mod@npm:^1.1.0"` resolves both ranges. When a yarn v1
  lockfile has no entry for a dependency, Query uses a matching workspace's
  version if it satisfies the declared range. Workspace manifests are read
  for this fallback only when a dependency has no lockfile resolution; fully
  locked or empty scoped queries do not read unrelated workspace manifests.
- Query applies the root `package.json` `resolutions` field to yarn berry
  lookups, since berry locks an overridden dependency under the override. For
  example, with `"resolutions": { "mod": "1.2.0" }`, a dependency on
  `mod@^1.0.0` resolves through the `mod@npm:1.2.0` entry. Patterns can name
  the dependency (`mod`), a range (`mod@^1.0.0`), or a declaring workspace
  (`app/mod`). Like yarn, Query uses the first matching pattern in declaration
  order. Yarn v1 lockfiles keep the declared range, so `resolutions` only apply
  to berry.
- Yarn berry `file:` and `patch:` dependencies, such as `file:./mod.tgz`,
  resolve through the entry berry binds to the declaring workspace, including
  workspaces without a `name`. Local `portal:` and `link:` overrides resolve
  through the entry bound to the root workspace.
- `dependencies`, `devDependencies`, `optionalDependencies`, and
  `peerDependencies` all count.
- Transitive packages and local links (`workspace:` and `link:` specifiers, or
  lockfile links such as yarn berry `workspace:` resolutions) are not listed. Use
  [`listWorkspaceDependencies`](workspaces.md#listworkspacedependencies) to see
  those.

## `listPackageEntrypoints`

Lists the public entrypoints of an installed package version, sorted by
subpath. The package must be installed in `node_modules` with a
`package.json` whose `version` matches exactly; otherwise the query fails with
`package <name>@<version> is not installed`.

```ts
const data = await listPackageEntrypoints({
  root,
  name: "@fixture/ui",
  version: "1.2.0",
});
```

```json
{
  "rows": [
    {
      "subpath": ".",
      "moduleId": "m_A33OgciSKPw_h9FmH-K0kM",
      "modulePath": "node_modules/@fixture/ui/index.js"
    },
    {
      "subpath": "./feature",
      "moduleId": "m_A33OgciSKPwQqlAap5iM_0",
      "modulePath": "node_modules/@fixture/ui/feature.js"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2,
  "diagnostics": []
}
```

Subpaths follow the same `exports`, `module`, and `main` rules as
[`listWorkspaceEntrypoints`](workspaces.md#listworkspaceentrypoints).
Subpaths whose target is not a JavaScript or TypeScript module (for example,
`./data.json`) are skipped. Subpaths whose target can't be resolved are left
out and reported in `diagnostics`.

## `listPackageEntrypointExports`

Lists the exports of one entrypoint of an installed package. Takes `name`,
`version`, and `subpath` (`.` for the root). Rows have the same `Export` shape
and rules as [`listModuleExports`](modules.md#listmoduleexports), including
`unresolved` rows, full pages, and page-scoped `diagnostics`. `spanPath` is
inside `node_modules`.

```ts
const data = await listPackageEntrypointExports({
  root,
  name: "@fixture/ui",
  version: "1.2.0",
  subpath: ".",
});
```

Imports inside the package follow Node.js and TypeScript rules:

- Bare imports resolve from the package's real path, so dependencies installed
  in an isolated layout (such as pnpm's `node_modules/.pnpm`) are found.
- In declaration files, a `./file.js` import resolves to `./file.ts`,
  `./file.tsx`, or `./file.d.ts` (in that order) before `./file.js`. The same
  applies to `.mjs` (`.mts`, `.d.mts`) and `.cjs` (`.cts`, `.d.cts`).

## `listPackageDependents`

Lists workspaces that declare a package version, then modules that import it.

```json
{
  "rows": [
    {
      "kind": "workspace",
      "id": "w_q4qBWj1zWtM"
    },
    {
      "kind": "workspace",
      "id": "w_dvDqfnvgy4M"
    },
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMuSXaoa-ZOr0",
      "modulePath": "input.ts"
    },
    {
      "kind": "module",
      "id": "m_dvDqfnvgy4MWRfcW2DnvOY",
      "modulePath": "packages/app/input.ts"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4,
  "diagnostics": []
}
```

- Imports of the root (`@fixture/ui`) and of subpaths (`@fixture/ui/feature`)
  both count. Only `import` declarations count, not re-exports.
- Each group sorts by project-relative path.

## `listPackageImportDependents`

Lists modules that import a specific export from a specific entrypoint, then
components in those modules that use it. Takes `name`, `version`,
`subpath`, and `imported`.

```ts
const data = await listPackageImportDependents({
  root,
  name: "@fixture/ui",
  version: "1.2.0",
  subpath: "./feature",
  imported: "t1",
});
```

```json
{
  "rows": [
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMcpV9xO84ryo",
      "modulePath": "input.tsx"
    },
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMRiZMcJJ-c1E",
      "modulePath": "values.ts"
    },
    {
      "kind": "component",
      "id": "c_q4qBWj1zWtMcpV9xO84ryov1H9vYBF33c",
      "modulePath": "input.tsx"
    }
  ],
  "totalRows": 3,
  "page": 1,
  "pageSize": 3,
  "diagnostics": []
}
```

- `imported` is the exported name, not the local alias. Here `input.tsx` has
  `import { t1 as t3 } from "@fixture/ui/feature"` and still matches.
- The import must come from that exact entrypoint. Importing `t1` from
  `@fixture/ui` does not match `subpath: "./feature"`.
- Only direct imports count. To follow local re-exports and barrels, use
  [`listPackageExportDependents`](#listpackageexportdependents).
- Module rows come first, then component rows. Each group sorts by module
  path, and components then by binding.

## `listUsedPackageEntrypoints`

Lists the package subpaths that the project imports or re-exports, sorted by
subpath. It does not need the package to be installed.

For a module like this:

```ts
import "@fixture/ui/styles";
import { button } from "@fixture/ui";
import { dialog } from "@fixture/ui/dialog";
import type { Theme } from "@fixture/ui/dialog";
import { other } from "@fixture/ui-extra";
export { Icon } from "@fixture/ui/icons";
```

```json
{
  "rows": [
    {
      "subpath": "."
    },
    {
      "subpath": "./dialog"
    },
    {
      "subpath": "./icons"
    },
    {
      "subpath": "./styles"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4,
  "diagnostics": []
}
```

Side-effect imports, type-only imports, namespace imports, and re-exports all
count. `@fixture/ui-extra` is a different package.

## `listUsedPackageExports`

Lists the `{ subpath, binding }` pairs that the project imports or re-exports
by name, sorted by subpath and then binding. Set the `subpath` option to limit rows to
one entrypoint.

For a module like this:

```ts
import Root, { type Theme, Button as LocalButton } from "@fixture/ui";
import { Button } from "@fixture/ui";
import * as Icons from "@fixture/ui/icons";
export { Dialog as Modal } from "@fixture/ui/dialog";
export * from "@fixture/ui/unknown";
```

```json
{
  "rows": [
    {
      "subpath": ".",
      "binding": "Button"
    },
    {
      "subpath": ".",
      "binding": "Theme"
    },
    {
      "subpath": ".",
      "binding": "default"
    },
    {
      "subpath": "./dialog",
      "binding": "Dialog"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4,
  "diagnostics": []
}
```

- `binding` is the exported name (`default` for a default import), not the
  local alias.
- A namespace import or `export *` alone names no binding, so `./icons` and
  `./unknown` have no rows here. Use
  [`listUsedPackageEntrypoints`](#listusedpackageentrypoints) to see them.

## `listPackageExportDependents`

Lists everything that uses a package export, directly or through local
re-exports. Takes `name`, `version`, `subpath`, and `imported`.

```ts
// base.ts
export { Button as Forwarded, Dialog } from "@fixture/ui/controls";
export * from "./barrel";

// barrel.ts
export * from "./base";

// packages/app/view.tsx
import { Forwarded as LocalButton, Dialog } from "../../barrel";
export { LocalButton as PublicButton };
export function View() {
  return <LocalButton />;
}

// consumer.tsx
import { PublicButton } from "./packages/app/view";
export function Consumer() {
  return <PublicButton />;
}
```

```ts
const data = await listPackageExportDependents({
  root,
  name: "@fixture/ui",
  version: "1.2.0",
  subpath: "./controls",
  imported: "Button",
});
```

```json
{
  "rows": [
    {
      "kind": "workspace",
      "id": "w_q4qBWj1zWtM"
    },
    {
      "kind": "workspace",
      "id": "w_dvDqfnvgy4M"
    },
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtM_iLPsbmdI7Q",
      "modulePath": "barrel.ts"
    },
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMW7B0P0Nj-vk",
      "modulePath": "base.ts"
    },
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMZDNHpJzpeSg",
      "modulePath": "consumer.tsx"
    },
    {
      "kind": "module",
      "id": "m_dvDqfnvgy4MdCCHrNvdxL4",
      "modulePath": "packages/app/view.tsx"
    },
    {
      "kind": "component",
      "id": "c_q4qBWj1zWtMZDNHpJzpeSgloWA8ldWw3U",
      "modulePath": "consumer.tsx"
    },
    {
      "kind": "component",
      "id": "c_dvDqfnvgy4MdCCHrNvdxL4GgnA44T4Kx0",
      "modulePath": "packages/app/view.tsx"
    }
  ],
  "totalRows": 8,
  "page": 1,
  "pageSize": 8,
  "diagnostics": []
}
```

- Renames, `export { x } from`, `export *` barrels, import-then-export
  chains, and namespace members (`import * as UI` then `<UI.Button />`) are
  all followed. `export *` does not forward `default`, and a
  module's own export with the same name shadows a star re-export.
- Workspace rows are the workspaces that own a matching module. Module rows
  are every module on a path from the package to a use. Component rows are
  components that reference the imported binding.
- `listPackageImportDependents` returns no rows for this example, since no
  module imports `Button` from `@fixture/ui/controls` directly.
- Workspace rows come first, then modules, then components.

## `listPackageExportImpact`

Reports package dependents, exact-export JSX impact, import/re-export sites, and
coverage for one package version, public subpath, and exported binding. Unlike
`listComponentImpact`, the selector is exact and cannot combine entrypoints or
versions.

```ts
const report = await listPackageExportImpact({
  root,
  name: "@fixture/ui",
  version: "1.2.0",
  subpath: "./controls",
  imported: "Button",
  prop: "size",
});
```

The report keeps the target and analysis coverage beside paginated evidence:

```json
{
  "target": {
    "package": "@fixture/ui",
    "version": "1.2.0",
    "subpath": "./controls",
    "binding": "Button",
    "resolution": "resolved"
  },
  "coverage": {
    "filesScanned": 42,
    "filesSkipped": [],
    "complete": true
  },
  "dependents": {
    "rows": [],
    "totalRows": 0,
    "page": 1,
    "pageSize": 0,
    "diagnostics": []
  },
  "traceSites": {
    "rows": [],
    "totalRows": 0,
    "page": 1,
    "pageSize": 0
  },
  "components": {
    "rows": [],
    "totalRows": 0,
    "page": 1,
    "pageSize": 0,
    "diagnostics": []
  },
  "sites": {
    "rows": [],
    "totalRows": 0,
    "page": 1,
    "pageSize": 0
  }
}
```

`resolution` is `resolved` only when the installed package version contains
that public value export. `missing-export` and `not-installed` are distinct
from a resolved export with no consumers. `traceSites` identifies import and
re-export source spans; `sites` provides each JSX site, its local name, the
full tag (`tagName`), evidence, attributes, and component-wrapper trace. Each
collection shares `page` and `pageSize`, and reports its own `totalRows`.

`sites` includes compound component members. For `imported: "ActionList"`,
`<ActionList>`, `<ActionList.Item>`, and `<UI.ActionList.Item>` (from
`import * as UI`) are all sites. `localName` is `ActionList` for each, and
`tagName` is the tag as written. With `prop`, only sites that render the
export itself count, because props on `<ActionList.Item>` belong to the member.

`sites` also includes JSX outside detected components, with `outside-component`
evidence (or `possible-outside-component` for a spread under `prop`). See
[JSX outside components](./components.md#jsx-outside-components) for how these
sites are attributed.

Each site's `attributes` lists the JSX attributes passed at that site in
source order, with the same shape as
[`componentRender`](./components.md#componentrender) attributes plus a
`span` for each attribute:

```tsx
<Button disabled variant="primary" size={'small'} onClick={() => {}} {...rest} />
```

```json
[
  { "name": "disabled", "value": true, "span": { ... } },
  { "name": "variant", "value": "primary", "span": { ... } },
  {
    "name": "size",
    "value": {
      "expression": "'small'",
      "literal": { "kind": "string", "value": "small" }
    },
    "span": { ... }
  },
  { "name": "onClick", "value": { "expression": "() => {}" }, "span": { ... } },
  { "spread": "rest", "span": { ... } }
]
```

Version filtering follows individual import bindings, including aliases and
namespace members, even when one module renders multiple installed versions.
`sites` keeps distinct source spans, including a wrapper render beside a direct
render and a possible prop spread beside an explicit prop. Only `components`
summaries and traversal prefer the shortest path and strongest evidence.
Namespace import trace sites keep the namespace alias in `localName` and the
selected member in `imported`.

The scan follows referenced local re-exports even outside normal discovery.
`coverage.filesSkipped` lists project-relative paths and why they could not be
scanned. An empty `sites` result is not release approval if `coverage.complete`
is false.
Pass `{ strict: true }` to reject unresolved targets or any skipped module.
Use strict mode in automation when a partial scan must not pass silently.

Packages without an `exports` map also support legacy root and deep imports.
The query throws for a package version linked to a workspace.

## `listPackageUsage`

Lists every import binding and JSX site of the packages that match `packages`,
using one project analysis. Use it to index all the usage of a package family,
instead of calling `listPackageExportImpact` once for each export.

```ts
const { imports, sites, diagnostics } = await listPackageUsage({
  root,
  packages: ["@primer/*", "@github-ui/*"],
});
```

`packages` contains package names or glob patterns. `*` matches within one
path segment, so `@primer/*` matches `@primer/react` and `@primer/octicons-react`.
The result is not paginated.

`imports` has one row for each import binding:

```json
{
  "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
  "path": "packages/app/menu.tsx",
  "package": "@fixture/ui",
  "version": "1.2.0",
  "subpath": ".",
  "imported": "Button",
  "localName": "PrimaryButton",
  "importKind": "value",
  "span": { "start": { "line": 1, "column": 22 }, "end": { "line": 1, "column": 45 } }
}
```

- `imported` is the exported name, `default`, or `*` for a namespace import.
- `importKind` is `type` for `import type { X }` and for an inline
  `import { type X }` binding.
- `span` covers the binding (`Button as PrimaryButton`), not the whole
  declaration.

`sites` has one row for each JSX element that renders a value binding from a
matching package. It has the same `tagName`, `evidence`, and `attributes` as
[`listPackageExportImpact`](#listpackageexportimpact) sites:

- `<ActionList.Item>` has `tagName: "ActionList.Item"` and `imported: "ActionList"`.
- `<Icons.CheckIcon>` (from `import * as Icons`) has `imported: "CheckIcon"`.
- `evidence` is `direct-render` inside a component, or `outside-component`.

`version` is the version that the module resolves: the nearest installed copy,
otherwise the version that the module's workspace declares (pinned from the
lockfile when there is one). A workspace package uses its `package.json`
version when the declared range, such as `*`, includes that version. `version`
is `null` when it is unknown.

Limits:

- Only static `import` declarations count. Side-effect imports, `export ... from`,
  dynamic `import()`, and `require()` do not.
- Sites must render an imported binding directly. Local re-exports and
  wrappers are not followed. Use
  [`listPackageExportImpact`](#listpackageexportimpact) to trace one export
  through them.
- `diagnostics` lists modules that the query skipped, such as files with
  syntax errors.
