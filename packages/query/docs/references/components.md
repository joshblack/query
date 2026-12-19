# Components

**Use when:** listing React components, reading a component's props or JSX,
or finding which components render or depend on another component.

The `component` field takes a component ID or
`<module>#<binding>` where `<module>` is a module ID or path
(`src/button.tsx#Button`). `listComponentImpact` is different: it accepts a
component ID, `<path>#<binding>`, or a bare binding name, but not
`<module ID>#<binding>`.

## What counts as a component

- An exported function or value that returns JSX, plus the components it
  references in the same file. Private components that nothing exported
  references are left out.
- Function declarations, arrow functions, and function expressions all count.
- `memo`, `forwardRef`, and `lazy` imported from `react` are recognized,
  including aliased imports. `lazy` targets are not opened.
- An anonymous default export uses the binding `default`.
- Return type annotations are not used.

## `listProjectComponents` and `listModuleComponents`

`listProjectComponents` lists components across every module in the project (including
workspaces, excluding ignored files and `node_modules`). Rows sort by `path`,
then `binding`.

```ts
const { rows, diagnostics } = await listProjectComponents({
  root,
});
```

```json
{
  "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
  "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
  "path": "direct.tsx",
  "binding": "A",
  "span": {
    "start": { "line": 4, "column": 8 },
    "end": { "line": 11, "column": 2 }
  },
  "spanPath": "direct.tsx"
}
```

`span` covers the local definition. Modules with syntax errors are skipped
and reported in `diagnostics`.

`listModuleComponents` takes a module selector and lists the same components for
one module, sorted by `binding`. Its rows have `id`, `binding`, `span`,
`modulePath`, and `spanPath`.

`listWorkspaceComponents` lists components for one workspace. See
[Workspaces](workspaces.md#listworkspacecomponents).

## `componentProps`

Resolves with the component's declared props, its props type, and (when a
`tsconfig.json` applies) the props as the TypeScript checker sees them.

```ts
const data = await componentProps({
  root,
  component: "input.tsx#T",
});
```

For this component:

```tsx
// base.ts
export interface BaseProps {
  id: string;
  label: string;
  hidden?: boolean;
}

// input.tsx
import type { BaseProps } from "./base";

type Size = "small" | "large";

type Props = Omit<BaseProps, "hidden"> & {
  size?: Size;
};

export const T = ({ label }: Props) => {
  return <span>{label}</span>;
};
```

The result is (`type` trimmed):

```json
{
  "type": {
    "kind": "reference",
    "name": "Props",
    "origin": { "module": "m_AAAAAAAAAAAcpV9xO84ryo" },
    "arguments": [],
    "target": { "kind": "intersection", "types": ["..."] }
  },
  "cast": null,
  "props": [
    {
      "name": "size",
      "type": "Size",
      "optional": true,
      "default": null,
      "jsdoc": null,
      "span": {
        "start": { "line": 6, "column": 3 },
        "end": { "line": 6, "column": 15 }
      },
      "spanPath": "input.tsx"
    }
  ],
  "resolved": {
    "tsconfig": "tsconfig.json",
    "props": [
      {
        "name": "id",
        "type": "string",
        "optional": false,
        "origin": { "module": "m_AAAAAAAAAAAW7B0P0Nj-vk", "path": "base.ts" }
      },
      {
        "name": "label",
        "type": "string",
        "optional": false,
        "origin": { "module": "m_AAAAAAAAAAAW7B0P0Nj-vk", "path": "base.ts" }
      },
      {
        "name": "size",
        "type": "Size | undefined",
        "optional": true,
        "origin": { "module": "m_AAAAAAAAAAAcpV9xO84ryo", "path": "input.tsx" }
      }
    ]
  }
}
```

`props` comes from source and only includes `size`, since `Omit<...>` is not
expanded. `resolved` comes from the checker and expands it. Prefer `resolved`
when it is not `null`, and use `props` for defaults, JSDoc, and spans.

### `props`

Public props in declaration order.

- Inline object types, type aliases, and interfaces supply props, including
  props the component never reads. Intersections add members in order, and
  interfaces list inherited members first (including imported interfaces).
  Union members do not add props.
- A prop declared more than once (in several intersection parts, or as
  method overloads) keeps its first position, span, and `jsdoc`. It is
  optional only if every declaration is optional, and its `type` joins the
  distinct declared types with `&`, such as `(1 | 2) & (number | string)`. An
  interface member replaces an inherited member with the same name.
- Method signatures such as `onClick(): void` become props with the
  equivalent function type (`() => void`). A missing return type is `any`.
- Imported props types follow export lists (`export type { Props }`) and
  named re-exports, including aliases.
- A props type argument on a React wrapper (`forwardRef<Ref, Props>`) can
  supply props.
- Without a type, destructuring supplies names and defaults. Aliases in
  destructuring keep the public name, and rest bindings add nothing.

| Field      | Meaning                                                                               |
| :--------- | :------------------------------------------------------------------------------------ |
| `name`     | The public prop name                                                                  |
| `type`     | The type text as written, or `null`                                                   |
| `optional` | `true` or `false`, or `null` when no declaration or default establishes it            |
| `default`  | The destructuring default as source text, or `null`                                   |
| `jsdoc`    | Parsed `/** */` comment on the member, or `null`                                      |
| `span`     | The type member, or the destructuring entry when there is no type member              |

`jsdoc` has this shape. Line comments and `/* */` comments are ignored, and
inline tags such as `{@link}` stay as written.

```json
{
  "description": "The size of the button.\n\nUse `small` in dense layouts.",
  "deprecated": null,
  "default": "'medium'",
  "examples": [],
  "see": [],
  "tags": [
    {
      "tag": "default",
      "text": "'medium'"
    }
  ]
}
```

`deprecated` is `{ "message": string | null }` when `@deprecated` is present.
`default` comes from `@default` or `@defaultValue`. `tags` lists every block
tag in source order, with `text: null` when the tag has no text.

### `type`

The props type as written, or `null` without one. Each node has a `kind`:

| `kind`         | Fields                                       | Notes                                                                                                                        |
| :------------- | :------------------------------------------- | :--------------------------------------------------------------------------------------------------------------------------- |
| `reference`    | `name`, `origin`, `arguments`, `target`      | `origin` is `{ module }`, `{ package, export }`, or `null` for globals. `target` is the expanded project declaration or `null`. |
| `intersection` | `types`                                      | Members in source order                                                                                                      |
| `union`        | `types`                                      | Members in source order                                                                                                      |
| `object`       | `props`, `extends`                           | Names the object or interface declares itself, and the interfaces it extends                                                |
| `literal`      | `text`                                       | Source text                                                                                                                  |
| `unknown`      | `text`                                       | Source text for anything else                                                                                                |

### `cast`

The outermost `as` type on the component, or `null`. When it is a React
component type from `react` (`FC`, `FunctionComponent`, `VFC`,
`ComponentType`, `ForwardRefExoticComponent`, or `MemoExoticComponent`), its
first type argument supplies props. Other casts are only recorded.

### `resolved`

`null` when no `tsconfig.json` is found in the module's directory or its
parents, the module is not part of that program, or no props type is found.
Otherwise it has the project-relative `tsconfig` path and `props` in checker
order:

| Field      | Meaning                                                                                                         |
| :--------- | :-------------------------------------------------------------------------------------------------------------- |
| `name`     | The prop name                                                                                                   |
| `type`     | The checker's type text                                                                                         |
| `optional` | Whether the prop is optional                                                                                    |
| `origin`   | `{ module, path }` for project files, `{ package }` for `node_modules` (`@types/*` maps to its package), or `null` for TypeScript's bundled libraries |

`resolved` expands utility and mapped types (`Omit`, `Pick`) and types from
packages, such as `React.ComponentPropsWithoutRef<"button">`.

## `componentRender`

Resolves with the JSX trees the component can return, in source order.

```tsx
export function T1(props: { hidden: boolean }) {
  return <section aria-label="Example" {...props} hidden={false}><T2 />Text</section>;
}
```

```json
[
  {
    "kind": "element",
    "tag": "section",
    "attributes": [
      {
        "name": "aria-label",
        "value": "Example"
      },
      {
        "spread": "props"
      },
      {
        "name": "hidden",
        "value": {
          "expression": "false",
          "literal": {
            "kind": "boolean",
            "value": false
          }
        }
      }
    ],
    "children": [
      {
        "kind": "element",
        "tag": "T2",
        "attributes": [],
        "children": []
      },
      {
        "kind": "text",
        "value": "Text"
      }
    ]
  }
]
```

| Node         | Fields                         |
| :----------- | :----------------------------- |
| `element`    | `tag`, `attributes`, `children` |
| `fragment`   | `children`                     |
| `text`       | `value`                        |
| `expression` | `value` (source text)          |

- Each JSX return adds a tree. `null` returns add nothing.
- JSX branches inside a child expression (such as `{open ? <A /> : <B />}`)
  appear as sibling children. Other child expressions keep their source text.
- Text keeps its whitespace as written, including line breaks between tags.
- Child components stay as tags. Their definitions are not expanded.
- Attributes keep source order. A value is a string, `true` for a bare
  attribute, or `{ expression }` with source text. Spreads are `{ spread }`.
- An expression that is a string, number, or boolean literal also has
  `literal: { kind, value }`, where `kind` is `string`, `number`, or
  `boolean`. For example, `size={'small'}`, `count={-1}`, `block={false}`,
  and `label={`Save`}` have literals. Parentheses and TypeScript
  assertions such as `'small' as const` are ignored. Other expressions,
  including template literals with `${}`, have no `literal`. Neither do
  non-finite numbers, such as `{1e309}`.

## `listComponentDependencies`

Lists project components that the target references, directly or
transitively, sorted by `degree`, then path and binding.

This is a reference graph, not a render graph. Any reference to a component
counts, not only a JSX tag, so `<Suspense fallback={Spinner} />` makes
`Spinner` a dependency. [`listComponentReuse`](#listcomponentreuse) and
[`listComponentImpact`](#listcomponentimpact) count JSX render sites instead.

```ts
const data = await listComponentDependencies({
  root,
  component: "indirect.tsx#C",
});
```

```json
{
  "rows": [
    {
      "id": "c_q4qBWj1zWtMnVMG-nLDH4AdNN2bKAkI_M",
      "binding": "B",
      "moduleId": "m_q4qBWj1zWtMnVMG-nLDH4A",
      "degree": 1,
      "modulePath": "indirect.tsx"
    },
    {
      "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
      "binding": "A",
      "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
      "degree": 2,
      "modulePath": "direct.tsx"
    }
  ],
  "totalRows": 2,
  "page": 1,
  "pageSize": 2,
  "diagnostics": []
}
```

- Each component appears once at its shortest `degree`. The target is
  excluded.
- Imported components resolve to their definition, so `binding` is the
  defining name, not the import alias. A namespace member such as
  `<UI.Button />` resolves to the selected export.
- A literal `import()` references the target module's `default` export, so
  `lazy(() => import("./Page"))` and `dynamic(() => import("./Page"))` depend
  on `Page`. `.then((m) => m.Page)`, `.then((m) => ({ default: m.Page }))`,
  and a string after the loader, as in
  `lazyRouteComponent(() => import("./page"), "Page")`, select a named export.
- Values that are not components pass the trace through to the components
  they reference without adding a `degree`. This includes component maps,
  route arrays, `Object.assign(Root, { Item })`, and wrapper calls such as
  `withLayout(Page)`.
- The selector can name a value that is not a component, such as
  `routes/issues.tsx#Route` for `createFileRoute("/")({ component: Issues })`.
- A module ID or path without `#` starts from the module's exports,
  including re-exports and namespace exports, and top-level statements, so
  `registerApp("name", () => App)` depends on `App`.
- `maxDepth` caps the traversal, like
  [`listModuleDependencies`](modules.md#listmoduledependencies).

## `listComponentReuse`

Ranks every rendered component by how many project components render it.

```json
{
  "rows": [
    {
      "binding": "Button",
      "package": "@fixture/ui",
      "consumers": 3,
      "renderSites": 4
    },
    {
      "binding": "A",
      "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
      "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
      "path": "direct.tsx",
      "consumers": 2,
      "renderSites": 2
    }
  ],
  "totalRows": 5,
  "page": 1,
  "pageSize": 5,
  "diagnostics": []
}
```

- `consumers` is the number of distinct project components that render it.
  `renderSites` is the number of JSX sites.
- Project components have `id`, `moduleId`, and `path`.
- Components imported from a declared dependency have `package` instead, set
  to the import source (such as `@fixture/ui` or `@fixture/ui/feature`).
  Re-exports and aliases are traced, so `Button` above counts renders through
  a local barrel and a namespace import.
- Rows sort by `consumers`, then `renderSites` (both descending), then
  binding.
- Modules with syntax errors are skipped and reported in `diagnostics`.

## `listComponentExportCandidates`

Find every matching public value export in installed package versions or one
workspace. The public name can be an alias; `definingSelector` points to the
local module and binding when Query can resolve it.

```ts
const candidates = await listComponentExportCandidates({
  root,
  exportedName: "Button",
  package: "@fixture/ui",
});

const workspaceCandidates = await listComponentExportCandidates({
  root,
  exportedName: "PublicButton",
  workspace: "packages/v1",
});
```

```json
{
  "rows": [
    {
      "package": "@fixture/ui",
      "version": "1.2.0",
      "subpath": "./controls",
      "exportedName": "Button",
      "definingSelector": "node_modules/@fixture/ui/src/button.js#Button"
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1,
  "diagnostics": []
}
```

Set exactly one of `package` or `workspace`. Package lookup returns candidates
for every installed version and public entrypoint that exports the requested
value name; workspace lookup checks all public entrypoints from that workspace.
Named value bindings exposed through `export *` are included. Non-module exports
such as package manifests and stylesheets are skipped. Package versions come
from installed manifests, not dependency declaration ranges.
Rows keep each candidate separate rather than selecting one based on name.

## `listComponentImpact`

Lists project components that render the target, directly or through other
components. Use it to find what a change to a component could affect.

```ts
const data = await listComponentImpact({
  root,
  component: "Button",
  package: "@fixture/ui",
  prop: "size",
});
```

```json
{
  "rows": [
    {
      "id": "c_q4qBWj1zWtMoITnhgA9V8E0NSW4FxVNIU",
      "moduleId": "m_q4qBWj1zWtMoITnhgA9V8E",
      "path": "direct.tsx",
      "binding": "A",
      "degree": 1,
      "evidence": "explicit-prop",
      "span": {
        "start": { "line": 7, "column": 7 },
        "end": { "line": 7, "column": 31 }
      },
      "spanPath": "direct.tsx"
    }
  ],
  "totalRows": 5,
  "page": 1,
  "pageSize": 5,
  "diagnostics": []
}
```

The component argument can be:

- A bare binding name (`Button`). It matches project components and package
  components with that name.
- A component ID or `<path>#<binding>` for one project component.
- A compound component member (`ActionList.Item`). It matches JSX such as
  `<ActionList.Item>` and `<UI.ActionList.Item>` where `ActionList` is an
  imported component.

Without `prop`, member sites such as `<ActionList.Item>` also count as renders
of `ActionList`. With `prop`, a site only counts when its tag matches the
selector, because props on a member belong to that member.

| Option    | Effect                                                                                                    |
| :-------- | :-------------------------------------------------------------------------------------------------------- |
| `package` | Only match components imported from that package or one of its subpaths (`@fixture/ui/feature`)            |
| `prop`    | Only follow first-hop render sites that pass the prop explicitly or spread props                          |
| `value`   | Trace an exact string value through JSX callers and wrappers. Requires `prop`.                             |

| `evidence`                   | Meaning                                                                    |
| :--------------------------- | :------------------------------------------------------------------------- |
| `direct-render`              | Renders the target (no `prop` set)                                         |
| `explicit-prop`              | Renders the target and passes `prop`                                       |
| `possible-spread`            | Renders the target with spread props, which may include `prop`             |
| `downstream`                 | Renders a component that is affected                                       |
| `possible-downstream`        | Renders a component that is only affected through a spread                 |
| `prop-value-match`           | A static JSX path supplies the requested string value                      |
| `possible-prop-value`        | An expression or spread leaves the value unresolved                        |
| `outside-component`          | JSX outside every detected component renders the target                    |
| `possible-outside-component` | Like `outside-component`, but only through a spread or an unresolved value |

- `degree` is `1` for direct renders and grows by one for each component in
  between. Without `value`, each component appears once at its shortest `degree`.
- `span` is the JSX site in that component that renders the target or the
  affected component.
- Rows sort by `degree`, then path and binding.
- A target that matches nothing returns no rows, not an error.
- Modules with syntax errors are skipped and reported in `diagnostics`.

### Trace a prop value through wrappers

```ts
const { rows } = await listComponentImpact({
  root,
  component: "button.tsx#Button",
  prop: "variant",
  value: "danger",
});
```

```sh
query component impact list 'button.tsx#Button' --prop variant --value danger
```

If `Wrapper({ tone })` renders `<Button variant={tone} />`, a page that
renders `<Wrapper tone="danger" />` matches and a page that passes `"plain"`
does not. Direct reads from the props parameter and spreads of props or
destructured rest props also carry the value. Later JSX attributes take
precedence. If a spread omits the prop, the preceding attribute still supplies
it. For `children`, JSX child content can override the attribute, and a single
expression child can forward a value. Other expressions and spreads can
produce possible matches. A wrapper such as
`<Button variant="danger" {...props} />` is a possible match, because its
callers can override the value, and its callers are still traced.

Value queries return one row per matching component and prefer a confirmed
path to a possible path. Within each kind of match, they use the shortest
path. Each row has a `propTrace` from the row's component toward the target.
Each step identifies the JSX site (`path`, `binding`, `span`) and its `kind`:
`literal`, `forward`, `spread`, `omitted`, `unknown`, or `render`. `prop` is
the prop on that site's rendered component. When the site forwards a value,
`inputProp` is the prop on the caller that provides it. A `render` step
needs no input because a site closer to the target already supplies the value.

A wrapper that only forwards a prop does not itself supply a match. The
query reports static JSX evidence, not whether a branch runs or whether a
component is a framework route.

### JSX outside components

Impact queries also report JSX that is not inside a detected component, such
as module-level JSX, JSX in a callback stored in data, or JSX inside `useMemo`
in a function that returns a variable instead of JSX. These rows use
`outside-component` evidence, so you can filter them out:

```tsx
const el = <Button />; // binding: "el"
const items = [{ icon: () => <Avatar /> }]; // binding: "items"
export function List() {
  const content = useMemo(() => <Button />, []); // binding: "List"
  return content;
}
render(<Button />); // binding: ""
```

- `binding` is the top-level declaration that contains the JSX, such as a
  variable, function, class, or namespace. JSX in other top-level statements
  uses an empty `binding`.
- `id` is built from that binding, but it does not identify a component, so
  component queries such as `props` do not accept it.
- These rows always have `degree` 1. Renders of the containing binding are not
  followed, even when a component has the same name (such as a namespace
  merged with a component). JSX outside components
  that renders an affected component, not the target, is not reported.

## `listComponentImpacts`

Use one project analysis to find what to test after changing several
components. Each selector has the same meaning as in `listComponentImpact`.

```ts
const { pages, diagnostics } = await listComponentImpacts({
  root,
  components: ["Button", "Checkbox"],
  package: "@fixture/ui",
  page: 1,
  pageSize: 25,
});
```

The selector list must be nonempty. The returned `pages` are in input order,
including repeated selectors. `package`, `prop`, and pagination apply to each
selector independently. Parse problems are reported once in the batch's
`diagnostics`; the individual pages have empty `diagnostics`.
