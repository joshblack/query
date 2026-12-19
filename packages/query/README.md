# @joshblack/query

Query JavaScript and TypeScript projects from Node.js: workspaces, modules,
imports and exports, components and props, CSS Modules, and how packages are
used.

## Getting started

Install `@joshblack/query` in your project by running the following command
with [`npm`](https://npmjs.org):

```bash
npm install @joshblack/query
```

The package is a Node-API addon. npm installs a prebuilt binary for your
platform as an optional dependency. We publish binaries for macOS (Apple
silicon), Linux with glibc (arm64 and x64), and Windows (arm64 and x64).

Other platforms, including macOS on Intel and Linux with musl, are not
supported yet. If you install with `--omit=optional`, the binary is skipped and
`require` throws.

The package does not declare an `engines` range yet. We develop and test it
with Node.js 26.

## Usage

Pass one object with the project `root`, the query's required inputs, and any
optional fields. Each query is async and resolves with plain, typed objects.

```ts
import { listModuleImports } from "@joshblack/query";

const data = await listModuleImports({
  root: "/path/to/project",
  module: "input.ts",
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
  [packages](./docs/references/packages.md), including dependencies resolved
  from npm, pnpm, and yarn lockfiles
- [Styles](./docs/references/styles.md), including the SCSS that Query reads,
  supported CSS Modules class uses, and how to read possible overrides

### Find what to test after changing components

Use [`listComponentImpacts`](./docs/references/components.md#listcomponentimpacts)
to get direct and downstream consumers of several changed components without
scanning the project for each one.

```ts
import { listComponentImpacts } from "@joshblack/query";

const { pages } = await listComponentImpacts({
  root: "/path/to/project",
  components: ["Button", "Checkbox"],
});
```

### Find what uses an export

Use [`listModuleExportDependents`](./docs/references/modules.md#listmoduleexportdependents)
to find files that import or re-export a binding from a module. Use
[`listWorkspaceEntrypointExportDependents`](./docs/references/workspaces.md#listworkspaceentrypointexportdependents)
to limit the trace to one public entrypoint of a workspace package.

```ts
import { listWorkspaceEntrypointExportDependents } from "@joshblack/query";

const { rows } = await listWorkspaceEntrypointExportDependents({
  root: "/path/to/project",
  entrypoint: "@fixture/tools#.",
  imported: "limit",
});
```

### Find CSS and SCSS rules

List rules in `.css` and `.scss` files by selector, or omit `selector` to list
every rule. Nested rules match by their full selector.

```ts
import { listStyleSelectors } from "@joshblack/query";

const { rows, diagnostics } = await listStyleSelectors({
  root: "/path/to/project",
  selector: "[data-component='Button']",
  contains: true,
});
```

Each row has the selector's declarations, including whether each one is
`!important`. `@keyframes` steps, such as `50%`, are rows too, with the
`@keyframes` rule in `conditions`. `diagnostics` lists the stylesheets and Sass blocks that Query
skipped.

### Trace a CSS Modules selector

Before changing a CSS rule, find which components use its class and which
components render them. Pass the stylesheet path relative to your project root
and the selector as written in the stylesheet.

```ts
import { listStyleImpact } from "@joshblack/query";

const impact = await listStyleImpact({
  root: "/path/to/project",
  stylesheet: "Button.module.css",
  selector: ".root:hover",
  property: "background-color",
});
```

`impact.rows` points to JSX uses and downstream components. A possible override
links both declarations when different classes can set the same property on the
same element. It does not tell you which declaration wins in the browser.

### Find public component exports and trace release impact

Resolve a public name across all installed package versions, or trace one exact
package export with coverage and source-site evidence:

```ts
import { listComponentExportCandidates, listPackageExportImpact } from "@joshblack/query";

const candidates = await listComponentExportCandidates({
  root: "/path/to/project",
  exportedName: "Button",
  package: "@fixture/ui",
});
const impact = await listPackageExportImpact({
  root: "/path/to/project",
  name: "@fixture/ui",
  version: "1.0.0",
  subpath: "./controls",
  imported: "Button",
  strict: true,
});
```

Each `impact.sites` row includes the JSX `attributes` passed at that site, so
you can list the values passed to a prop without parsing files again. Inspect
`impact.coverage` before treating an empty result as complete. See the
[components](./docs/references/components.md#listcomponentexportcandidates)
and [packages](./docs/references/packages.md#listpackageexportimpact)
references for options and result shapes.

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
