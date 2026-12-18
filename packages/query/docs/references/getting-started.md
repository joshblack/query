# Getting started

**Use when:** installing `@joshblack/query` and running a first query against
a project.

## 1. Install the package

```sh
npm install @joshblack/query
```

npm installs the prebuilt binary for your platform through an optional
dependency:

| Platform              | Package                             |
| :-------------------- | :---------------------------------- |
| macOS (Apple silicon) | `@joshblack/query-darwin-arm64`     |
| Linux arm64 (glibc)   | `@joshblack/query-linux-arm64-gnu`  |
| Linux x64 (glibc)     | `@joshblack/query-linux-x64-gnu`    |
| Windows arm64         | `@joshblack/query-win32-arm64-msvc` |
| Windows x64           | `@joshblack/query-win32-x64-msvc`   |

Other platforms, including macOS on Intel and Linux with musl, are not
supported. Do not install a platform package directly; install
`@joshblack/query` and let npm pick one.

If loading fails, the error names the platform package it expected:

- `does not support this platform`: there is no binary for this OS and CPU.
- `could not load its platform package`: optional dependencies were skipped.
  Reinstall with them, for example `npm install --include=optional`.

## 2. Import it

The package is CommonJS with named exports: one async function per query, plus
`nodeParents`. See [Queries](queries.md#functions) for the full list.

```ts
// ESM
import { listWorkspaces, nodeParents } from "@joshblack/query";
```

```js
// CommonJS
const { listWorkspaces, nodeParents } = require("@joshblack/query");
```

Types come from `index.d.ts`. Option and result types such as `ProjectPageOptions`,
`WorkspacePage`, and `Workspace` are exported as types:

```ts
import type { Workspace } from "@joshblack/query";
```

## 3. Run a first query

Pass an object with `root`, the directory with the root `package.json`. A
relative root resolves against `process.cwd()`.

```ts
import { listWorkspaceModules, listWorkspaces } from "@joshblack/query";

const data = await listWorkspaces({
  root: "/path/to/project",
});
```

For a monorepo with a few packages, `data` looks like this:

```json
{
  "rows": [
    {
      "id": "w_q4qBWj1zWtM",
      "path": ".",
      "name": "root"
    },
    {
      "id": "w_61D7T4YOmFU",
      "path": "packages/t1",
      "name": "t1"
    },
    {
      "id": "w_Dl-5MxvqWPU",
      "path": "packages/t1/examples/nested",
      "name": "nested"
    },
    {
      "id": "w_BkZ6ll0NAgc",
      "path": "packages/t2",
      "name": "t2"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 4,
  "diagnostics": []
}
```

`diagnostics` is an empty array here. Component queries use it to report
modules they had to skip.

## 4. Chain a second query

Feed an ID from one result into the next query. IDs select exactly one item,
so they are the safest way to chain queries.

```ts
const workspace = data.rows.find((row) => {
  return row.path === "packages/t1";
});
if (!workspace) {
  throw new Error("Expected the packages/t1 workspace");
}

const modules = await listWorkspaceModules({
  root: "/path/to/project",
  workspace: workspace.id,
});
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
  "pageSize": 2,
  "diagnostics": []
}
```

See [Queries](queries.md) for the arguments and result shape of each function.

## Next steps

- [Overview](overview.md) of workspaces, modules, components, and packages
- [Queries](queries.md) for every function, its options, and pagination
