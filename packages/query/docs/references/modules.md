# Modules

**Use when:** reading a module's source, imports, or exports, or walking its
static dependency graph.

The `module` field takes a module ID or a
project-relative file path such as `src/index.ts`. Modules are JS and TS files
(`.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`). To list
components in a module, see
[`listModuleComponents`](components.md#listprojectcomponents-and-listmodulecomponents).

## `moduleSource`

Resolves with the module's path and full text.

```ts
const data = await moduleSource({
  root,
  module: "input.ts",
});
```

```json
{
  "path": "input.ts",
  "source": "export function t1() {}\nexport class t2 {}\n..."
}
```

## `listModuleImports`

Lists one row per imported binding, sorted by specifier and then imported
name.

```ts
const data = await listModuleImports({
  root,
  module: "values.ts",
});
```

```json
{
  "rows": [
    {
      "specifier": "@fixture/ui/feature",
      "source": "m_A33OgciSKPwQqlAap5iM_0",
      "imported": "t1",
      "importKind": "value",
      "span": {
        "start": { "line": 1, "column": 1 },
        "end": { "line": 1, "column": 41 }
      },
      "modulePath": "node_modules/@fixture/ui/feature.js",
      "spanPath": "values.ts"
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1,
  "diagnostics": []
}
```

| Field        | Meaning                                                                                   |
| :----------- | :---------------------------------------------------------------------------------------- |
| `specifier`  | The import source as written                                                              |
| `source`     | The resolved module ID, or `null` when the specifier does not resolve to a project module |
| `imported`   | The name taken from the source: the original name, `default`, or `*` for a namespace     |
| `importKind` | `type` for `import type` or an inline `type` specifier, otherwise `value`                 |
| `span`       | The whole import declaration                                                              |
| `modulePath` | The resolved module's path. Omitted when `source` is `null`.                              |
| `spanPath`   | The importing module's path                                                               |

Aliases do not change `imported`. For `import { t1 as t3 } from "mod"`,
`imported` is `t1`. Side-effect imports (`import "./setup"`) and re-exports
produce no rows here. Use [`listModuleDependencies`](#listmoduledependencies) to
include them. Neither query follows dynamic `import()` calls.

Resolution follows relative paths (with extension and `index` lookups), path
aliases from the nearest `tsconfig.json`, packages in `node_modules`, and
workspaces by package name. A package resolved from `node_modules` still gets
a module ID, and you can pass it to other module queries. An installed link to
a workspace resolves to the workspace's own files, not the `node_modules`
path.

## `listModuleExports`

Lists the module's own named and default exports, sorted by binding.

```ts
const data = await listModuleExports({
  root,
  module: "input.ts",
  page: 1,
  pageSize: 1,
});
```

For a module with six exports, the first page is:

```json
{
  "rows": [
    {
      "resolution": "resolved",
      "binding": "t1",
      "exportKind": "value",
      "span": {
        "start": { "line": 1, "column": 8 },
        "end": { "line": 1, "column": 24 }
      },
      "spanPath": "input.ts"
    }
  ],
  "totalRows": 6,
  "page": 1,
  "pageSize": 1,
  "diagnostics": []
}
```

Each row is an `Export`, discriminated by `resolution`:

- `"resolved"` rows have `binding`, `exportKind`, `span`, and `spanPath`.
- `"unresolved"` rows are exports whose origin can't be resolved, such as a
  re-export from a file that can't be resolved or parsed, a re-export of a name
  the target module does not declare, or a type-only or namespace
  (`export * as ns`) re-export from a file that can't be resolved. They have
  `binding`, `reason`, `span`, and `spanPath`, but no `exportKind`.

```ts
for (const row of data.rows) {
  if (row.resolution === "unresolved") {
    console.warn(`${row.binding}: ${row.reason}`);
  }
}
```

Only the requested page is resolved, so `totalRows` counts every export and
every page is full. Each unresolved row on the page is also reported in
`diagnostics`, so code that checks `diagnostics` across queries still sees the
problem; use the row's `reason` when you handle rows.

- `binding` is the exported name, or `default`.
- `exportKind` is `type` for types and interfaces, and `value` for functions,
  classes, enums, and variables. A type and a value with the same name are
  listed once as a `value`.
- `export * from "./x"` is not listed as the module's own export. Named
  re-exports (`export { a } from "./x"`) and `export * as ns from "./x"` are.
- `span` covers the declaration or specifier.

## `listModuleExportDependents`

Lists files that statically import or re-export a binding from a module, directly
or through local re-exports. Pass the exported name (not the consumer's alias),
or `default`. Named type imports and static namespace member reads count,
including destructuring (`const { format } = ns`) and reads through namespace
re-exports. A star re-export does not forward an ambiguous name.
Side-effect imports, dynamic imports, and computed namespace access do not count.

```ts
const data = await listModuleExportDependents({
  root,
  module: "packages/lib/source.ts",
  imported: "format",
});
```

Each row contains the consuming module's `id` and project-relative `path`.
Rows are unique and sorted by path. The query skips files outside project
discovery. Check `diagnostics` for files skipped because of syntax errors. An
unknown binding is an error.

To trace uses through one public package specifier rather than every import of
the module, use
[`listWorkspaceEntrypointExportDependents`](workspaces.md#listworkspaceentrypointexportdependents).

## `listModuleDependencies`

Lists every module that the target reaches through static imports and
re-exports, sorted by `degree` and then path.

```ts
const data = await listModuleDependencies({
  root,
  module: "input.ts",
});
```

```json
{
  "rows": [
    {
      "id": "m_AAAAAAAAAAAcn33wpZ9B-Q",
      "degree": 1,
      "modulePath": "forward.ts"
    },
    {
      "id": "m_AAAAAAAAAAARiZMcJJ-c1E",
      "degree": 2,
      "modulePath": "values.ts"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2,
  "diagnostics": []
}
```

- A direct dependency has `degree` `1`. Each module appears once, at its
  shortest distance.
- Type-only imports, side-effect imports, `export ... from`, and `export *`
  all count. Dynamic `import()` does not.
- Unresolved specifiers and the target module itself are left out.
- `maxDepth` caps the traversal. With `maxDepth: 1` the example above returns
  only `forward.ts`, and `maxDepth: 0` returns no rows.
