# @joshblack/query-cli

Query JavaScript and TypeScript projects from the command line: workspaces,
modules, imports and exports, components and props, CSS Modules, and how
packages are used.

## Getting started

Install `@joshblack/query-cli` by running the following command with
[`npm`](https://npmjs.org):

```bash
npm install --global @joshblack/query-cli
```

This adds the `query` command. You can also run it without installing it:

```bash
npx @joshblack/query-cli --help
```

The package runs a prebuilt executable. npm installs the executable for your
platform as an optional dependency. We publish executables for macOS (Apple
silicon), Linux with glibc (arm64 and x64), and Windows (arm64 and x64).

Other platforms, including macOS on Intel and Linux with musl, are not
supported yet. If you install with `--omit=optional`, the executable is skipped
and `query` exits with an error.

### Install with mise

Each [GitHub release](https://github.com/joshblack/query/releases) includes
the `query` executable for the same platforms. Install it with
[`mise`](https://mise.jdx.dev):

```bash
mise use --global github:joshblack/query
```

Each release also includes a `SHA256SUMS` file to verify the downloads.

## Usage

```text
$ query --help
Query a JavaScript or TypeScript project

Usage: query [OPTIONS] <COMMAND>

Commands:
  style      Search stylesheets and trace CSS Modules selectors through JSX
  component  List JSX components or query their props and render trees
  module     Query imports, exports, or components of a JavaScript or TypeScript module
  package    Query external packages, their entrypoints and exports, and where the project uses them
  workspace  Query workspaces and their dependencies, entrypoints, modules, components, and packages
  help       Print this message or the help of the given subcommand(s)

Options:
      --root <ROOT>  Project root directory [default: .]
  -h, --help         Print help
  -V, --version      Print version
```

Run `query <command> --help` to see the arguments and options for a command.
See [Commands](#commands) for every command, with examples.

- Each command prints its result as JSON on stdout.
- Warnings, such as modules skipped because of syntax errors, go to stderr.
- On failure, `query` prints `error: <message>` to stderr and exits with
  status 1.

To run queries from Node.js instead, use
[`@joshblack/query`](https://github.com/joshblack/query/tree/main/packages/query#readme).
See the [project README](https://github.com/joshblack/query#readme) for more
about the project.

### Project root

`--root` sets the project root. It defaults to the current directory and works
with every command:

```bash
query --root path/to/project workspace list
```

Paths in arguments and in output are relative to the project root.

### Selectors

Commands select workspaces, modules, components, entrypoints, and packages
with these forms:

| Item       | Forms                                                                                    | Examples                                             |
| :--------- | :--------------------------------------------------------------------------------------- | :--------------------------------------------------- |
| Workspace  | ID, project-relative directory, or package name                                          | `w_61D7T4YOmFU`, `packages/t1`, `t1`                 |
| Module     | ID or project-relative path                                                              | `m_q4qBWj1zWtMcpV9xO84ryo`, `input.tsx`              |
| Component  | ID, or a module ID or path followed by `#` and the binding name                          | `c_q4qBWj1zWtMcpV9xO84ryoIJSIKAgd3LQ`, `input.tsx#T` |
| Entrypoint | ID, or a workspace selector followed by `#` and the subpath                              | `.#./feature`, `t1#.`                                |
| Package    | Package name and exact version, as listed by [`query package list`](#query-package-list) | `@fixture/ui 1.2.0`                                  |

Treat IDs as opaque. Copy them from earlier output instead of writing them by
hand. An ID always selects one item, while a name can match more than one.

### Pagination

List commands return every row by default. Pass `--page` to get one page at a
time. `--per-page` sets the page size and defaults to 10.

<!-- fixture: workspaces-pnpm -->

```bash
query workspace list --page 2 --per-page 2
```

```json
{
  "rows": [
    {
      "id": "w_BkZ6ll0NAgc",
      "path": "packages/t2",
      "name": "t2"
    }
  ],
  "totalRows": 3,
  "page": 2,
  "pageSize": 2
}
```

`totalRows` is the number of rows across all pages. Use it to decide if there
are more pages. A page past the end has no rows.

### Executable path

The package also exports `getBinaryPath`, which returns the path to the
executable for your platform. Use it to run `query` from your own scripts
without going through the Node.js wrapper:

```js
const { execFileSync } = require("node:child_process");
const { getBinaryPath } = require("@joshblack/query-cli");

const workspaces = JSON.parse(
  execFileSync(getBinaryPath(), ["workspace", "list"], {
    encoding: "utf8",
  }),
);
```

## Commands

| Command                                                                             | Description                                                                             |
| :---------------------------------------------------------------------------------- | :-------------------------------------------------------------------------------------- |
| [`query workspace list`](#query-workspace-list)                                     | List the workspaces in the project                                                      |
| [`query workspace get`](#query-workspace-get)                                       | Get a workspace by ID, path, or name                                                    |
| [`query workspace dependency list`](#query-workspace-dependency-list)               | List the dependencies declared in the selected workspace's package.json                 |
| [`query workspace entrypoint list`](#query-workspace-entrypoint-list)               | List the public entrypoints of the selected workspace                                   |
| [`query workspace entrypoint export list`](#query-workspace-entrypoint-export-list) | List the exports of a workspace entrypoint                                              |
| [`query workspace entrypoint export dependent list`](#query-workspace-entrypoint-export-dependent-list) | Find files that use an export through a workspace entrypoint |
| [`query workspace module list`](#query-workspace-module-list)                       | List modules owned by the selected workspace                                            |
| [`query workspace component list`](#query-workspace-component-list)                 | List components in modules owned by the selected workspace                              |
| [`query workspace package list`](#query-workspace-package-list)                     | List the direct external packages that the selected workspace declares                  |
| [`query module source`](#query-module-source)                                       | Read a module's source and project-relative path                                        |
| [`query module import list`](#query-module-import-list)                             | List the static import bindings of a module                                             |
| [`query module export list`](#query-module-export-list)                             | List the named and default exports of a module                                          |
| [`query module export dependent list`](#query-module-export-dependent-list)         | Find files that use an export from a module |
| [`query module dependency list`](#query-module-dependency-list)                     | List a module's static dependencies                                                     |
| [`query module component list`](#query-module-component-list)                       | List the JSX components defined in a module                                             |
| [`query component list`](#query-component-list)                                     | List JSX components across the project                                                  |
| [`query component diff`](#query-component-diff)                                     | Compare JSX component changes between Git revisions                                     |
| [`query component props`](#query-component-props)                                   | Get a component's props                                                                 |
| [`query component render`](#query-component-render)                                 | List possible JSX trees returned by a component                                         |
| [`query component dependency list`](#query-component-dependency-list)               | List the components that a component, value, or module references                       |
| [`query component dependents`](#query-component-dependents)                         | List the JSX components that render a target                                             |
| [`query component path`](#query-component-path)                                     | Find a shortest path between two components                                             |
| [`query component reuse list`](#query-component-reuse-list)                         | Rank components by the number of project components that render them                    |
| [`query component impact list`](#query-component-impact-list)                       | List JSX consumers or trace a prop value through wrappers                               |
| [`query component lookup list`](#query-component-lookup-list)                       | Find public component exports across package versions or a workspace                    |
| [`query component impact list-many`](#query-component-impact-list-many)             | List JSX consumers for several components in one analysis                               |
| [`query component impact session`](#query-component-impact-session)                 | Answer JSX impact queries as they arrive, without rescanning                            |
| [`query style selectors`](#query-style-selectors)                                   | Find or list rules in project `.css` and `.scss` files                                  |
| [`query style impact`](#query-style-impact)                                         | Trace a CSS Modules selector to JSX uses and find possible overrides                    |
| [`query package list`](#query-package-list)                                         | List direct external packages across the project                                        |
| [`query package entrypoint list`](#query-package-entrypoint-list)                   | List public entrypoints of an installed package                                         |
| [`query package entrypoint list-used`](#query-package-entrypoint-list-used)         | List package entrypoints detected in project usage                                      |
| [`query package entrypoint export list`](#query-package-entrypoint-export-list)     | List the exports of a public package entrypoint                                         |
| [`query package export list`](#query-package-export-list)                           | List package exports detected in project usage                                          |
| [`query package export dependent list`](#query-package-export-dependent-list)       | List workspaces, modules, and components that use an export, following local re-exports |
| [`query package export impact list`](#query-package-export-impact-list)             | Report exact-export dependents, JSX impact, sites, and scan coverage                    |
| [`query package usage list`](#query-package-usage-list)                             | List every import binding and JSX site of packages that match names or globs            |
| [`query package dependent list`](#query-package-dependent-list)                     | List workspaces and modules that depend on a package                                    |
| [`query package import-dependent list`](#query-package-import-dependent-list)       | List modules and components that reference a package export                             |
| [`query batch export impact list`](#query-batch-export-impact-list)                   | Run exact-export impact reports across repositories                                     |

### Workspace commands

#### `query workspace list`

List the workspaces in the project.

```text
query workspace list [OPTIONS]
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: workspaces-pnpm -->

```bash
query workspace list
```

```json
{
  "rows": [
    {
      "id": "w_q4qBWj1zWtM",
      "path": ".",
      "name": "t"
    },
    {
      "id": "w_61D7T4YOmFU",
      "path": "packages/t1",
      "name": "t1"
    },
    {
      "id": "w_BkZ6ll0NAgc",
      "path": "packages/t2",
      "name": "t2"
    }
  ],
  "totalRows": 3,
  "page": 1,
  "pageSize": 3
}
```

Rows sort by path. The root workspace is `.`.

#### `query workspace get`

Get a workspace by ID, path, or name.

```text
query workspace get [OPTIONS] <WORKSPACE>
```

| Argument or option | Description                                               |
| :----------------- | :-------------------------------------------------------- |
| `<WORKSPACE>`      | Workspace ID, project-relative directory, or package name |

<!-- fixture: workspaces-package-json -->

```bash
query workspace get t1
```

```json
{
  "id": "w_61D7T4YOmFU",
  "path": "packages/t1",
  "name": "t1"
}
```

Prints one workspace. The command fails when no workspace matches.

#### `query workspace dependency list`

List the dependencies declared in the selected workspace's package.json.

```text
query workspace dependency list [OPTIONS] <WORKSPACE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<WORKSPACE>`           | Workspace ID, project-relative directory, or package name                         |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: workspace-dependencies -->

```bash
query workspace dependency list packages/app --page 1 --per-page 2
```

```json
{
  "rows": [
    {
      "name": "@fixture/shared",
      "kind": "dependencies",
      "specifier": "workspace:*",
      "workspaceId": "w_yEDoZRcUG0Y"
    },
    {
      "name": "mod",
      "kind": "dependencies",
      "specifier": "^1.0.0",
      "workspaceId": null
    }
  ],
  "totalRows": 5,
  "page": 1,
  "pageSize": 2
}
```

Rows sort by name, then manifest field. `specifier` is the range or protocol as written. `workspaceId` is the linked workspace for local dependencies (such as `workspace:` or `link:`), and `null` for external packages. Use [`query workspace package list`](#query-workspace-package-list) for resolved versions of external packages.

#### `query workspace entrypoint list`

List the public entrypoints of the selected workspace.

```text
query workspace entrypoint list [OPTIONS] <WORKSPACE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<WORKSPACE>`           | Workspace ID, project-relative directory, or package name                         |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: workspace-entrypoints-patterns -->

```bash
query workspace entrypoint list . --page 1 --per-page 2
```

```json
{
  "rows": [
    {
      "id": "e_q4qBWj1zWtMq4qBWj1zWtM",
      "subpath": ".",
      "moduleId": "m_q4qBWj1zWtMBwyo-4p0Wuc"
    },
    {
      "id": "e_q4qBWj1zWtM_o5D4b7aQ7A",
      "subpath": "./feature/nested/a",
      "moduleId": "m_q4qBWj1zWtM7LfOF7sFYx0"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 2
}
```

Subpaths come from `exports` in `package.json`, or from `module` and `main` when there is no `exports` field. The command fails when an entrypoint's target file is missing.

#### `query workspace entrypoint export list`

List the exports of a workspace entrypoint. Each row has a `resolution` of
`resolved` or `unresolved`. An export whose origin can't be resolved is listed
as an `unresolved` row with a `reason` instead of an `exportKind`, and is also
reported as a warning on stderr. Only the requested page is resolved, so
`totalRows` counts every export and each page is full.

```text
query workspace entrypoint export list [OPTIONS] <ENTRYPOINT>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<ENTRYPOINT>`          | Entrypoint ID, or <workspace ID, path, or name>#<subpath>                         |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: workspace-entrypoint-exports-subpath -->

```bash
query workspace entrypoint export list .#./feature
```

```json
{
  "rows": [
    {
      "resolution": "resolved",
      "binding": "t3",
      "exportKind": "value",
      "span": {
        "start": {
          "line": 1,
          "column": 10
        },
        "end": {
          "line": 1,
          "column": 18
        }
      }
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

Here the entrypoint re-exports `Missing` from a file that doesn't exist:

<!-- fixture: workspace-entrypoint-exports-unresolved -->

```bash
query workspace entrypoint export list .#. --page 2 --per-page 1
```

```json
{
  "rows": [
    {
      "resolution": "unresolved",
      "binding": "Missing",
      "reason": "Cannot resolve \"./missing.js\" from index.js",
      "span": {
        "start": {
          "line": 1,
          "column": 10
        },
        "end": {
          "line": 1,
          "column": 17
        }
      }
    }
  ],
  "totalRows": 2,
  "page": 2,
  "pageSize": 1
}
```

Select an entrypoint by its ID, or by `<workspace>#<subpath>`.

#### `query workspace entrypoint export dependent list`

List files that import or re-export a binding through the selected public
entrypoint, including files reached through local re-exports. Imports through
another entrypoint are not included, even if it points to the same module.

```text
query workspace entrypoint export dependent list [OPTIONS] <ENTRYPOINT> <IMPORTED>
```

| Argument or option     | Description |
| :--------------------- | :---------- |
| `<ENTRYPOINT>`         | Entrypoint ID, or `<workspace>#<subpath>` (use `.` for the root subpath). |
| `<IMPORTED>`           | Exported binding name, or `default`. |
| `--page <PAGE>`        | One-based page number. See [Pagination](#pagination). |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when `--page` is set). See [Pagination](#pagination). |

<!-- fixture: workspace-export-impact -->

```bash
query workspace entrypoint export dependent list @fixture/tools#. limit
```

```json
{
  "rows": [
    { "id": "m_dvDqfnvgy4M5v66iEZi_wI", "path": "packages/app/barrel.ts" },
    { "id": "m_dvDqfnvgy4MGYRjNwKLLbg", "path": "packages/app/consumer.ts" }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

#### `query workspace module list`

List modules owned by the selected workspace.

```text
query workspace module list [OPTIONS] <WORKSPACE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<WORKSPACE>`           | Workspace ID, project-relative directory, or package name                         |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: workspace-modules -->

```bash
query workspace module list packages/t1
```

```json
{
  "rows": [
    {
      "id": "m_61D7T4YOmFUSWyauif-jcA",
      "path": "packages/t1/src/index.ts"
    },
    {
      "id": "m_61D7T4YOmFU27S4KTEkNnA",
      "path": "packages/t1/src/nested/values.js"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

#### `query workspace component list`

List components in modules owned by the selected workspace.

```text
query workspace component list [OPTIONS] <WORKSPACE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<WORKSPACE>`           | Workspace ID, project-relative directory, or package name                         |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: workspace-components -->

```bash
query workspace component list ui
```

```json
{
  "rows": [
    {
      "id": "c_OxtEyuHeqVAMyqKJ2NU3h0iWyU_0Hoh_A",
      "moduleId": "m_OxtEyuHeqVAMyqKJ2NU3h0",
      "path": "packages/ui/src/button.tsx",
      "binding": "Button",
      "span": {
        "start": {
          "line": 1,
          "column": 14
        },
        "end": {
          "line": 1,
          "column": 39
        }
      }
    },
    {
      "id": "c_OxtEyuHeqVApQxw58o9kjgYwled7VbNJE",
      "moduleId": "m_OxtEyuHeqVApQxw58o9kjg",
      "path": "packages/ui/src/link.tsx",
      "binding": "Link",
      "span": {
        "start": {
          "line": 1,
          "column": 8
        },
        "end": {
          "line": 3,
          "column": 2
        }
      }
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

Modules with syntax errors are skipped and reported as warnings on stderr.

#### `query workspace package list`

List the direct external packages that the selected workspace declares.

```text
query workspace package list [OPTIONS] <WORKSPACE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<WORKSPACE>`           | Workspace ID, project-relative directory, or package name                         |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: packages-workspace-pnpm -->

```bash
query workspace package list packages/app
```

```json
{
  "rows": [
    {
      "name": "mod",
      "version": "2.3.0"
    },
    {
      "name": "mod-optional",
      "version": "~1.0.0"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

`version` is the resolved version from the lockfile. If there is no lockfile resolution, Yarn v1 uses a matching workspace's version when it satisfies the declared range; otherwise, the range from `package.json` is used. Local workspace links are not listed.

### Module commands

#### `query module source`

Read a module's source and project-relative path.

```text
query module source [OPTIONS] <MODULE>
```

| Argument or option | Description                        |
| :----------------- | :--------------------------------- |
| `<MODULE>`         | Module ID or project-relative path |

<!-- fixture: import-workspace -->

```bash
query module source input.ts
```

```json
{
  "path": "input.ts",
  "source": "import { t } from '@src/t'\n"
}
```

#### `query module import list`

List the static import bindings of a module.

```text
query module import list [OPTIONS] <MODULE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<MODULE>`              | Module ID, or its file path relative to the project root                          |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: import-workspace -->

```bash
query module import list input.ts
```

```json
{
  "rows": [
    {
      "specifier": "@src/t",
      "source": "m_yEDoZRcUG0YUH2mZ8Zx6pM",
      "imported": "t",
      "importKind": "value",
      "span": {
        "start": {
          "line": 1,
          "column": 1
        },
        "end": {
          "line": 1,
          "column": 27
        }
      }
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

`source` is the ID of the module that the specifier resolves to, or `null` when it does not resolve to a project module.

#### `query module export list`

List the named and default exports of a module. Rows use the same `resolved`
and `unresolved` shape as
[`query workspace entrypoint export list`](#query-workspace-entrypoint-export-list),
and unresolved exports are reported as warnings on stderr.

```text
query module export list [OPTIONS] <MODULE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<MODULE>`              | Module ID, or its file path relative to the project root                          |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: export-declarations -->

```bash
query module export list input.ts --page 1 --per-page 2
```

```json
{
  "rows": [
    {
      "resolution": "resolved",
      "binding": "t1",
      "exportKind": "value",
      "span": {
        "start": {
          "line": 1,
          "column": 8
        },
        "end": {
          "line": 1,
          "column": 24
        }
      }
    },
    {
      "resolution": "resolved",
      "binding": "t2",
      "exportKind": "value",
      "span": {
        "start": {
          "line": 2,
          "column": 8
        },
        "end": {
          "line": 2,
          "column": 19
        }
      }
    }
  ],
  "totalRows": 6,
  "page": 1,
  "pageSize": 2
}
```

#### `query module export dependent list`

List files that import or re-export a named, default, or type binding from the
selected module, including files reached through local re-exports.

```text
query module export dependent list [OPTIONS] <MODULE> <IMPORTED>
```

| Argument or option      | Description |
| :---------------------- | :---------- |
| `<MODULE>`              | Module ID or project-relative file path. |
| `<IMPORTED>`            | Exported binding name, or `default`. |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination). |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when `--page` is set). See [Pagination](#pagination). |

<!-- fixture: workspace-export-impact -->

```bash
query module export dependent list packages/lib/source.ts format --page 1 --per-page 2
```

```json
{
  "rows": [
    { "id": "m_dvDqfnvgy4MKknVt3My-dU", "path": "packages/app/alternate.ts" },
    { "id": "m_dvDqfnvgy4M5v66iEZi_wI", "path": "packages/app/barrel.ts" }
  ],
  "totalRows": 7,
  "page": 1,
  "pageSize": 2
}
```

#### `query module dependency list`

List a module's static dependencies.

```text
query module dependency list [OPTIONS] <MODULE>
```

| Argument or option        | Description                                                                       |
| :------------------------ | :-------------------------------------------------------------------------------- |
| `<MODULE>`                | Module ID or project-relative path                                                |
| `--max-depth <MAX_DEPTH>` | Maximum dependency distance (unlimited by default)                                |
| `--page <PAGE>`           | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>`   | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: dependencies-cycle -->

```bash
query module dependency list input.ts
```

```json
{
  "rows": [
    {
      "id": "m_AAAAAAAAAAAcn33wpZ9B-Q",
      "degree": 1
    },
    {
      "id": "m_AAAAAAAAAAARiZMcJJ-c1E",
      "degree": 1
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

`degree` is the number of import hops from the selected module. Use `--max-depth` to stop at a given distance.

#### `query module component list`

List the JSX components defined in a module.

```text
query module component list [OPTIONS] <MODULE>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<MODULE>`              | Module ID, or its file path relative to the project root                          |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: render-elements -->

```bash
query module component list input.tsx
```

```json
{
  "rows": [
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryov1H9vYBF33c",
      "binding": "T1",
      "span": {
        "start": {
          "line": 1,
          "column": 8
        },
        "end": {
          "line": 3,
          "column": 2
        }
      }
    },
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryoeO8zGDnVog8",
      "binding": "T2",
      "span": {
        "start": {
          "line": 5,
          "column": 1
        },
        "end": {
          "line": 7,
          "column": 2
        }
      }
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

### Component commands

#### `query component diff`

Compare committed JSX component changes on a PR branch. The command compares
`--head` with its [merge base](https://git-scm.com/docs/git-merge-base) with
`--base`, so changes made only on the base branch aren't attributed to the PR.
Git must be installed. Run from the repository root or use `--root` to limit
the comparison to a project directory inside the repository.

```text
query component diff [OPTIONS]
```

| Argument or option | Description |
| :--- | :--- |
| `--base <BASE>` | Base Git ref. Defaults to the local `origin/main` ref if present, otherwise `main`. |
| `--head <HEAD>` | Git ref to compare. Defaults to `HEAD`. |

Results are sorted by project-relative path and binding. A renamed or moved
component appears as a removal and an addition. A changed component reports
`sourceChanged` for text edits to its definition and `before`/`after` values for
any changed render trees, declared props and defaults, or direct local
component dependencies. Render trees and props are analyzed from source;
the command does not render components or run the TypeScript checker.
Local props type origins are compared by project-relative path, so workspace
ownership changes alone do not count as props changes.
Only tracked regular files are analyzed; the command does not fetch, install
packages, or modify the checkout. Source with the same parse error on both
sides is omitted with a warning. A parse error unique to either side stops
the comparison rather than reporting false additions or removals.

<!-- fixture: component-diff-example -->

```bash
query component diff
```

```json
{
  "added": [],
  "changed": [
    {
      "path": "Status.tsx",
      "binding": "Status",
      "sourceChanged": true,
      "render": {
        "before": [
          {
            "kind": "element",
            "tag": "p",
            "attributes": [],
            "children": [{ "kind": "text", "value": "Pending" }]
          }
        ],
        "after": [
          {
            "kind": "element",
            "tag": "p",
            "attributes": [],
            "children": [{ "kind": "text", "value": "Ready" }]
          }
        ]
      }
    }
  ],
  "removed": []
}
```

#### `query component list`

List JSX components across the project.

```text
query component list [OPTIONS]
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: components-project -->

```bash
query component list
```

```json
{
  "rows": [
    {
      "id": "c_q4qBWj1zWtMcpV9xO84ryoIJSIKAgd3LQ",
      "moduleId": "m_q4qBWj1zWtMcpV9xO84ryo",
      "path": "input.tsx",
      "binding": "T",
      "span": {
        "start": {
          "line": 2,
          "column": 14
        },
        "end": {
          "line": 2,
          "column": 31
        }
      }
    },
    {
      "id": "c_OxtEyuHeqVABlgsoXrPXhUIJSIKAgd3LQ",
      "moduleId": "m_OxtEyuHeqVABlgsoXrPXhU",
      "path": "packages/ui/view.tsx",
      "binding": "T",
      "span": {
        "start": {
          "line": 1,
          "column": 14
        },
        "end": {
          "line": 1,
          "column": 32
        }
      }
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

Modules with syntax errors are skipped and reported as warnings on stderr.

#### `query component props`

Get a component's props.

```text
query component props [OPTIONS] <COMPONENT>
```

| Argument or option | Description                                                           |
| :----------------- | :-------------------------------------------------------------------- |
| `<COMPONENT>`      | Component ID, or a module ID or path followed by # and a binding name |

<!-- fixture: props-wrapper -->

```bash
query component props input.tsx#T
```

```json
{
  "type": {
    "kind": "reference",
    "name": "Props",
    "origin": {
      "module": "m_AAAAAAAAAAAcpV9xO84ryo"
    },
    "arguments": [],
    "target": {
      "kind": "object",
      "extends": [],
      "props": ["label", "disabled"]
    }
  },
  "cast": null,
  "props": [
    {
      "name": "label",
      "type": "string",
      "optional": true,
      "default": "'Save'",
      "jsdoc": null,
      "span": {
        "start": {
          "line": 4,
          "column": 3
        },
        "end": {
          "line": 4,
          "column": 17
        }
      }
    },
    {
      "name": "disabled",
      "type": "boolean",
      "optional": false,
      "default": null,
      "jsdoc": null,
      "span": {
        "start": {
          "line": 5,
          "column": 3
        },
        "end": {
          "line": 5,
          "column": 20
        }
      }
    }
  ],
  "resolved": null
}
```

#### `query component render`

List possible JSX trees returned by a component.

```text
query component render [OPTIONS] <COMPONENT>
```

| Argument or option  | Description                                                           |
| :------------------ | :-------------------------------------------------------------------- |
| `<COMPONENT>`       | Component ID, or a module ID or path followed by # and a binding name |
| `--output <OUTPUT>` | Output format [default: json] [possible values: json, tree]           |

<!-- fixture: render-elements -->

```bash
query component render input.tsx#T1
```

```json
[
  {
    "kind": "element",
    "tag": "section",
    "attributes": [
      {
        "name": "aria-label",
        "value": "Example"
      },
      {
        "spread": "props"
      },
      {
        "name": "hidden",
        "value": {
          "expression": "false",
          "literal": {
            "kind": "boolean",
            "value": false
          }
        }
      }
    ],
    "children": [
      {
        "kind": "element",
        "tag": "T2",
        "attributes": [],
        "children": []
      },
      {
        "kind": "text",
        "value": "Text"
      }
    ]
  }
]
```

With `--output tree`:

<!-- fixture: render-expressions -->

```bash
query component render input.tsx#T --output tree
```

```text
<section title={label}>
├── {label}
├── <strong>
│   └── {label}
├── <em>
└── <small>
```

Each item is one JSX tree that the component can return. Use `--output tree` for a readable outline.

#### `query component dependency list`

List the components that a component, value, or module references.

```text
query component dependency list [OPTIONS] <COMPONENT>
```

| Argument or option        | Description                                                                       |
| :------------------------ | :-------------------------------------------------------------------------------- |
| `<COMPONENT>`             | Component ID, module ID or path followed by # and a binding name, or a module     |
| `--max-depth <MAX_DEPTH>` | Maximum dependency distance (unlimited by default)                                |
| `--page <PAGE>`           | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>`   | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: component-dependencies-local -->

```bash
query component dependency list input.tsx#T1 --max-depth 1
```

```json
{
  "rows": [
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryoeO8zGDnVog8",
      "binding": "T2",
      "moduleId": "m_AAAAAAAAAAAcpV9xO84ryo",
      "degree": 1
    },
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryorrK15HWT6zg",
      "binding": "T3",
      "moduleId": "m_AAAAAAAAAAAcpV9xO84ryo",
      "degree": 1
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

`degree` is the number of render hops from the selected component.

The binding can be a value that is not a component, such as a route config.
Pass a module without `#` to start from its exports, including re-exports, and
top-level statements, such as `registerApp("name", () => App)`.

<!-- fixture: component-dependencies-module -->

```bash
query component dependency list input.tsx
```

```json
{
  "rows": [
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryoeO8zGDnVog8",
      "binding": "T2",
      "moduleId": "m_AAAAAAAAAAAcpV9xO84ryo",
      "degree": 1
    },
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryo7O-nsgpLJqE",
      "binding": "T4",
      "moduleId": "m_AAAAAAAAAAAcpV9xO84ryo",
      "degree": 1
    },
    {
      "id": "c_AAAAAAAAAAAMbgzi1gX07kv1H9vYBF33c",
      "binding": "T1",
      "moduleId": "m_AAAAAAAAAAAMbgzi1gX07k",
      "degree": 1
    },
    {
      "id": "c_AAAAAAAAAAAcpV9xO84ryoChM8ACIpjO0",
      "binding": "T5",
      "moduleId": "m_AAAAAAAAAAAcpV9xO84ryo",
      "degree": 2
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4
}
```

#### `query component dependents`

List the project components that render a target in JSX. By default, the command returns only direct renderers.

```text
query component dependents [OPTIONS] <COMPONENT>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<COMPONENT>`           | Component name, ID, or project-relative module#binding                             |
| `--package <PACKAGE>`   | Limit matching to this external package or public import specifier                 |
| `--transitive`          | Include indirect renderers                                                       |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: component-dependents -->

```bash
query component dependents --transitive --package @primer/react ActionMenu --page 2 --per-page 2
```

```json
{
  "rows": [
    {
      "id": "c_q4qBWj1zWtMnVMG-nLDH4AIfqVk6WE8xo",
      "moduleId": "m_q4qBWj1zWtMnVMG-nLDH4A",
      "path": "indirect.tsx",
      "binding": "Screen",
      "degree": 2,
      "evidence": "downstream",
      "span": {
        "start": { "line": 7, "column": 7 },
        "end": { "line": 7, "column": 18 }
      }
    },
    {
      "id": "c_q4qBWj1zWtMnVMG-nLDH4AznKGqjCw4zs",
      "moduleId": "m_q4qBWj1zWtMnVMG-nLDH4A",
      "path": "indirect.tsx",
      "binding": "App",
      "degree": 3,
      "evidence": "downstream",
      "span": {
        "start": { "line": 13, "column": 10 },
        "end": { "line": 13, "column": 20 }
      }
    }
  ],
  "totalRows": 4,
  "page": 2,
  "pageSize": 2
}
```

Rows sort by shortest render distance, then by path and binding. Each renderer appears once. A `degree` of `1` means the component renders the target directly.

#### `query component path`

Find one shortest path along static component dependencies from `--from` to `--to`.
The result includes both endpoints. If the destination is not reachable, the command prints `null`.
Values that are not components, such as component maps and route arrays, pass the path through without adding a step.
When several paths are equally short, the command picks one in path and binding order.

`--to` names a project module when it is an ID or an existing file, including a file in `node_modules`. Otherwise it is an import specifier and export, such as `@primer/react#ActionMenu`, `@primer/react/lib/ActionMenu.js#ActionMenu`, or `./header#default`. It matches imports and barrel re-exports of that export from exactly that specifier, even when the specifier resolves to a workspace package or other project source. Other exports of the same specifier are followed to the components that define them. Paths do not pass through installed packages.

```text
query component path [OPTIONS] --from <FROM> --to <TO>
```

| Argument or option  | Description                                                                 |
| :------------------ | :-------------------------------------------------------------------------- |
| `--from <FROM>`     | Component ID, or `module#binding` with a module ID or project-relative path |
| `--to <TO>`         | Same as `--from`, or `specifier#export` for an import specifier             |
| `--format <FORMAT>` | Output format (only `json`, the default)                                    |

<!-- fixture: component-path -->

```bash
query component path --from packages/issues/routes.tsx#IssuesIndex --to @primer/react#ActionMenu --format json
```

```json
[
  {
    "path": "packages/issues/routes.tsx",
    "binding": "IssuesIndex"
  },
  {
    "path": "packages/issues/menu.tsx",
    "binding": "IssuesMenu"
  },
  {
    "package": "@primer/react",
    "binding": "ActionMenu"
  }
]
```

#### `query component reuse list`

Rank components by the number of project components that render them.

```text
query component reuse list [OPTIONS]
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: component-splash-zone -->

```bash
query component reuse list --page 1 --per-page 2
```

```json
{
  "rows": [
    {
      "binding": "Button",
      "package": "@fixture/ui",
      "consumers": 3,
      "renderSites": 4
    },
    {
      "binding": "A",
      "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
      "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
      "path": "direct.tsx",
      "consumers": 2,
      "renderSites": 2
    }
  ],
  "totalRows": 5,
  "page": 1,
  "pageSize": 2
}
```

Rows sort by the number of consuming components. Package components have a `package` field. Project components have `id`, `moduleId`, and `path` fields.

#### `query component impact list`

List direct and downstream JSX consumers of a component or prop, or trace a
specific string prop value through wrappers.

```text
query component impact list [OPTIONS] <COMPONENT>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<COMPONENT>`           | Component name, ID, or project-relative module#binding                            |
| `--package <PACKAGE>`   | Limit matching to this package or public import specifier                         |
| `--prop <PROP>`         | Select a prop. Without `--value`, filter only the first render hop.               |
| `--value <VALUE>`       | Trace this exact string value through wrappers (requires `--prop`).               |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

Use `--prop variant --value danger` to follow `variant="danger"` through
explicitly forwarded props and spreads. Each result includes `propTrace`,
the JSX sites from the caller to the target, and evidence of either
`prop-value-match` or `possible-prop-value` for unresolved expressions or
spreads. A static match does not mean the branch runs at runtime.

<!-- fixture: component-splash-zone -->

```bash
query component impact list Button --package @fixture/ui --prop size --page 1 --per-page 2
```

```json
{
  "rows": [
    {
      "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
      "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
      "path": "direct.tsx",
      "binding": "A",
      "degree": 1,
      "evidence": "explicit-prop",
      "span": {
        "start": {
          "line": 7,
          "column": 7
        },
        "end": {
          "line": 7,
          "column": 31
        }
      }
    },
    {
      "id": "c_q4qBWj1zWtMoITnhgA9V8ELlVxJCK-Qh0",
      "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
      "path": "direct.tsx",
      "binding": "Spread",
      "degree": 1,
      "evidence": "possible-spread",
      "span": {
        "start": {
          "line": 16,
          "column": 7
        },
        "end": {
          "line": 16,
          "column": 31
        }
      }
    }
  ],
  "totalRows": 5,
  "page": 1,
  "pageSize": 2
}
```

`degree` is 1 for direct consumers and higher for downstream consumers. `evidence` tells how the consumer was matched, such as `explicit-prop`, `possible-spread`, or `outside-component` for JSX outside detected components. Pass a member such as `ActionList.Item` to match compound component members.

#### `query component lookup list`

Find every public package or workspace export with a given name.

```text
query component lookup list [OPTIONS] <NAME>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<NAME>`                | Public export name                                                                |
| `--package <PACKAGE>`   | Search matching entrypoints across installed package versions                     |
| `--workspace <WORKSPACE>` | Search public entrypoints from one workspace                                      |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

Set exactly one of `--package` or `--workspace`. The query returns each
matching candidate separately, including the public subpath and defining
selector when it can resolve one. It skips non-module exports such as package
manifests and stylesheets.

<!-- fixture: release-impact -->

```bash
query component lookup list Button --package @fixture/ui --page 1 --per-page 1
```

```json
{
  "rows": [
    {
      "package": "@fixture/ui",
      "version": "1.0.0",
      "workspace": null,
      "subpath": "./controls",
      "exportedName": "Button",
      "definingSelector": "node_modules/@fixture/ui/button.js#Button"
    }
  ],
  "totalRows": 3,
  "page": 1,
  "pageSize": 1
}
```

#### `query component impact list-many`

Find what to test after changing several components. Returns a JSON array
of independently paginated results in argument order, with warnings printed
once on stderr.

```text
query component impact list-many [OPTIONS] <COMPONENTS>...
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<COMPONENTS>...`       | One or more names, IDs, or project-relative `module#binding` selectors             |
| `--package <PACKAGE>`   | Limit matching to this package or public import specifier                         |
| `--prop <PROP>`         | Select a prop. Without `--value`, filter only the first render hop.               |
| `--value <VALUE>`       | Trace this exact string value through wrappers (requires `--prop`).               |
| `--page <PAGE>`         | One-based page number for each selector. See [Pagination](#pagination).           |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: component-splash-zone -->

```bash
query component impact list-many Button Missing --package @fixture/ui --prop size --page 1 --per-page 1
```

```json
[
  {
    "rows": [
      {
        "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
        "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
        "path": "direct.tsx",
        "binding": "A",
        "degree": 1,
        "evidence": "explicit-prop",
        "span": {
          "start": { "line": 7, "column": 7 },
          "end": { "line": 7, "column": 31 }
        }
      }
    ],
    "totalRows": 5,
    "page": 1,
    "pageSize": 1
  },
  {
    "rows": [],
    "totalRows": 0,
    "page": 1,
    "pageSize": 1
  }
]
```

#### `query component impact session`

Keep a process open when an agent needs to choose the next selector after
reading an impact result. The command scans once, then accepts one component
name, ID, or project-relative `module#binding` per line on stdin. Each selector
produces one compact JSON page on stdout before the next request is needed.
Warnings are printed once on stderr. Close stdin to exit.

The session is an in-memory view of the initial scan. It does not reflect
later edits; start a new process after changing files.

```text
query component impact session [OPTIONS]
```

| Option                  | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `--package <PACKAGE>`   | Limit matching to this package or public import specifier                         |
| `--prop <PROP>`         | Select a prop. Without `--value`, filter only the first render hop.               |
| `--value <VALUE>`       | Trace this exact string value through wrappers (requires `--prop`).               |
| `--page <PAGE>`         | One-based page number for each selector. See [Pagination](#pagination).           |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: component-splash-zone -->

```bash
query component impact session --package @fixture/ui --prop size --page 1 --per-page 1 < impact-session.txt
```

```text
{"rows":[{"id":"c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU","moduleId":"m_q4qBWj1zWtMoITnhgA9V8E","path":"direct.tsx","binding":"A","degree":1,"evidence":"explicit-prop","span":{"start":{"line":7,"column":7},"end":{"line":7,"column":31}}}],"totalRows":5,"page":1,"pageSize":1}
{"rows":[],"totalRows":0,"page":1,"pageSize":1}
```

### Style commands

#### `query style selectors`

Find rules in project `.css` and `.scss` files by selector, or omit the
selector to list every rule. Nested rules match by their full selector, such
as `.wrap [data-component='Button']`.

```text
query style selectors [OPTIONS] [SELECTOR]
```

| Argument or option      | Description                                                                                         |
| :---------------------- | :-------------------------------------------------------------------------------------------------- |
| `[SELECTOR]`            | Selector text. Quote it if it contains spaces or shell characters. Omit it to list every rule.      |
| `--contains`            | Match selectors that contain the text, such as `.root:hover` for `.root`, instead of the exact text. |
| `--path <PATH>`         | Only search this project-relative directory, such as `src` or `node_modules/@acme/ui`.               |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                                                |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when `--page` is set).                                                 |

<!-- fixture: css-style-overrides -->

```bash
query style selectors .root --contains --page 2 --per-page 1
```

```json
{
  "rows": [
    {
      "path": "Card.module.css",
      "selector": ".root:hover",
      "conditions": [],
      "span": {
        "start": { "line": 7, "column": 1 },
        "end": { "line": 7, "column": 12 }
      },
      "declarations": [
        {
          "property": "color",
          "value": "gray",
          "important": false,
          "span": {
            "start": { "line": 8, "column": 3 },
            "end": { "line": 8, "column": 14 }
          }
        }
      ]
    }
  ],
  "totalRows": 2,
  "page": 2,
  "pageSize": 1
}
```

Each selector in a comma-separated list is its own row. `conditions` lists
any enclosing `@media`, `@supports`, `@container`, `@layer`, or `@keyframes`
rules, and Sass `@include` rules with a content block. Each `@keyframes` step,
such as `from` or `50%`, is its own row. Each declaration's `value` leaves
out `!important`, and `important` reports whether it was there. Rows sort by
path, then by position in the file, with a rule before the rules nested in
it. The search skips `node_modules` unless `--path` points into it.

<!-- fixture: style-selectors-scss -->

```bash
query style selectors --page 1 --per-page 1
```

```json
{
  "rows": [
    {
      "path": "styles.scss",
      "selector": ".wrap",
      "conditions": [],
      "span": {
        "start": { "line": 4, "column": 1 },
        "end": { "line": 4, "column": 6 }
      },
      "declarations": [
        {
          "property": "padding",
          "value": "$gap",
          "important": false,
          "span": {
            "start": { "line": 5, "column": 3 },
            "end": { "line": 5, "column": 16 }
          }
        }
      ]
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 1
}
```

<!-- fixture: style-selectors-keyframes -->

```bash
query style selectors 50%
```

```json
{
  "rows": [
    {
      "path": "animations.css",
      "selector": "50%",
      "conditions": ["@keyframes pulse"],
      "span": {
        "start": { "line": 6, "column": 3 },
        "end": { "line": 6, "column": 6 }
      },
      "declarations": [
        {
          "property": "opacity",
          "value": "var(--pulse-opacity, 0.5)",
          "important": false,
          "span": {
            "start": { "line": 7, "column": 5 },
            "end": { "line": 7, "column": 39 }
          }
        }
      ]
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

Stylesheets and Sass blocks that Query skips print a warning on stderr. See
[Styles](../query/docs/references/styles.md#scss) for the SCSS that Query
supports.

#### `query style impact`

Before changing a CSS rule, find which components use a class from its
selector, which components render them, and where another rule or a `style`
prop may compete.

```text
query style impact [OPTIONS] <STYLESHEET> <SELECTOR>
```

| Argument or option      | Description                                                                                  |
| :---------------------- | :------------------------------------------------------------------------------------------- |
| `<STYLESHEET>`          | `.module.css` path relative to the project root, including installed packages in `node_modules`. |
| `<SELECTOR>`            | One selector as written in the stylesheet. Quote it if it contains spaces or shell characters. |
| `--property <PROPERTY>` | Limit the query to rules that declare this CSS property.                                      |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                                         |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when `--page` is set).                                          |

<!-- fixture: css-module-splash-zone -->

```bash
query style impact Button.module.css .root:hover --property background-color --page 1 --per-page 1
```

```json
{
  "rows": [
    {
      "id": "c_q4qBWj1zWtMgrBhAjHrKz4iWyU_0Hoh_A",
      "moduleId": "m_q4qBWj1zWtMgrBhAjHrKz4",
      "path": "Button.tsx",
      "binding": "Button",
      "degree": 0,
      "uses": [
        {
          "kind": "element",
          "classes": ["root"],
          "span": {
            "start": { "line": 4, "column": 10 },
            "end": { "line": 4, "column": 66 }
          }
        }
      ],
      "overrides": [],
      "inlineOverrides": [],
      "via": null
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 1,
  "rules": [
    {
      "path": "Button.module.css",
      "selector": ".root:hover",
      "conditions": [],
      "span": {
        "start": { "line": 6, "column": 1 },
        "end": { "line": 6, "column": 12 }
      }
    }
  ]
}
```

Degree `0` means the component uses a class from the selector directly.
Higher degrees count render hops. `overrides` links competing declarations
that can set the same property on the same element. `inlineOverrides` links
a rule declaration to a `style` prop declaration on the same element that
sets the property to a different value, or to a value Query cannot read.
Neither tells you which declaration wins in the browser. Components from
installed packages count when their source in `node_modules` uses JSX. Each page keeps the matching `rules`
and the full `totalRows` count. Warnings print to stderr.

### Package commands

#### `query package list`

List direct external packages across the project.

```text
query package list [OPTIONS]
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: packages-project-npm -->

```bash
query package list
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
      "name": "mod-shared",
      "version": "3.1.0"
    },
    {
      "name": "mod-test",
      "version": "4.0.1"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4
}
```

Rows sort by name, then version. `version` is the resolved version from the lockfile. If there is no lockfile resolution, Yarn v1 uses a matching workspace's version when it satisfies the declared range; otherwise, the range from `package.json` is used. For two-document pnpm lockfiles, Query uses the project dependency document.

#### `query package entrypoint list`

List public entrypoints of an installed package. Subpaths that point to
non-module files (such as JSON) are skipped. Subpaths that can't be resolved are
left out and reported as warnings on stderr.

```text
query package entrypoint list [OPTIONS] <PACKAGE> <VERSION>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: package-entrypoints -->

```bash
query package entrypoint list @fixture/ui 1.2.0
```

```json
{
  "rows": [
    {
      "subpath": ".",
      "moduleId": "m_A33OgciSKPw_h9FmH-K0kM"
    },
    {
      "subpath": "./feature",
      "moduleId": "m_A33OgciSKPwQqlAap5iM_0"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

#### `query package entrypoint list-used`

List package entrypoints detected in project usage.

```text
query package entrypoint list-used [OPTIONS] <PACKAGE> <VERSION>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: package-export-dependents -->

```bash
query package entrypoint list-used @fixture/ui 1.2.0
```

```json
{
  "rows": [
    {
      "subpath": "./controls"
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

#### `query package entrypoint export list`

List the exports of a public package entrypoint. Each row has a `resolution`
of `resolved` or `unresolved`. An export whose origin can't be resolved is
listed as an `unresolved` row with a `reason` instead of an `exportKind`, and is
also reported as a warning on stderr. Only the requested page is resolved, so
`totalRows` counts every export and each page is full.

```text
query package entrypoint export list [OPTIONS] <PACKAGE> <VERSION> <SUBPATH>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `<SUBPATH>`             | Public package subpath (. for the root)                                           |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: package-entrypoint-exports -->

```bash
query package entrypoint export list @fixture/ui 1.2.0 ./feature
```

```json
{
  "rows": [
    {
      "resolution": "resolved",
      "binding": "t3",
      "exportKind": "value",
      "span": {
        "start": {
          "line": 1,
          "column": 10
        },
        "end": {
          "line": 1,
          "column": 18
        }
      }
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

Here the entrypoint re-exports `missing` from a module that doesn't declare it:

<!-- fixture: package-entrypoint-exports-pnpm -->

```bash
query package entrypoint export list @fixture/ui 1.2.0 . --page 2 --per-page 1
```

```json
{
  "rows": [
    {
      "resolution": "unresolved",
      "binding": "missing",
      "reason": "cannot resolve export \"missing\" in node_modules/@fixture/ui/values.js",
      "span": {
        "start": {
          "line": 2,
          "column": 10
        },
        "end": {
          "line": 2,
          "column": 17
        }
      }
    }
  ],
  "totalRows": 3,
  "page": 2,
  "pageSize": 1
}
```

#### `query package export list`

List package exports detected in project usage.

```text
query package export list [OPTIONS] <PACKAGE> <VERSION>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |
| `--subpath <SUBPATH>`   | Only list exports for this public package subpath (. for the root)                |

<!-- fixture: package-export-dependents -->

```bash
query package export list @fixture/ui 1.2.0
```

```json
{
  "rows": [
    {
      "subpath": "./controls",
      "binding": "Button"
    },
    {
      "subpath": "./controls",
      "binding": "Dialog"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2
}
```

#### `query package export dependent list`

List workspaces, modules, and components that use an export, following local re-exports.

```text
query package export dependent list [OPTIONS] <PACKAGE> <VERSION> <SUBPATH> <IMPORTED>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `<SUBPATH>`             | Public package subpath (. for the root)                                           |
| `<IMPORTED>`            | Exported name (not the local import alias)                                        |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: package-export-dependents -->

```bash
query package export dependent list @fixture/ui 1.2.0 ./controls Button --page 1 --per-page 3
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
      "id": "m_q4qBWj1zWtM_iLPsbmdI7Q"
    }
  ],
  "totalRows": 8,
  "page": 1,
  "pageSize": 3
}
```

Unlike [`query package import-dependent list`](#query-package-import-dependent-list), this command follows local re-exports, so it also finds modules that import the export through a barrel file.

#### `query package export impact list`

Report dependents, JSX impact, source sites, and coverage for one exact public
export of a package version.

```text
query package export impact list [OPTIONS] <PACKAGE> <VERSION> <SUBPATH> <IMPORTED>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Exact package version                                                             |
| `<SUBPATH>`             | Public package subpath (. for the root)                                           |
| `<IMPORTED>`            | Exported name (not the local import alias)                                        |
| `--prop <PROP>`         | Only match render sites passing this prop or spreading props                     |
| `--strict`              | Fail when the target is unresolved or any module is skipped                      |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

The report keeps the exact target and scan coverage with four paginated
collections: `dependents`, `traceSites`, concise `components`, and every JSX
`sites` row with the attributes passed at that site. Each site has the full
JSX tag in `tagName`, such as `ActionList.Item` for a compound member of
`ActionList`. Sites outside detected components use `outside-component`
evidence. An empty result is not complete when `coverage.complete` is false.
The scan follows referenced local re-exports even outside normal discovery.
Packages without an `exports` map also support legacy root and deep imports.
The command fails for a package version linked to a workspace.

<!-- fixture: release-impact -->

```bash
query package export impact list @fixture/ui 1.0.0 ./controls Button --page 1 --per-page 1
```

```json
{
  "target": {
    "package": "@fixture/ui",
    "version": "1.0.0",
    "subpath": "./controls",
    "binding": "Button",
    "resolution": "resolved"
  },
  "coverage": {
    "filesScanned": 8,
    "filesSkipped": [
      {
        "path": "packages/v1/broken.tsx",
        "reason": "Expected `:` but found `<`"
      }
    ],
    "complete": false
  },
  "dependents": {
    "rows": [
      {
        "kind": "workspace",
        "id": "w_Shj75uzZzPc"
      }
    ],
    "totalRows": 5,
    "page": 1,
    "pageSize": 1
  },
  "traceSites": {
    "rows": [
      {
        "path": "packages/v1/base.tsx",
        "localName": "LocalButton",
        "imported": "Button",
        "exported": null,
        "evidence": "import",
        "span": {
          "start": {
            "line": 1,
            "column": 1
          },
          "end": {
            "line": 1,
            "column": 62
          }
        },
        "trace": [
          "@fixture/ui@1.0.0:./controls#Button",
          "packages/v1/base.tsx"
        ]
      }
    ],
    "totalRows": 3,
    "page": 1,
    "pageSize": 1
  },
  "components": {
    "rows": [
      {
        "id": "c_Shj75uzZzPc5xHLICEirKgfe0oM3VA3A0",
        "moduleId": "m_Shj75uzZzPc5xHLICEirKg",
        "path": "packages/v1/base.tsx",
        "binding": "Wrapper",
        "degree": 1,
        "evidence": "direct-render",
        "span": {
          "start": {
            "line": 8,
            "column": 7
          },
          "end": {
            "line": 8,
            "column": 40
          }
        }
      }
    ],
    "totalRows": 3,
    "page": 1,
    "pageSize": 1
  },
  "sites": {
    "rows": [
      {
        "id": "c_Shj75uzZzPc5xHLICEirKgfe0oM3VA3A0",
        "moduleId": "m_Shj75uzZzPc5xHLICEirKg",
        "path": "packages/v1/base.tsx",
        "binding": "Wrapper",
        "localName": "LocalButton",
        "tagName": "LocalButton",
        "degree": 1,
        "evidence": "direct-render",
        "span": {
          "start": {
            "line": 8,
            "column": 7
          },
          "end": {
            "line": 8,
            "column": 40
          }
        },
        "attributes": [
          {
            "name": "variant",
            "value": "primary",
            "span": {
              "start": {
                "line": 8,
                "column": 20
              },
              "end": {
                "line": 8,
                "column": 37
              }
            }
          }
        ],
        "trace": [
          {
            "path": "packages/v1/base.tsx",
            "binding": "Wrapper",
            "localName": "LocalButton"
          }
        ]
      }
    ],
    "totalRows": 4,
    "page": 1,
    "pageSize": 1
  }
}
```

#### `query package usage list`

List every import binding and JSX site of the packages that match names or glob
patterns, using one project analysis.

```text
query package usage list [OPTIONS] <PACKAGES>...
```

| Argument or option | Description                                                              |
| :----------------- | :----------------------------------------------------------------------- |
| `<PACKAGES>...`    | Package names or glob patterns, such as `@primer/react` or `'@primer/*'` |

The output has two arrays. `imports` has one row per import binding, with the
package, version, public subpath, imported name, local name, `importKind`
(`value` or `type`, including inline `type` bindings), and the binding's span.
`sites` has every JSX site that renders a value imported from a matching
package, with the full tag in `tagName`, its attributes, and `direct-render` or
`outside-component` evidence.

Patterns match package names, so `'@primer/*'` matches `@primer/react` but not
a deep import's subpath. Quote patterns so the shell does not expand them. The
version is the one installed nearest to the module, or otherwise the version
its workspace resolves from the lockfile. A workspace package has its
`package.json` version. The version is `null` when none of these is known.
Only static import declarations count, and sites must render the imported
binding directly. Use
[`query package export impact list`](#query-package-export-impact-list) to
follow local re-exports and wrappers for one export.

<!-- fixture: package-usage -->

```bash
query package usage list @fixture/ui @fixture/icons
```

```json
{
  "imports": [
    {
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "package": "@fixture/ui",
      "version": "1.2.0",
      "subpath": ".",
      "imported": "ActionList",
      "localName": "ActionList",
      "importKind": "value",
      "span": {
        "start": {
          "line": 1,
          "column": 10
        },
        "end": {
          "line": 1,
          "column": 20
        }
      }
    },
    {
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "package": "@fixture/ui",
      "version": "1.2.0",
      "subpath": ".",
      "imported": "Button",
      "localName": "PrimaryButton",
      "importKind": "value",
      "span": {
        "start": {
          "line": 1,
          "column": 22
        },
        "end": {
          "line": 1,
          "column": 45
        }
      }
    },
    {
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "package": "@fixture/ui",
      "version": "1.2.0",
      "subpath": ".",
      "imported": "ButtonProps",
      "localName": "ButtonProps",
      "importKind": "type",
      "span": {
        "start": {
          "line": 1,
          "column": 47
        },
        "end": {
          "line": 1,
          "column": 63
        }
      }
    },
    {
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "package": "@fixture/icons",
      "version": "3.0.1",
      "subpath": ".",
      "imported": "*",
      "localName": "Icons",
      "importKind": "value",
      "span": {
        "start": {
          "line": 2,
          "column": 8
        },
        "end": {
          "line": 2,
          "column": 18
        }
      }
    }
  ],
  "sites": [
    {
      "id": "c_dvDqfnvgy4MhVVj5C11lj0bBedj6k6Ca4",
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "binding": "Menu",
      "package": "@fixture/ui",
      "version": "1.2.0",
      "subpath": ".",
      "imported": "ActionList",
      "localName": "ActionList",
      "tagName": "ActionList.Item",
      "evidence": "direct-render",
      "span": {
        "start": {
          "line": 7,
          "column": 7
        },
        "end": {
          "line": 7,
          "column": 35
        }
      },
      "attributes": [
        {
          "name": "disabled",
          "value": true,
          "span": {
            "start": {
              "line": 7,
              "column": 24
            },
            "end": {
              "line": 7,
              "column": 32
            }
          }
        }
      ]
    },
    {
      "id": "c_dvDqfnvgy4MhVVj5C11lj0bBedj6k6Ca4",
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "binding": "Menu",
      "package": "@fixture/ui",
      "version": "1.2.0",
      "subpath": ".",
      "imported": "Button",
      "localName": "PrimaryButton",
      "tagName": "PrimaryButton",
      "evidence": "direct-render",
      "span": {
        "start": {
          "line": 8,
          "column": 7
        },
        "end": {
          "line": 8,
          "column": 35
        }
      },
      "attributes": [
        {
          "spread": "props",
          "span": {
            "start": {
              "line": 8,
              "column": 22
            },
            "end": {
              "line": 8,
              "column": 32
            }
          }
        }
      ]
    },
    {
      "id": "c_dvDqfnvgy4MhVVj5C11lj0twpmNOYL10Q",
      "moduleId": "m_dvDqfnvgy4MhVVj5C11lj0",
      "path": "packages/app/menu.tsx",
      "binding": "icon",
      "package": "@fixture/icons",
      "version": "3.0.1",
      "subpath": ".",
      "imported": "CheckIcon",
      "localName": "CheckIcon",
      "tagName": "Icons.CheckIcon",
      "evidence": "outside-component",
      "span": {
        "start": {
          "line": 13,
          "column": 21
        },
        "end": {
          "line": 13,
          "column": 50
        }
      },
      "attributes": [
        {
          "name": "size",
          "value": {
            "expression": "16",
            "literal": {
              "kind": "number",
              "value": 16
            }
          },
          "span": {
            "start": {
              "line": 13,
              "column": 38
            },
            "end": {
              "line": 13,
              "column": 47
            }
          }
        }
      ]
    }
  ]
}
```

#### `query package dependent list`

List workspaces and modules that depend on a package.

```text
query package dependent list [OPTIONS] <PACKAGE> <VERSION>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: package-dependents -->

```bash
query package dependent list @fixture/ui 1.2.0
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
      "id": "m_q4qBWj1zWtMuSXaoa-ZOr0"
    },
    {
      "kind": "module",
      "id": "m_dvDqfnvgy4MWRfcW2DnvOY"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4
}
```

#### `query package import-dependent list`

List modules and components that reference a package export.

```text
query package import-dependent list [OPTIONS] <PACKAGE> <VERSION> <SUBPATH> <IMPORTED>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<PACKAGE>`             | External package name                                                             |
| `<VERSION>`             | Package version                                                                   |
| `<SUBPATH>`             | Public package subpath (. for the root)                                           |
| `<IMPORTED>`            | Exported name (not the local import alias)                                        |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

<!-- fixture: package-import-dependents -->

```bash
query package import-dependent list @fixture/ui 1.2.0 ./feature t1
```

```json
{
  "rows": [
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMcpV9xO84ryo"
    },
    {
      "kind": "module",
      "id": "m_q4qBWj1zWtMRiZMcJJ-c1E"
    },
    {
      "kind": "component",
      "id": "c_q4qBWj1zWtMcpV9xO84ryov1H9vYBF33c"
    }
  ],
  "totalRows": 3,
  "page": 1,
  "pageSize": 3
}
```

Only direct imports count. Use [`query package export dependent list`](#query-package-export-dependent-list) to follow re-exports.

#### `query batch export impact list`

Run the same exact-export impact workflow for repositories described in a JSON
manifest. Each result remains nested under its repository name and commit;
opaque IDs are never combined across roots.

```text
query batch export impact list [OPTIONS] <MANIFEST>
```

| Argument or option      | Description                                                                       |
| :---------------------- | :-------------------------------------------------------------------------------- |
| `<MANIFEST>`            | JSON file containing `repositories` with name, root, commit, package, version, subpath, and binding |
| `--prop <PROP>`         | Only match render sites passing this prop or spreading props                     |
| `--strict`              | Return failure when any target is unresolved or scan is incomplete                |
| `--page <PAGE>`         | One-based page number. See [Pagination](#pagination).                             |
| `--per-page <PER_PAGE>` | Rows per page (defaults to 10 when --page is set). See [Pagination](#pagination). |

The manifest path is resolved from `--root` (the current directory by
default). Relative repository roots are resolved from the manifest's directory.
The command writes a result for each repository, then exits with an error if any
checkout cannot be opened or any query fails. With `--strict`, an unresolved
target or incomplete report also causes a nonzero exit.

<!-- fixture: release-impact -->

```bash
query batch export impact list batch.json --page 1 --per-page 1
```

```json
[
  {
    "repository": "consumer-v1",
    "root": ".",
    "commit": "0123456789abcdef0123456789abcdef01234567",
    "target": {
      "package": "@fixture/ui",
      "version": "1.0.0",
      "subpath": "./controls",
      "binding": "Button"
    },
    "report": {
      "target": {
        "package": "@fixture/ui",
        "version": "1.0.0",
        "subpath": "./controls",
        "binding": "Button",
        "resolution": "resolved"
      },
      "coverage": {
        "filesScanned": 8,
        "filesSkipped": [
          {
            "path": "packages/v1/broken.tsx",
            "reason": "Expected `:` but found `<`"
          }
        ],
        "complete": false
      },
      "dependents": {
        "rows": [
          {
            "kind": "workspace",
            "id": "w_Shj75uzZzPc"
          }
        ],
        "totalRows": 5,
        "page": 1,
        "pageSize": 1
      },
      "traceSites": {
        "rows": [
          {
            "path": "packages/v1/base.tsx",
            "localName": "LocalButton",
            "imported": "Button",
            "exported": null,
            "evidence": "import",
            "span": {
              "start": {
                "line": 1,
                "column": 1
              },
              "end": {
                "line": 1,
                "column": 62
              }
            },
            "trace": [
              "@fixture/ui@1.0.0:./controls#Button",
              "packages/v1/base.tsx"
            ]
          }
        ],
        "totalRows": 3,
        "page": 1,
        "pageSize": 1
      },
      "components": {
        "rows": [
          {
            "id": "c_Shj75uzZzPc5xHLICEirKgfe0oM3VA3A0",
            "moduleId": "m_Shj75uzZzPc5xHLICEirKg",
            "path": "packages/v1/base.tsx",
            "binding": "Wrapper",
            "degree": 1,
            "evidence": "direct-render",
            "span": {
              "start": {
                "line": 8,
                "column": 7
              },
              "end": {
                "line": 8,
                "column": 40
              }
            }
          }
        ],
        "totalRows": 3,
        "page": 1,
        "pageSize": 1
      },
      "sites": {
        "rows": [
          {
            "id": "c_Shj75uzZzPc5xHLICEirKgfe0oM3VA3A0",
            "moduleId": "m_Shj75uzZzPc5xHLICEirKg",
            "path": "packages/v1/base.tsx",
            "binding": "Wrapper",
            "localName": "LocalButton",
            "tagName": "LocalButton",
            "degree": 1,
            "evidence": "direct-render",
            "span": {
              "start": {
                "line": 8,
                "column": 7
              },
              "end": {
                "line": 8,
                "column": 40
              }
            },
            "attributes": [
              {
                "name": "variant",
                "value": "primary",
                "span": {
                  "start": {
                    "line": 8,
                    "column": 20
                  },
                  "end": {
                    "line": 8,
                    "column": 37
                  }
                }
              }
            ],
            "trace": [
              {
                "path": "packages/v1/base.tsx",
                "binding": "Wrapper",
                "localName": "LocalButton"
              }
            ]
          }
        ],
        "totalRows": 4,
        "page": 1,
        "pageSize": 1
      }
    },
    "error": null
  }
]
```

## License

Licensed under the [MIT License](https://github.com/joshblack/query/blob/main/LICENSE).
