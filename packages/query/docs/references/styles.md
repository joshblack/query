# CSS Modules

**Use when:** finding which components use a local CSS class or where
another declaration could override a rule on the same element.

## `listStyleImpact`

Pass the project root, a project-relative `.module.css` path, and one
selector as written in the stylesheet. For a comma-separated selector
list, pass one selector from the list.

```ts
const result = await listStyleImpact({
  root,
  stylesheet: "Button.module.css",
  selector: ".root:hover",
  property: "background-color",
});
```

The CLI equivalent is:

```sh
query style impact Button.module.css '.root:hover' --property background-color
```

`rules` contains the matching selector locations and any enclosing
`@media`, `@supports`, `@container`, or `@layer` conditions. `property`
keeps only rules with that declaration. It also limits which declarations
are compared. A selector or property that does not match returns no rows.

`rows` contains components, ordered by `degree`, path, and binding.
`degree` is the number of render hops from a component that uses a local
class from the selector. A row at degree zero uses a class directly.
`uses` gives the matching class names and JSX spans in `path`. It
distinguishes a class applied to a DOM element (`element`) from a class
passed to a component (`component-prop`). `via`, when present, points to a JSX site that renders
an affected component. `page` and `pageSize` apply to rows, not rules.

### Possible overrides

`overrides` identifies rules for different local classes that can reach
the same DOM element and set the same property to different values.
Each candidate includes both rules and declaration spans, any enclosing
conditions, and the element's JSX location. `forwardedAt`, when present,
points to the JSX site that supplies the `className` prop. For example,
`Toolbar` may pass a class that `Button` puts on the same `<button>` as its own class.
Applying the class to a wrapper around `Button` does not count.

Candidates do not establish which rule wins. Query does not determine
whether pseudo-classes or media conditions match at runtime, how stylesheets
are ordered, or how shorthands expand. Classes elsewhere in a complex
selector still link to JSX uses, but override comparisons are limited to
single-class selectors with optional attributes and simple pseudo-classes.
Only local classes link to JSX, including classes marked with `:local`.
Comments and `!important` do not make otherwise identical values compete.

### Supported class uses

- Default imports of project-relative `.module.css` files.
- Static references such as `styles.root` and `styles["root"]` in JSX
  `className`, including separate class tokens in template strings and
  direct arguments to imported `clsx` or `classnames` helpers.
- One hop of explicit `className` forwarding into a DOM element in a
  project component, using a destructured prop or `props.className`. A prop
  that the component reassigns does not count as forwarding.

An explicit `className` before a spread counts only if the spread comes
from an object literal with no computed keys, nested spreads, or `className`
property. Dynamic keys, spread-only props, `composes`, CSS nesting, alias
imports, and third-party implementations do not supply override evidence. Check
`diagnostics` for modules or competing stylesheets that Query skipped.
