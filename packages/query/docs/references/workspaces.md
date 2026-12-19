# Workspaces

**Use when:** listing a project's workspaces, the modules or components a
workspace owns, its manifest dependencies, or its public entrypoints.

The `workspace` field takes a workspace ID, a
project-relative directory (`.` for the root), or a unique `name` from
`package.json`. See [Overview](overview.md#workspaces) for how workspaces are
discovered.

## `listWorkspaces`

Lists every workspace, sorted by `path`.

```ts
const data = await listWorkspaces({
  root,
});
```

For a pnpm workspace with two packages:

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
  "pageSize": 3,
  "diagnostics": []
}
```

`name` is omitted when the manifest does not declare one. The root appears as
`.` only when it has a `package.json`.

## `lookupWorkspace`

Looks up one workspace and resolves with the same shape as a `listWorkspaces` row.

```ts
const data = await lookupWorkspace({
  root,
  workspace: "packages/t1",
});
// { id: "w_61D7T4YOmFU", path: "packages/t1", name: "t1" }
```

Use it to turn a name or path into an ID, or to check that a selector is
valid.

## `listWorkspaceModules`

Lists `{ id, path }` for the JS and TS modules the workspace owns, sorted by
`path`. Modules that belong to a nested workspace are excluded.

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
  "pageSize": 2,
  "diagnostics": []
}
```

## `listWorkspaceComponents`

Lists components defined in the workspace's modules, with the same row shape
as [`listProjectComponents`](components.md#listprojectcomponents-and-listmodulecomponents). Rows sort
by path, then binding. Modules with syntax errors are skipped and reported in
`diagnostics`.

```ts
const data = await listWorkspaceComponents({
  root,
  workspace: "ui",
});
```

## `listWorkspaceDependencies`

Lists the dependencies declared in the workspace's `package.json`, sorted by
name and then manifest field.

```ts
const data = await listWorkspaceDependencies({
  root,
  workspace: "packages/app",
});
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
    },
    {
      "name": "mod",
      "kind": "peerDependencies",
      "specifier": ">=1.0.0",
      "workspaceId": null
    },
    {
      "name": "mod-optional",
      "kind": "optionalDependencies",
      "specifier": "~1.0.0",
      "workspaceId": null
    },
    {
      "name": "mod-test",
      "kind": "devDependencies",
      "specifier": "^2.0.0",
      "workspaceId": null
    }
  ],
  "totalRows": 5,
  "page": 1,
  "pageSize": 5,
  "diagnostics": []
}
```

| Field         | Meaning                                                                                              |
| :------------ | :--------------------------------------------------------------------------------------------------- |
| `kind`        | `dependencies`, `devDependencies`, `optionalDependencies`, or `peerDependencies`                     |
| `specifier`   | The range or protocol as written                                                                     |
| `workspaceId` | The linked workspace for local dependencies (such as `workspace:` or `link:`), or `null` for packages |

For external packages with resolved versions, use
[`listWorkspacePackages`](packages.md#listpackages-and-listworkspacepackages).

## `listWorkspaceEntrypoints`

Lists the workspace's public entrypoints, sorted by subpath.

```json
{
  "rows": [
    {
      "id": "e_q4qBWj1zWtMq4qBWj1zWtM",
      "subpath": ".",
      "moduleId": "m_q4qBWj1zWtMFGFwuzztW8c",
      "modulePath": "src/index.ts"
    },
    {
      "id": "e_q4qBWj1zWtMoSfZyf6vklg",
      "subpath": "./feature",
      "moduleId": "m_q4qBWj1zWtM1x1V1QwEMro",
      "modulePath": "src/feature.ts"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2,
  "diagnostics": []
}
```

- `exports` in `package.json` supplies the subpaths. For conditional targets,
  the first `types`, `import`, `node`, or `default` condition in manifest
  order wins.
- Wildcard subpaths expand to one row per matching file, including files that
  ignore rules hide, such as build output.
- Without `exports`, the root entrypoint (`.`) comes from `module`, then
  `main`.
- An explicit entrypoint whose target file is missing is an error.

## `listWorkspaceEntrypointExports`

Lists the exports of one entrypoint's module. The entrypoint argument is an ID or
`<workspace>#<subpath>`, where `<workspace>` is any workspace selector.

```ts
const data = await listWorkspaceEntrypointExports({
  root,
  entrypoint: ".#./feature",
});
```

```json
{
  "rows": [
    {
      "resolution": "resolved",
      "binding": "t3",
      "exportKind": "value",
      "span": {
        "start": { "line": 1, "column": 10 },
        "end": { "line": 1, "column": 18 }
      },
      "spanPath": "src/feature.ts"
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1,
  "diagnostics": []
}
```

Rows have the same shape and rules as
[`listModuleExports`](modules.md#listmoduleexports), including `unresolved`
rows, full pages, and page-scoped `diagnostics`. Named re-exports resolve
through `export *` barrels and package specifiers to decide whether they are a
`type` or a `value`.

## `listWorkspaceEntrypointExportDependents`

Lists files that import or re-export a binding through a workspace package's
public entrypoint. Pass an entrypoint ID or `<workspace>#<subpath>`, plus the
exported binding name (or `default`).

```ts
const data = await listWorkspaceEntrypointExportDependents({
  root,
  entrypoint: "@fixture/tools#.",
  imported: "limit",
});
```

The initial import or re-export must resolve to the selected workspace
entrypoint and use its public specifier. Relative imports, other public
subpaths, and installed copies of the package are not initial matches. Local
re-exports from a matching file can lead to more consumers.

Results and static analysis limits match
[`listModuleExportDependents`](modules.md#listmoduleexportdependents).
The workspace must have a package name.
