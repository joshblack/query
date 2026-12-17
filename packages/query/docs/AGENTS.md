# @joshblack/query

Use `@joshblack/query` to answer questions about a JavaScript or TypeScript
project from Node.js: which workspaces and modules it has, what a module
imports and exports, which components exist and what props they take, and
where a package is used.

## Choose a task

Read only the references needed for the current task. The overview is context,
not a prerequisite for every operation.

| Task                                                               | Read                                                                                    |
| :----------------------------------------------------------------- | :-------------------------------------------------------------------------------------- |
| Install the package and run a first query                          | [Getting started](references/getting-started.md)                                        |
| Understand the project model: workspaces, modules, and components  | [Overview](references/overview.md)                                                      |
| Build a request, page through results, or filter rows              | [Queries](references/queries.md)                                                        |
| Work with IDs or find the workspace or module that owns one        | [IDs](references/ids.md)                                                                |
| List workspaces, their modules, manifests, or public entrypoints   | [Workspaces](references/workspaces.md)                                                  |
| Read a module's source, imports, exports, or dependency graph      | [Modules](references/modules.md)                                                        |
| List components, read props or render trees, or measure reuse      | [Components](references/components.md)                                                  |
| Find which packages a project uses and where it uses them          | [Packages](references/packages.md)                                                      |
| Interpret an error or a `diagnostics` entry                        | [Queries](references/queries.md#errors-and-diagnostics)                                 |

## Execution rules

- Verify request fields and query names against the installed
  `node_modules/@joshblack/query/index.d.ts` before using an unfamiliar option.
  Unknown fields and query names are rejected, not ignored.
- Results are typed as `unknown`. Read the row shapes in these references and
  check them at runtime instead of casting to an assumed type.
- Treat IDs as opaque. Pass them back to `queryProject` or `nodeParents`; do
  not parse or construct them. Use `modulePath`, `spanPath`, and `path` fields
  for display.
- Prefer IDs from a previous result over paths or names when chaining queries.
  They select exactly one item, while names can be ambiguous.
- Read `totalRows` to decide whether to fetch more pages. `rows.length` only
  covers the current page.
- Check `diagnostics` on component queries. Modules with syntax errors are
  skipped and reported there, so an empty result is not proof of absence.
- `filter` is a case-insensitive substring match. `degree:1` also matches
  `10` and `21`, so confirm exact values in your own code when it matters.
- Package queries take a `version`. Use the `name` and `version` from a
  `packages` or `workspace-packages` row instead of a semver range you wrote.

These docs ship with `@joshblack/query` and describe that package version.
