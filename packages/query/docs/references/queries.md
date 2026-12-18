# Queries

**Use when:** choosing a function, passing its arguments and options, reading
its result, or paging through rows.

## API

Each query is its own async function. Required inputs are positional, with the
project `root` first. Optional inputs go in a trailing options object.

```ts
import { listModuleImports, moduleSource } from "@joshblack/query";

const imports = await listModuleImports(root, "input.ts", {
  page: 1,
  pageSize: 10,
});
const source = await moduleSource(root, imports.rows[0].source!);
```

- `root` is the project directory. A relative path resolves against
  `process.cwd()`.
- Each call opens the project from scratch, so results always reflect the
  files on disk at the time of the call.
- `index.d.ts` declares every function, option, and result type. It is
  generated from the Rust binding, so it matches the installed addon.

## Functions

The selector arguments accept:

| Selector   | Accepts                                                                                           |
| :--------- | :------------------------------------------------------------------------------------------------ |
| Workspace  | A workspace ID, a project-relative directory (`packages/ui`, `.` for the root), or a unique name   |
| Module     | A module ID or a project-relative file path (`src/index.ts`)                                      |
| Component  | A component ID, or `<module>#<binding>` where `<module>` is a module selector (`src/a.tsx#Button`) |
| Entrypoint | An entrypoint ID, or `<workspace>#<subpath>` (`packages/ui#./button`, `.#.`)                     |

Workspace IDs and paths take precedence over names, and an ambiguous name is
an error.

| Function                         | Arguments after `root`                       | Options                        | Reference                                                                  |
| :------------------------------- | :------------------------------------------- | :----------------------------- | :------------------------------------------------------------------------- |
| `listWorkspaces`                 |                                              | `PageOptions`                  | [Workspaces](workspaces.md#listworkspaces)                                 |
| `lookupWorkspace`                | `workspace`                                  |                                | [Workspaces](workspaces.md#lookupworkspace)                                |
| `listWorkspaceModules`           | `workspace`                                  | `PageOptions`                  | [Workspaces](workspaces.md#listworkspacemodules)                           |
| `listWorkspaceComponents`        | `workspace`                                  | `PageOptions`                  | [Workspaces](workspaces.md#listworkspacecomponents)                        |
| `listWorkspaceDependencies`      | `workspace`                                  | `PageOptions`                  | [Workspaces](workspaces.md#listworkspacedependencies)                      |
| `listWorkspacePackages`          | `workspace`                                  | `PageOptions`                  | [Packages](packages.md#listpackages-and-listworkspacepackages)             |
| `listWorkspaceEntrypoints`       | `workspace`                                  | `PageOptions`                  | [Workspaces](workspaces.md#listworkspaceentrypoints)                       |
| `listWorkspaceEntrypointExports` | `entrypoint`                                 | `PageOptions`                  | [Workspaces](workspaces.md#listworkspaceentrypointexports)                 |
| `listWorkspaceEntrypointExportDependents` | `entrypoint`, `imported` | `PageOptions` | [Workspaces](workspaces.md#listworkspaceentrypointexportdependents) |
| `moduleSource`                   | `module`                                     |                                | [Modules](modules.md#modulesource)                                         |
| `listModuleImports`              | `module`                                     | `PageOptions`                  | [Modules](modules.md#listmoduleimports)                                    |
| `listModuleExports`              | `module`                                     | `PageOptions`                  | [Modules](modules.md#listmoduleexports)                                    |
| `listModuleExportDependents` | `module`, `imported` | `PageOptions` | [Modules](modules.md#listmoduleexportdependents) |
| `listModuleDependencies`         | `module`                                     | `DependencyOptions`            | [Modules](modules.md#listmoduledependencies)                               |
| `listModuleComponents`           | `module`                                     | `PageOptions`                  | [Components](components.md#listprojectcomponents-and-listmodulecomponents) |
| `listProjectComponents`          |                                              | `PageOptions`                  | [Components](components.md#listprojectcomponents-and-listmodulecomponents) |
| `componentProps`                 | `component`                                  |                                | [Components](components.md#componentprops)                                 |
| `componentRender`                | `component`                                  |                                | [Components](components.md#componentrender)                                |
| `listComponentDependencies`      | `component`                                  | `DependencyOptions`            | [Components](components.md#listcomponentdependencies)                      |
| `listComponentReuse`             |                                              | `PageOptions`                  | [Components](components.md#listcomponentreuse)                             |
| `listComponentImpact`            | `component` (ID, `<path>#<binding>`, or name) | `ComponentImpactOptions`       | [Components](components.md#listcomponentimpact)                            |
| `listComponentExportCandidates`  | `exportedName`                               | `ComponentExportCandidateOptions` | [Components](components.md#listcomponentexportcandidates)                |
| `listComponentImpacts`           | `components` (array of component selectors)   | `ComponentImpactOptions`       | [Components](components.md#listcomponentimpacts)                            |
| `listPackages`                   |                                              | `PageOptions`                  | [Packages](packages.md#listpackages-and-listworkspacepackages)             |
| `listPackageEntrypoints`         | `name`, `version`                            | `PageOptions`                  | [Packages](packages.md#listpackageentrypoints)                             |
| `listPackageEntrypointExports`   | `name`, `version`, `subpath`                 | `PageOptions`                  | [Packages](packages.md#listpackageentrypointexports)                       |
| `listPackageDependents`          | `name`, `version`                            | `PageOptions`                  | [Packages](packages.md#listpackagedependents)                              |
| `listPackageImportDependents`    | `name`, `version`, `subpath`, `imported`     | `PageOptions`                  | [Packages](packages.md#listpackageimportdependents)                        |
| `listUsedPackageEntrypoints`     | `name`, `version`                            | `PageOptions`                  | [Packages](packages.md#listusedpackageentrypoints)                         |
| `listUsedPackageExports`         | `name`, `version`                            | `UsedPackageExportsOptions`    | [Packages](packages.md#listusedpackageexports)                             |
| `listPackageExportDependents`    | `name`, `version`, `subpath`, `imported`     | `PageOptions`                  | [Packages](packages.md#listpackageexportdependents)                        |
| `listPackageExportImpact`        | `name`, `version`, `subpath`, `imported`     | `PackageExportImpactOptions`   | [Packages](packages.md#listpackageexportimpact)                            |

Every options type has `page` and `pageSize`. The others add:

| Options                     | Adds                                                     |
| :-------------------------- | :------------------------------------------------------- |
| `DependencyOptions`         | `maxDepth`, the deepest `degree` to include              |
| `ComponentImpactOptions`    | `package`, `prop`, and `value`, see [Components](components.md#listcomponentimpact) |
| `ComponentExportCandidateOptions` | `package` or `workspace`, see [Components](components.md#listcomponentexportcandidates) |
| `PackageExportImpactOptions` | `prop` and `strict`, see [Packages](packages.md#listpackageexportimpact) |
| `UsedPackageExportsOptions` | `subpath`, to list exports of one entrypoint             |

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
const data = await listModuleImports(root, "input.ts", {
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

A missing or mistyped required argument throws synchronously, for example
``Failed to convert JavaScript value `Undefined` into rust type `String` ``.
Other invalid inputs and failed lookups reject the promise with an `Error`.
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
