# Query fixtures

Add one folder per case with `query.json`, `output.json`, and any inputs
such as `input.ts` or `package.json`.
Keep any supporting modules in the same folder. Put query arguments in
`args`. For an error case, put one or more message fragments in `output.json`,
for example `{"error": ["Cannot resolve", "./missing"]}`. The query must fail
and its error must include every fragment.

Each case folder is the project root. Queries take and return module IDs, not
paths. In fixtures, write a module ID as `@<path>`, where `<path>` is relative
to the case folder. This keeps fixtures independent of the ID format.

Queries return opaque IDs. Each part is an xxHash3-64 written as 11
base64url characters, and IDs inside a workspace start with that
workspace's hash:

| Kind       | Format            | Fixture placeholder    |
| ---------- | ----------------- | ---------------------- |
| Workspace  | `w_<ws>`          | `@packages/a`          |
| Module     | `m_<ws><path>`    | `@packages/a/index.ts` |
| Entrypoint | `e_<ws><subpath>` | `@packages/a#./x`      |

A module's workspace is its nearest workspace, or none. A module in an
installed package uses its package directory instead, such as
`node_modules/@scope/name`, so its ID stays valid in a new project. The
fixture runner translates placeholders into IDs before it runs a query and
compares the result.

List fixtures can use `args.offset` and `args.limit` to select rows after
the query applies its sort order. The default is offset `0` with no limit.
Fixture outputs contain only the selected rows. The CLI wraps list rows
with `totalRows`, `page`, and `pageSize`, and accepts one-based `--page`
and `--per-page` (10 rows by default when paging).

```json
{
  "query": "list_imports",
  "args": {
    "module": "@input.ts"
  }
}
```

```json
[
  {
    "specifier": "./values",
    "source": "@values.ts",
    "imported": "t",
    "importKind": "value",
    "span": {
      "start": { "line": 1, "column": 1 },
      "end": { "line": 1, "column": 29 }
    }
  }
]
```

Use `t` for a single binding, or `t1`, `t2`, `t3`, and so on for multiple
bindings. For `export const t = 1`, `list_exports` returns `t` as a value
export. Results are sorted by binding.
Default exports use `default` as the binding. Named re-exports follow the
referenced declaration to distinguish `type` from `value`.

`list_imports` sorts by specifier, then imported name, before pagination.
Rows with the same specifier and imported name retain source order.
`specifier` is the string as written. `source` is the ID of the resolved
module, or `null` when the specifier does not resolve to a file in the project
(for example, `mod`).
Default imports use `default` as the imported name, namespace imports use
`*`, and aliased imports use the original name. Imports marked `type` have
`"importKind": "type"`; other imports have `"importKind": "value"`.
Side-effect and dynamic imports do not produce rows. Bare specifiers can
resolve through aliases declared in the nearest `tsconfig.json` or through
package entrypoints. An explicit JavaScript file takes precedence over its
TypeScript counterpart.

`list_dependencies` follows static imports and re-exports transitively,
including type-only and side-effect imports. Each in-project JS or TS module
appears once, with its lowest degree (a direct dependency has degree `1`):
`[{ "id": "@forward.ts", "degree": 1 }]`. Unresolved specifiers and the
starting module are excluded.

Set `args.maxDepth` to cap traversal (`0` returns no dependencies). Results
sort by degree, then project-relative module path, before applying
`args.offset` and `args.limit`.
By default, depth and page size are unlimited, and the offset is `0`.

`list_components` starts with exported JSX-producing components and follows
their references to other components in the same file. Unrelated private
components are omitted. Results are sorted by binding. The query recognizes
`memo`, `forwardRef`, and `lazy` imported from `react`, including aliases. It
does not open `lazy` targets or use return type annotations. Anonymous default
components use the binding `default`.

`list_project_components` takes empty `args` and applies the same rules to
each source module in the project, including workspaces. It skips ignored
files and `node_modules`. Rows add a `moduleId` and a literal project-relative
`path`, and sort by path, then binding. Modules with syntax errors are
omitted and reported as diagnostics.

Both component lists return an opaque `id`, written as `@path#binding` in
fixture output. The CLI accepts this ID directly for `component render` and
`component props`, in addition to the module-and-binding selector.

Components, imports, and exports include a `span` with `start` and `end`.
Lines and UTF-16 columns are one-based; the end is exclusive. Component
spans cover their local definitions, import spans cover the import statement,
and export spans point to the declaration, specifier, or expression in the
queried file, not to the target of a re-export.

`render` fixtures use `args.component` with an `@path#binding` placeholder,
such as `@input.tsx#T`.

The expected output lists possible JSX trees in source order. `null` returns
do not add a tree. Child components stay as JSX tags without expanding their
definitions. JSX branches in a child expression appear as sibling trees in
source order. Child expressions without JSX branches and attribute expressions
keep their source text instead of being evaluated. Attributes are ordered,
including spreads.

`props` fixtures use the same `args.component` selector. Output is an object
with `type`, `cast`, and `props`. `props` lists public prop names in
declaration order, with type text, optionality, default expression, `jsdoc`,
and span. Inline object types, aliases, and interfaces supply
declared props, including props the component does not read. Intersections
contribute members in order, and interfaces list inherited members first,
including members from imported interfaces. A member that appears in more than
one intersection part (or more than once in a type, as with method overloads)
keeps its first position, span, and `jsdoc` (or the next one that has it). It
is optional only if every declaration is optional, and its type intersects the
distinct declared types, such as `(1 | 2) & (number | string)`. An interface
member instead replaces an inherited member with the same name. Imports follow
export lists (`export type { Props }`) and named re-exports, including aliases;
a re-export cycle leaves the type's `target` as `null`. React wrappers can
supply a props type argument. Destructuring supplies defaults and names when
there is no type.
Aliases in destructuring do not change public names, and rest bindings do
not add props. Method signatures such as `onClick(): void` are props with the
equivalent function type (`() => void`), and a missing return type is `any`.
A missing type or default is `null`. Optionality is `null`
if there is no declaration or default to establish it. Spans point to the
type member when present, or the destructuring entry otherwise.

`type` is the props type as written, or `null` without one. Nodes have a
`kind`:

- `reference`: a named type with `name`, `origin`, `arguments`, and `target`.
  `origin` is `{ "module" }` for project declarations, `{ "package", "export" }`
  for imports that resolve outside the project (including `node_modules`), or
  `null` for globals and type parameters. A type parameter only shadows names
  inside its own declaration, not in the aliases it expands. `target` is the
  expanded project declaration, or `null` when it is external or missing. Type
  arguments are recorded but do not add props.
- `intersection` and `union`: `types` in source order. Union members do not add
  props.
- `object`: `props` lists names the object or interface declares itself, and
  `extends` lists inherited interfaces.
- `literal` and `unknown`: source `text`.

`cast` is the outermost `as` type on the component, or `null`. When it is a
React component type from `react` (`FC`, `FunctionComponent`, `VFC`,
`ComponentType`, or `ForwardRefExoticComponent`), its first type argument
supplies props. Other casts, including `MemoExoticComponent` (whose argument is
a component type), are only recorded, and props come from the function or
wrapper type argument.

`jsdoc` is `null` without a `/** */` comment on the member. Otherwise it has a
`description`, `deprecated` (`{ "message" }`), `default` from `@default` or
`@defaultValue`, `examples`, `see`, and `tags` with every block tag in source
order. Missing text is `null`. Inline tags such as `{@link}` stay as written.
Line and plain block comments are ignored.

`resolved` lists props computed by the TypeScript checker (tsrs) as consumers
of the component see them, or is `null` when there is no `tsconfig.json` in the
module's directory or its ancestors, the module is not part of that program,
or no props type can be found. Props come from the component binding's type
(for `default`, the type of the anonymous default export):
the parameter of a non-generic call signature (function components and React
types such as `FC`, `memo`, and `forwardRef`), then `P` from React's
`defaultProps?: Partial<P>` when a generic overload such as a polymorphic `as`
signature hides it, then intersection members. Otherwise, they come from the
props type node that `type` describes. `resolved` has the project-relative
`tsconfig` and `props` in checker order,
each with a `name`, the checker's `type` text, `optional`, and an `origin`:
`{ "module", "path" }` for project files, `{ "package" }` for files under
`node_modules` (`@types/*` maps to the package it types), or `null` for
TypeScript's bundled libraries. Unlike `props`, it expands utility and mapped
types such as `Omit` and types from packages such as
`React.ComponentPropsWithoutRef`.

`list_component_dependencies` uses `args.component` and the same `maxDepth`,
`offset`, and `limit` options as `list_dependencies`. Each row includes the
component `id`, its local `binding`, its `moduleId`, and its shortest `degree`
from the starting component. IDs use `@path#binding` in fixtures. Named and
default imports refer to the component's definition, not the import alias.
A namespace member, such as `<UI.Button />`, refers to the selected export.
Only components appear in the results, each once, and the starting component
is excluded. Results sort by degree, then module path and binding, before
pagination.

`list_workspaces` runs from the case root with `"args": {}`. Results are
objects with an `id`, a literal project-relative `path` (`.` for the root),
and a `name` when declared in `package.json`. Rows are ordered by `path`. `@.` denotes
the root workspace when it has a `package.json`. Child workspaces must have
a `package.json` and match the root's `workspaces` patterns in `package.json`
or its `packages` patterns in `pnpm-workspace.yaml`. The pnpm case also
covers an exclusion pattern. A `**` pattern can match a directory symlink,
but discovery does not search inside it, so symlink cycles end.

Workspace-scoped specs use `args.workspace` with an ID from `list_workspaces`.

- `list_workspace_modules` returns `{ id, path }` rows for JS and TS modules,
  ordered by `path`. `path` is relative to the project root, uses `/`
  separators, and is written literally, not as a placeholder. A module
  belongs to its nearest workspace. Manifests and modules owned by other
  workspaces are excluded.
- `list_workspace_dependencies` lists direct manifest declarations, ordered
  by name, then manifest field. Each row has `name`, `kind` (the manifest
  field), `specifier` (the declared range or protocol), and `workspaceId`
  (`null` for external packages). A `link:` specifier resolves relative to
  the declaring workspace, with or without a lockfile.
- `list_workspace_entrypoints` returns `{ id, subpath, moduleId }` rows in
  subpath order. `exports` supplies public subpaths. Conditional targets follow
  the project resolver's conditions and manifest order. Wildcards expand to
  concrete subpaths backed by matching files, including files that ignore
  rules hide, such as build output. Every `*` in a target takes the same
  capture. A symlinked workspace contains the files under its target
  directory. An explicit entrypoint with a
  missing target returns an error. Without `exports`,
  `module` takes precedence over `main` for the root entrypoint (`.`).
  Fixture IDs are `@workspace#subpath`, such as `@.#./feature`.
- `list_workspace_entrypoint_exports` takes `args.entrypoint` and uses the
  `list_exports` output shape for the selected entrypoint's module, including
  named re-exports and their spans. Named re-exports resolve through
  `export *` barrels and through package specifiers. A package specifier
  resolves from `node_modules`, searching up from the importing module, and
  then from a workspace with that package name. An installed link to a
  workspace resolves to the workspace's files, not the `node_modules` path. When a type and a value share
  a name, the row uses the value's kind and span. A namespace is a value when
  it declares runtime bindings, and a type otherwise.

Package specs cover direct external dependencies and public entrypoints:

- `list_packages` takes empty `args` and combines declarations from the root
  and all workspaces. `list_workspace_packages` takes `args.workspace` and
  includes only that workspace's declarations. Both return `{ name, version }`
  rows sorted by name and then version. Identical rows appear once. Versions
  come from the declaring workspace's npm or pnpm lockfile resolution, or from
  the manifest's semver range when no resolution is available. Transitive
  packages and local links (`workspace:` and `link:` specifiers, or lockfile
  links) are not listed.
- `list_package_entrypoints` takes `args.package` and `args.version`, and
  returns `{ subpath, moduleId }` rows in subpath order.
  `list_package_entrypoint_exports` also takes `args.subpath` and returns the
  `list_exports` rows for that entrypoint's module. Set `args.includeSource`
  to `true` to add `sourceText`, the original text at each export's span.
  When the entrypoint resolves to a declaration file, this includes type
  declarations and value signatures. For re-exports, the span points to the
  entrypoint specifier, not the declaration it references.
- `list_package_dependents` takes `args.package` and `args.version`. It lists
  declaring workspaces as `{ kind: "workspace", id }` and project modules
  that import the package as `{ kind: "module", id }`. Root and subpath
  imports both count. Workspace rows come first, then module rows; each group
  is sorted by project-relative path.
- `list_package_import_dependents` also takes `args.subpath` and
  `args.imported`. Module rows identify files that import that binding.
  Component rows (`{ kind: "component", id }`) identify components that
  reference it. Use the exported name, not the local alias. A matching name
  from a different entrypoint does not count. Module rows come first, then
  component rows; each group is sorted by module path, then binding for
  components.

For `list_package_entrypoint_exports`, `args.source` controls how the fixture
gets the package:

| `args.source` | Package location |
| --- | --- |
| Omitted or `{ "kind": "installed" }` | The fixture project's `node_modules`. |
| `{ "kind": "registry" }` | The exact `args.version` from `https://registry.npmjs.org/`. |
| `{ "kind": "registry", "url": "https://registry.example/npm/" }` | The exact version from a custom npm registry. |
| `{ "kind": "tarball", "url": "https://registry.example/pkg/-/pkg-1.0.0.tgz" }` | The npm tarball at the given URL. |

Downloads use HTTP(S) without credentials. The runner checks the package
name and version, extracts into a temporary `node_modules`, and does not
install dependencies or run scripts. Keep committed fixtures offline by
using installed packages or a local test registry.

`query_fixture_specs` checks each request and its matching JSON output,
without running queries or comparing results. Module and component selectors
must point to a fixture file. Workspace selectors must point to a fixture
manifest, and entrypoint selectors must name a public subpath.
`project_workspace_fixtures` and `module_import_export_fixtures` compare
results for project and workspace queries and for module imports and exports,
respectively. `component_render_fixtures` compares component lists and
render trees, and `component_props_fixtures` compares declared props and
defaults. `dependency_fixtures` and `package_fixtures` compare dependency
graphs and package queries.

```sh
cargo nextest run --workspace -E 'binary(query_fixtures)'
```
