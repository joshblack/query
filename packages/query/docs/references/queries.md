# Queries

**Use when:** choosing a function, passing its arguments and options, reading
its result, or paging through rows.

## API

Every function takes one object. Specify the required inputs and optional
fields together, without a nested `options` object. Project queries are async.
[`nodeParents`](ids.md#finding-parents-with-nodeparents) is synchronous and
takes only `{ id }`.

```ts
import { listModuleImports, moduleSource } from "@joshblack/query";

const imports = await listModuleImports({
  root,
  module: "input.ts",
  page: 1,
  pageSize: 10,
});
const source = await moduleSource({
  root,
  module: imports.rows[0].source!,
});
```

- `root` is the project directory. A relative path resolves against
  `process.cwd()`.
- Each call opens the project from scratch, so results always reflect the
  files on disk at the time of the call.
- `index.d.ts` declares every function, option, and result type. It is
  generated from the Rust binding, so it matches the installed addon.

When updating a positional call, turn each input into the named field below.
Move any fields from the former trailing options object into the same object.

## Functions

The selector fields accept:

| Selector   | Accepts                                                                                           |
| :--------- | :------------------------------------------------------------------------------------------------ |
| Workspace  | A workspace ID, a project-relative directory (`packages/ui`, `.` for the root), or a unique name   |
| Module     | A module ID or a project-relative file path (`src/index.ts`)                                      |
| Component  | A component ID, or `<module>#<binding>` where `<module>` is a module selector (`src/a.tsx#Button`) |
| Entrypoint | An entrypoint ID, or `<workspace>#<subpath>` (`packages/ui#./button`, `.#.`)                     |

Workspace IDs and paths take precedence over names, and an ambiguous name is
an error.

Pagination adds the optional `page` and `pageSize` fields.

| Function | Required fields | Optional fields | Reference |
| :------- | :-------------- | :-------------- | :-------- |
| `listWorkspaces` | `root` | Pagination | [Workspaces](workspaces.md#listworkspaces) |
| `lookupWorkspace` | `root`, `workspace` | | [Workspaces](workspaces.md#lookupworkspace) |
| `listWorkspaceModules` | `root`, `workspace` | Pagination | [Workspaces](workspaces.md#listworkspacemodules) |
| `listWorkspaceComponents` | `root`, `workspace` | Pagination | [Workspaces](workspaces.md#listworkspacecomponents) |
| `listWorkspaceDependencies` | `root`, `workspace` | Pagination | [Workspaces](workspaces.md#listworkspacedependencies) |
| `listWorkspacePackages` | `root`, `workspace` | Pagination | [Packages](packages.md#listpackages-and-listworkspacepackages) |
| `listWorkspaceEntrypoints` | `root`, `workspace` | Pagination | [Workspaces](workspaces.md#listworkspaceentrypoints) |
| `listWorkspaceEntrypointExports` | `root`, `entrypoint` | Pagination | [Workspaces](workspaces.md#listworkspaceentrypointexports) |
| `listWorkspaceEntrypointExportDependents` | `root`, `entrypoint`, `imported` | Pagination | [Workspaces](workspaces.md#listworkspaceentrypointexportdependents) |
| `moduleSource` | `root`, `module` | | [Modules](modules.md#modulesource) |
| `listModuleImports` | `root`, `module` | Pagination | [Modules](modules.md#listmoduleimports) |
| `listModuleExports` | `root`, `module` | Pagination | [Modules](modules.md#listmoduleexports) |
| `listModuleExportDependents` | `root`, `module`, `imported` | Pagination | [Modules](modules.md#listmoduleexportdependents) |
| `listModuleDependencies` | `root`, `module` | Pagination, `maxDepth` | [Modules](modules.md#listmoduledependencies) |
| `listModuleComponents` | `root`, `module` | Pagination | [Components](components.md#listprojectcomponents-and-listmodulecomponents) |
| `listProjectComponents` | `root` | Pagination | [Components](components.md#listprojectcomponents-and-listmodulecomponents) |
| `componentProps` | `root`, `component` | | [Components](components.md#componentprops) |
| `componentRender` | `root`, `component` | | [Components](components.md#componentrender) |
| `listComponentDependencies` | `root`, `component` | Pagination, `maxDepth` | [Components](components.md#listcomponentdependencies) |
| `listComponentReuse` | `root` | Pagination | [Components](components.md#listcomponentreuse) |
| `listComponentImpact` | `root`, `component` | Pagination, `package`, `prop`, `value` | [Components](components.md#listcomponentimpact) |
| `listComponentExportCandidates` | `root`, `exportedName` | Pagination, `package` or `workspace` | [Components](components.md#listcomponentexportcandidates) |
| `listComponentImpacts` | `root`, `components` | Pagination, `package`, `prop`, `value` | [Components](components.md#listcomponentimpacts) |
| `listStyleImpact` | `root`, `stylesheet`, `selector` | Pagination, `property` | [CSS Modules](styles.md#liststyleimpact) |
| `listPackages` | `root` | Pagination | [Packages](packages.md#listpackages-and-listworkspacepackages) |
| `listPackageEntrypoints` | `root`, `name`, `version` | Pagination | [Packages](packages.md#listpackageentrypoints) |
| `listPackageEntrypointExports` | `root`, `name`, `version`, `subpath` | Pagination | [Packages](packages.md#listpackageentrypointexports) |
| `listPackageDependents` | `root`, `name`, `version` | Pagination | [Packages](packages.md#listpackagedependents) |
| `listPackageImportDependents` | `root`, `name`, `version`, `subpath`, `imported` | Pagination | [Packages](packages.md#listpackageimportdependents) |
| `listUsedPackageEntrypoints` | `root`, `name`, `version` | Pagination | [Packages](packages.md#listusedpackageentrypoints) |
| `listUsedPackageExports` | `root`, `name`, `version` | Pagination, `subpath` | [Packages](packages.md#listusedpackageexports) |
| `listPackageExportDependents` | `root`, `name`, `version`, `subpath`, `imported` | Pagination | [Packages](packages.md#listpackageexportdependents) |
| `listPackageExportImpact` | `root`, `name`, `version`, `subpath`, `imported` | Pagination, `prop`, `strict` | [Packages](packages.md#listpackageexportimpact) |
| `listPackageUsage` | `root`, `packages` | | [Packages](packages.md#listpackageusage) |
| `nodeParents` | `id` | | [IDs](ids.md#finding-parents-with-nodeparents) |

## Results

List functions resolve with a page of rows:

```json
{
  "rows": [],
  "totalRows": 0,
  "page": 1,
  "pageSize": 0,
  "diagnostics": []
}
```

`lookupWorkspace`, `moduleSource`, `componentProps`, and `componentRender`
resolve with a single value. Their shapes are in the linked references.

Rows that point into a file add path fields for display:

| Field        | Meaning                                                                  |
| :----------- | :----------------------------------------------------------------------- |
| `modulePath` | Project-relative path of the module the row refers to                    |
| `spanPath`   | Project-relative path of the file that the row's `span` points into      |
| `path`       | Project-relative path from the row itself, such as a component's module |

A `span` has `start` and `end` positions. Lines and columns are one-based,
columns count UTF-16 code units, and `end` is exclusive.

## Pagination

Without `page`, a list query returns every row, and `pageSize` equals
`totalRows`.

```ts
const data = await listModuleImports({
  root,
  module: "input.ts",
  page: 2,
  pageSize: 2,
});
```

For a module with four imports, this resolves with the third and fourth rows
(trimmed here to `specifier`):

```json
{
  "rows": [
    {
      "specifier": "@src/z"
    },
    {
      "specifier": "fixture-package/feature"
    }
  ],
  "totalRows": 4,
  "page": 2,
  "pageSize": 2,
  "diagnostics": []
}
```

- `page` is one-based. `pageSize` defaults to `10` when `page` is set.
- `pageSize` without `page` is an error, and so is `0` for either one.
- A page past the end returns no rows; `totalRows` still has the full count.
- Each list has a stable sort order, documented with each query, and pages
  slice that order.

## Errors and diagnostics

A missing or mistyped required field throws synchronously, for example
``Missing field `root` ``. Other invalid inputs and failed lookups reject the
promise with an `Error`.
The message explains what went wrong, for example:

| Message                                           | Cause                                                          |
| :------------------------------------------------ | :------------------------------------------------------------- |
| `expected a component ID or module#binding`       | A component selector is not an ID or `<module>#<binding>`      |
| `expected an entrypoint ID or workspace#subpath`  | An entrypoint selector is not an ID or `<workspace>#<subpath>` |
| `resolve x: No such file or directory ...`        | A module selector is not an ID and no file has that path       |
| `page must be positive`                           | `page` is `0`                                                  |
| `pageSize must be positive`                       | `pageSize` is `0`                                              |
| `page must be a non-negative integer`             | `page`, `pageSize`, or `maxDepth` is negative or fractional    |
| `pageSize requires page`                          | `pageSize` was set without `page`                              |
| `unknown workspace "x"`                           | No workspace matches the selector                              |
| `ambiguous workspace name "x": ...`               | More than one workspace has that name; use a path or ID        |
| `unknown component "x"`                           | The module has no component with that binding                  |
| `package x@1.0.0 is not installed`                | No installed copy of the package has that exact version        |

`diagnostics` does not fail the query. `listProjectComponents`,
`listWorkspaceComponents`, `listComponentReuse`, `listComponentImpact`, and `listComponentImpacts` skip
modules with syntax errors and add a message for each one. Other list
functions always return an empty `diagnostics`. Treat a non-empty
`diagnostics` as a sign that results may be incomplete.
