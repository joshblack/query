# @joshblack/query

Query JavaScript and TypeScript projects from Node.js: workspaces, modules,
imports and exports, components and props, and how packages are used.

## Getting started

Install `@joshblack/query` in your project by running the following command
with [`npm`](https://npmjs.org):

```bash
npm install @joshblack/query
```

The package is a Node-API addon. npm installs a prebuilt binary for your
platform from one of these optional dependencies:

| Platform              | Package                                |
| :-------------------- | :------------------------------------- |
| macOS (Apple silicon) | `@joshblack/query-darwin-arm64`        |
| macOS (Intel)         | `@joshblack/query-darwin-x64`          |
| Linux arm64 (glibc)   | `@joshblack/query-linux-arm64-gnu`     |
| Linux x64 (glibc)     | `@joshblack/query-linux-x64-gnu`       |
| Windows arm64         | `@joshblack/query-win32-arm64-msvc`    |
| Windows x64           | `@joshblack/query-win32-x64-msvc`      |

Other platforms, including Linux with musl, are not supported yet. If you
install with `--omit=optional`, the binary is skipped and `require` throws.

The package does not declare an `engines` range yet. We develop and test it
with Node.js 26.

## Usage

Each query is an async function that opens a project root and resolves with
plain, typed objects.

```ts
import { listModuleImports } from "@joshblack/query";

const data = await listModuleImports("/path/to/project", "input.ts", {
  page: 1,
  pageSize: 1,
});
```

```json
{
  "rows": [
    {
      "specifier": "./a.js",
      "source": "m_q4qBWj1zWtMdICWGy-oDTI",
      "imported": "a",
      "importKind": "value",
      "span": {
        "start": { "line": 2, "column": 1 },
        "end": { "line": 2, "column": 27 }
      },
      "modulePath": "a.ts",
      "spanPath": "input.ts"
    }
  ],
  "totalRows": 4,
  "page": 1,
  "pageSize": 1,
  "diagnostics": []
}
```

The package is CommonJS with named exports, so both
`import { listModuleImports } from "@joshblack/query"` and
`const { listModuleImports } = require("@joshblack/query")` work.

To learn more, check out the [docs](./docs/AGENTS.md):

- [Getting started](./docs/references/getting-started.md)
- [Overview](./docs/references/overview.md) of the project model and IDs
- [Queries](./docs/references/queries.md), including every function and pagination
- [Workspaces](./docs/references/workspaces.md),
  [modules](./docs/references/modules.md),
  [components](./docs/references/components.md), and
  [packages](./docs/references/packages.md)

### Agent instructions

The package includes [agent docs](./docs/AGENTS.md) for its installed version.
To have your agent load them before using `@joshblack/query`, add the following
to your project's `AGENTS.md` (or `.github/copilot-instructions.md`):

```md
## @joshblack/query

When working with @joshblack/query, first read `node_modules/@joshblack/query/docs/AGENTS.md`.
```

The docs update with the package, so the guidance stays aligned with the
version you have installed.

## License

Licensed under the [MIT License](https://github.com/joshblack/query/blob/main/LICENSE).
