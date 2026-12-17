# Packages

**Use when:** listing external dependencies and their versions, reading the
entrypoints and exports of an installed package, or finding where a package
version and its exports are used.

Package queries take `package` (the npm name, such as `@fixture/ui`) and
`version` (an exact version, such as `1.2.0`). Use the `name` and `version`
from a [`packages`](#packages-and-workspace-packages) row so they match what
the project declares.

## Choosing a query

| Question                                                    | Query                                                                |
| :---------------------------------------------------------- | :------------------------------------------------------------------- |
| Which packages and versions does the project use?           | [`packages`](#packages-and-workspace-packages)                       |
| Which packages does one workspace use?                      | [`workspace-packages`](#packages-and-workspace-packages)             |
| What entrypoints and exports does an installed version have? | [`package-entrypoints`](#package-entrypoints), [`package-entrypoint-exports`](#package-entrypoint-exports) |
| Which workspaces and modules depend on a version?           | [`package-dependents`](#package-dependents)                          |
| Which modules import one export directly?                   | [`package-import-dependents`](#package-import-dependents)            |
| Which entrypoints and exports does the project actually use? | [`used-package-entrypoints`](#used-package-entrypoints), [`used-package-exports`](#used-package-exports) |
| What uses an export, including through local re-exports?    | [`package-export-dependents`](#package-export-dependents)            |

## How versions match

A module uses a package version when:

- The nearest installed copy of the package (`node_modules/<name>`, searching
  up from the module's directory) has that exact `version`, or
- No copy is installed and the module's workspace declares the package at
  that version.

This lets usage queries work before `npm install`, and keeps two versions of
the same package apart in a monorepo.

## `packages` and `workspace-packages`

`packages` lists direct external dependencies from every workspace manifest.
`workspace-packages` takes a workspace `target` and lists only that
workspace's declarations.

```ts
const { data } = await queryProject(root, {
  query: "packages",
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
  "pageSize": 4
}
```

- Rows sort by name, then version, and identical rows appear once.
- `version` is the resolved version from the declaring workspace's npm or pnpm
  lockfile. Without a resolution, it is the manifest range as written (such as
  `~1.0.0` above).
- `dependencies`, `devDependencies`, `optionalDependencies`, and
  `peerDependencies` all count.
- Transitive packages and local links (`workspace:` and `link:` specifiers, or
  lockfile links) are not listed. Use
  [`workspace-dependencies`](workspaces.md#workspace-dependencies) to see
  those.

## `package-entrypoints`

Lists the public entrypoints of an installed package version, sorted by
subpath. The package must be installed in `node_modules` with a
`package.json` whose `version` matches exactly; otherwise the query fails with
`package <name>@<version> is not installed`.

```ts
const { data } = await queryProject(root, {
  query: "package-entrypoints",
  package: "@fixture/ui",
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
  "pageSize": 2
}
```

Subpaths follow the same `exports`, `module`, and `main` rules as
[`workspace-entrypoints`](workspaces.md#workspace-entrypoints).

## `package-entrypoint-exports`

Lists the exports of one entrypoint of an installed package. Takes `package`,
`version`, and `subpath` (`.` for the root). Rows match
[`module-exports`](modules.md#module-exports), with `spanPath` inside
`node_modules`.

```ts
const { data } = await queryProject(root, {
  query: "package-entrypoint-exports",
  package: "@fixture/ui",
  version: "1.2.0",
  subpath: ".",
});
```

## `package-dependents`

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
  "pageSize": 4
}
```

- Imports of the root (`@fixture/ui`) and of subpaths (`@fixture/ui/feature`)
  both count. Only `import` declarations count, not re-exports.
- Each group sorts by project-relative path.

## `package-import-dependents`

Lists modules that import a specific export from a specific entrypoint, then
components in those modules that use it. Takes `package`, `version`,
`subpath`, and `imported`.

```ts
const { data } = await queryProject(root, {
  query: "package-import-dependents",
  package: "@fixture/ui",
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
  "pageSize": 3
}
```

- `imported` is the exported name, not the local alias. Here `input.tsx` has
  `import { t1 as t3 } from "@fixture/ui/feature"` and still matches.
- The import must come from that exact entrypoint. Importing `t1` from
  `@fixture/ui` does not match `subpath: "./feature"`.
- Only direct imports count. To follow local re-exports and barrels, use
  [`package-export-dependents`](#package-export-dependents).
- Module rows come first, then component rows. Each group sorts by module
  path, and components then by binding.

## `used-package-entrypoints`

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
  "pageSize": 4
}
```

Side-effect imports, type-only imports, namespace imports, and re-exports all
count. `@fixture/ui-extra` is a different package.

## `used-package-exports`

Lists the `{ subpath, binding }` pairs that the project imports or re-exports
by name, sorted by subpath and then binding. Set `subpath` to limit rows to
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
  "pageSize": 4
}
```

- `binding` is the exported name (`default` for a default import), not the
  local alias.
- A namespace import or `export *` alone names no binding, so `./icons` and
  `./unknown` have no rows here. Use
  [`used-package-entrypoints`](#used-package-entrypoints) to see them.

## `package-export-dependents`

Lists everything that uses a package export, directly or through local
re-exports. Takes `package`, `version`, `subpath`, and `imported`.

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
const { data } = await queryProject(root, {
  query: "package-export-dependents",
  package: "@fixture/ui",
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
  "pageSize": 8
}
```

- Renames, `export { x } from`, `export *` barrels, import-then-export
  chains, and namespace members (`import * as UI` then `<UI.Button />`) are
  all followed. `export *` does not forward `default`, and a
  module's own export with the same name shadows a star re-export.
- Workspace rows are the workspaces that own a matching module. Module rows
  are every module on a path from the package to a use. Component rows are
  components that reference the imported binding.
- `package-import-dependents` returns no rows for this example, since no
  module imports `Button` from `@fixture/ui/controls` directly.
- Workspace rows come first, then modules, then components.
