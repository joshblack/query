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
| macOS (Intel)         | `@joshblack/query-darwin-x64`       |
| Linux arm64 (glibc)   | `@joshblack/query-linux-arm64-gnu`  |
| Linux x64 (glibc)     | `@joshblack/query-linux-x64-gnu`    |
| Windows arm64         | `@joshblack/query-win32-arm64-msvc` |
| Windows x64           | `@joshblack/query-win32-x64-msvc`   |

Other platforms, including Linux with musl, are not supported. Do not install
a platform package directly; install `@joshblack/query` and let npm pick one.

If loading fails, the error names the platform package it expected:

- `does not support this platform`: there is no binary for this OS and CPU.
- `could not load its platform package`: optional dependencies were skipped.
  Reinstall with them, for example `npm install --include=optional`.

## 2. Import it

The package is CommonJS and exports two functions: `queryProject` and
`nodeParents`.

```ts
// ESM
import { nodeParents, queryProject } from "@joshblack/query";
```

```js
// CommonJS
const { queryProject, nodeParents } = require("@joshblack/query");
```

Types come from `index.d.ts`. `QueryRequest`, `QueryName`, and `QueryResult`
are exported as types:

```ts
import type { QueryRequest } from "@joshblack/query";
```

## 3. Run a first query

Pass the project root (the directory with the root `package.json`) and a
request. A relative root resolves against `process.cwd()`.

```ts
import { queryProject } from "@joshblack/query";

const { data, diagnostics } = await queryProject("/path/to/project", {
  query: "workspaces",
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
  "pageSize": 4
}
```

`diagnostics` is an empty array here. Component queries use it to report
modules they had to skip.

## 4. Chain a second query

`data` is typed as `unknown`, so check its shape before reading it. Then feed
an ID from one result into the next request. IDs select exactly one item, so
they are the safest way to chain queries.

```ts
function listRows(data: unknown): Array<Record<string, unknown>> {
  if (typeof data !== "object" || data === null || !("rows" in data) || !Array.isArray(data.rows)) {
    throw new Error("Expected a list result");
  }
  return data.rows;
}

const workspace = listRows(data).find((row) => {
  return row.path === "packages/t1";
});
if (typeof workspace?.id !== "string") {
  throw new Error("Expected a workspace ID");
}

const { data: modules } = await queryProject("/path/to/project", {
  query: "workspace-modules",
  target: workspace.id,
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
  "pageSize": 2
}
```

See [Queries](queries.md) for the result shape of each query.

## Next steps

- [Overview](overview.md) of workspaces, modules, components, and packages
- [Queries](queries.md) for every query name, pagination, and filters
