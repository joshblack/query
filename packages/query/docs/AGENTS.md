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
| Choose a function, pass options, or page through results          | [Queries](references/queries.md)                                                        |
| Work with IDs or find the workspace or module that owns one        | [IDs](references/ids.md)                                                                |
| List workspaces, their modules, manifests, or public entrypoints   | [Workspaces](references/workspaces.md)                                                  |
| Read a module's source, imports, exports, or dependency graph      | [Modules](references/modules.md)                                                        |
| Find files that use an export from a module or workspace package | [Module exports](references/modules.md#listmoduleexportdependents), [Workspace entrypoints](references/workspaces.md#listworkspaceentrypointexportdependents) |
| Find public component exports, list components, read props or render trees, or measure reuse | [Components](references/components.md)                                    |
| Find what to test after changing several components                | [Component impact](references/components.md#listcomponentimpacts)                      |
| Find CSS selectors, trace CSS Modules class use, or find possible `className` and `style` overrides | [Styles](references/styles.md)                    |
| Find package versions and exports, or trace exact export impact    | [Packages](references/packages.md)                                                      |
| List every import and JSX site of a set of packages in one call    | [Package usage](references/packages.md#listpackageusage)                                |
| Interpret an error or a `diagnostics` entry                        | [Queries](references/queries.md#errors-and-diagnostics)                                 |

## Execution rules

- Pass one object to every function. Include `root` and the required fields
  for project queries, or only `id` for `nodeParents`. Put optional fields in
  the same object.
- Verify function names and fields against the installed
  `node_modules/@joshblack/query/index.d.ts` before using an unfamiliar one.
  Unknown option fields are ignored, not rejected.
- Results are typed in `index.d.ts`. Use those types instead of declaring your
  own row shapes.
- Treat IDs as opaque. Pass them back to the query functions or `nodeParents`; do
  not parse or construct them. Use `modulePath`, `spanPath`, and `path` fields
  for display.
- Prefer IDs from a previous result over paths or names when chaining queries.
  They select exactly one item, while names can be ambiguous.
- Read `totalRows` to decide whether to fetch more pages. `rows.length` only
  covers the current page.
- Check `diagnostics` on component queries. Modules with syntax errors are
  skipped and reported there, so an empty result is not proof of absence.
- The package does not filter rows. Fetch all rows (omit `page`), filter them
  in your code, and then page through the result yourself.
- Package queries take a `version`. Use the `name` and `version` from a
  `listPackages` or `listWorkspacePackages` row instead of a semver range you wrote.

These docs ship with `@joshblack/query` and describe that package version.
