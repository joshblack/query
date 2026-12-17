# Queries

**Use when:** building a `queryProject` request, reading its result, paging
through rows, or filtering them.

## API

```ts
function queryProject(root: string, request: QueryRequest): Promise<QueryResult>;

interface QueryRequest {
  query: QueryName;
  target?: string;
  package?: string;
  version?: string;
  subpath?: string;
  imported?: string;
  prop?: string;
  page?: number;
  pageSize?: number;
  maxDepth?: number;
  filter?: string;
}

interface QueryResult {
  data: unknown;
  diagnostics: ReadonlyArray<string>;
}
```

- `root` is the project directory. A relative path resolves against
  `process.cwd()`.
- The request is validated before the query runs. An unknown `query` or an
  unknown field rejects the promise. Known fields that a query does not use
  are ignored.
- Each call opens the project from scratch, so results always reflect the
  files on disk at the time of the call.

## Query names

`target` accepts different selectors depending on the query:

| Selector   | Accepts                                                                                           |
| :--------- | :------------------------------------------------------------------------------------------------ |
| Workspace  | A workspace ID, a project-relative directory (`packages/ui`, `.` for the root), or a unique name   |
| Module     | A module ID or a project-relative file path (`src/index.ts`)                                      |
| Component  | A component ID, or `<module>#<binding>` where `<module>` is a module selector (`src/a.tsx#Button`) |
| Entrypoint | An entrypoint ID, or `<workspace>#<subpath>` (`packages/ui#./button`, `.#.`)                     |

Workspace IDs and paths take precedence over names, and an ambiguous name is
an error.

| Query                          | Required                                    | Optional   | Reference                                                        |
| :----------------------------- | :------------------------------------------ | :--------- | :--------------------------------------------------------------- |
| `workspaces`                   |                                             |            | [Workspaces](workspaces.md#workspaces)                           |
| `workspace`                    | `target` (workspace)                        |            | [Workspaces](workspaces.md#workspace)                            |
| `workspace-modules`            | `target` (workspace)                        |            | [Workspaces](workspaces.md#workspace-modules)                    |
| `workspace-components`         | `target` (workspace)                        |            | [Workspaces](workspaces.md#workspace-components)                 |
| `workspace-dependencies`       | `target` (workspace)                        |            | [Workspaces](workspaces.md#workspace-dependencies)               |
| `workspace-packages`           | `target` (workspace)                        |            | [Packages](packages.md#packages-and-workspace-packages)          |
| `workspace-entrypoints`        | `target` (workspace)                        |            | [Workspaces](workspaces.md#workspace-entrypoints)                |
| `workspace-entrypoint-exports` | `target` (entrypoint)                       |            | [Workspaces](workspaces.md#workspace-entrypoint-exports)         |
| `module-source`                | `target` (module)                           |            | [Modules](modules.md#module-source)                              |
| `module-imports`               | `target` (module)                           |            | [Modules](modules.md#module-imports)                             |
| `module-exports`               | `target` (module)                           |            | [Modules](modules.md#module-exports)                             |
| `module-dependencies`          | `target` (module)                           | `maxDepth` | [Modules](modules.md#module-dependencies)                        |
| `module-components`            | `target` (module)                           |            | [Components](components.md#components-and-module-components)     |
| `components`                   |                                             |            | [Components](components.md#components-and-module-components)     |
| `component-props`              | `target` (component)                        |            | [Components](components.md#component-props)                      |
| `component-render`             | `target` (component)                        |            | [Components](components.md#component-render)                     |
| `component-dependencies`       | `target` (component)                        | `maxDepth` | [Components](components.md#component-dependencies)               |
| `component-reuse`              |                                             |            | [Components](components.md#component-reuse)                      |
| `component-impact`             | `target` (component ID, `<path>#<binding>`, or name) | `package`, `prop` | [Components](components.md#component-impact)              |
| `packages`                     |                                             |            | [Packages](packages.md#packages-and-workspace-packages)          |
| `package-entrypoints`          | `package`, `version`                        |            | [Packages](packages.md#package-entrypoints)                      |
| `package-entrypoint-exports`   | `package`, `version`, `subpath`             |            | [Packages](packages.md#package-entrypoint-exports)               |
| `package-dependents`           | `package`, `version`                        |            | [Packages](packages.md#package-dependents)                       |
| `package-import-dependents`    | `package`, `version`, `subpath`, `imported` |            | [Packages](packages.md#package-import-dependents)                |
| `used-package-entrypoints`     | `package`, `version`                        |            | [Packages](packages.md#used-package-entrypoints)                 |
| `used-package-exports`         | `package`, `version`                        | `subpath`  | [Packages](packages.md#used-package-exports)                     |
| `package-export-dependents`    | `package`, `version`, `subpath`, `imported` |            | [Packages](packages.md#package-export-dependents)                |

Every list query also accepts `page`, `pageSize`, and `filter`.

## Results

`data` has one of two shapes.

List queries resolve with rows and paging info:

```json
{
  "rows": [],
  "totalRows": 0,
  "page": 1,
  "pageSize": 0
}
```

`workspace`, `module-source`, `component-props`, and `component-render`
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
const { data } = await queryProject(root, {
  query: "module-imports",
  target: "input.ts",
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
  "pageSize": 2
}
```

- `page` is one-based. `pageSize` defaults to `10` when `page` is set.
- `pageSize` without `page` is an error, and so is `0` for either one.
- A page past the end returns no rows; `totalRows` still has the full count.
- Each list has a stable sort order, documented with each query, and pages
  slice that order.

## Filters

`filter` keeps rows that match every term. It runs before paging, so
`totalRows` counts matching rows.

```ts
const { data } = await queryProject(root, {
  query: "module-imports",
  target: "input.ts",
  filter: 'import-kind:value specifier:"fixture-package"',
});
```

- Separate terms with whitespace. Every term must match (AND).
- `column:value` checks one field. A bare `value` checks every field.
- Matching is a case-insensitive substring match. Numbers, booleans, objects,
  and arrays match against their JSON text, and `null` never matches.
- Column names ignore case and punctuation, so `import-kind`, `import_kind`,
  and `importKind` all select `importKind`.
- `path:` and `module:` check both `path` and `modulePath`. `spanPath` is never
  checked.
- Wrap text in double quotes to keep spaces or a literal `:`
  (`"node:fs"`). Inside quotes, `\"` and `\\` are escapes.
- `component-props` filters `props` and `resolved.props` separately. Other
  single-value queries ignore `filter`, but its syntax is still checked.
- `component-props` matches flattened columns, not the nested `jsdoc` and
  `origin` objects. For `props`, use `description`, `deprecated`,
  `docDefault`, `examples`, `see`, and `tags` (so `jsdoc:deprecated` never
  matches, but `deprecated:` does). For `resolved.props`, the origin is
  `moduleId` and `modulePath` for project types, or `package` for package
  types (`TypeScript` when the prop has no origin).

Because matching is by substring, `degree:1` also matches `10`. Check exact
values in your code when that matters.

## Errors and diagnostics

Invalid requests and failed lookups reject the promise with an `Error`. The
message explains what went wrong, for example:

| Message                                     | Cause                                                       |
| :------------------------------------------ | :---------------------------------------------------------- |
| ``unknown variant `x`, expected one of ...`` | `query` is not a known query name                           |
| ``unknown field `x`, expected one of ...``   | The request has a field that `QueryRequest` does not define |
| `missing target`                            | The query needs `target`                                    |
| `missing package`, `missing version`        | A package query is missing `package` or `version`           |
| `missing subpath`, `missing imported name`  | The query needs `subpath` or `imported`                     |
| `expected module#binding`                   | A component `target` is not an ID or `<module>#<binding>`   |
| `resolve x: No such file or directory ...`  | A module `target` is not an ID and no file has that path    |
| `page must be positive`                     | `page` is `0`                                               |
| `pageSize must be positive`                 | `pageSize` is `0`                                           |
| `pageSize requires page`                    | `pageSize` was set without `page`                           |
| `unknown workspace "x"`                     | No workspace matches the selector                           |
| `ambiguous workspace name "x": ...`         | More than one workspace has that name; use a path or ID     |
| `unknown component "x"`                     | The module has no component with that binding               |
| `package x@1.0.0 is not installed`          | No installed copy of the package has that exact version     |
| `Close the quote in the filter.`            | `filter` has an unmatched `"`                               |
| `Enter a value after x:.`                   | `filter` has a column with no value                         |

`diagnostics` does not fail the query. `components`, `workspace-components`,
`component-reuse`, and `component-impact` skip modules with syntax errors and
add a message for each one. Treat a non-empty `diagnostics` as a sign that
results may be incomplete.
