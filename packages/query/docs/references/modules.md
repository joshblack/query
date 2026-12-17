# Modules

**Use when:** reading a module's source, imports, or exports, or walking its
static dependency graph.

Module queries take a module selector in `target`: a module ID or a
project-relative file path such as `src/index.ts`. Modules are JS and TS files
(`.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, `.cts`). To list
components in a module, see
[`module-components`](components.md#components-and-module-components).

## `module-source`

Resolves with the module's path and full text.

```ts
const { data } = await queryProject(root, {
  query: "module-source",
  target: "input.ts",
});
```

```json
{
  "path": "input.ts",
  "source": "export function t1() {}\nexport class t2 {}\n..."
}
```

## `module-imports`

Lists one row per imported binding, sorted by specifier and then imported
name.

```ts
const { data } = await queryProject(root, {
  query: "module-imports",
  target: "values.ts",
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
  "pageSize": 1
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
produce no rows here. Use [`module-dependencies`](#module-dependencies) to
include them. Neither query follows dynamic `import()` calls.

Resolution follows relative paths (with extension and `index` lookups), path
aliases from the nearest `tsconfig.json`, packages in `node_modules`, and
workspaces by package name. A package resolved from `node_modules` still gets
a module ID, and you can pass it to other module queries. An installed link to
a workspace resolves to the workspace's own files, not the `node_modules`
path.

## `module-exports`

Lists the module's own named and default exports, sorted by binding.

```ts
const { data } = await queryProject(root, {
  query: "module-exports",
  target: "input.ts",
  filter: "binding:t1",
});
```

```json
{
  "rows": [
    {
      "binding": "t1",
      "exportKind": "value",
      "span": {
        "start": { "line": 1, "column": 8 },
        "end": { "line": 1, "column": 24 }
      },
      "spanPath": "input.ts"
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

- `binding` is the exported name, or `default`.
- `exportKind` is `type` for types and interfaces, and `value` for functions,
  classes, enums, and variables. A type and a value with the same name are
  listed once as a `value`.
- `export * from "./x"` is not listed as the module's own export. Named
  re-exports (`export { a } from "./x"`) and `export * as ns from "./x"` are.
- `span` covers the declaration or specifier.

## `module-dependencies`

Lists every module that the target reaches through static imports and
re-exports, sorted by `degree` and then path.

```ts
const { data } = await queryProject(root, {
  query: "module-dependencies",
  target: "input.ts",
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
  "pageSize": 2
}
```

- A direct dependency has `degree` `1`. Each module appears once, at its
  shortest distance.
- Type-only imports, side-effect imports, `export ... from`, and `export *`
  all count. Dynamic `import()` does not.
- Unresolved specifiers and the target module itself are left out.
- `maxDepth` caps the traversal. With `maxDepth: 1` the example above returns
  only `forward.ts`, and `maxDepth: 0` returns no rows.
