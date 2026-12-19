# Styles

**Use when:** finding rules by selector, finding which components use a
local CSS class, or finding where another declaration or a `style` prop
could override a rule on the same element.

## `listStyleSelectors`

Pass `root` and `selector`, the selector text as written in the
stylesheet. Omit `selector` to list every rule. An empty `selector` is an
error. It searches `.css` and `.scss` files, including CSS Modules.

```ts
const exact = await listStyleSelectors({ root, selector: ".root:hover" });
const related = await listStyleSelectors({ root, selector: ".root", contains: true });
const everything = await listStyleSelectors({ root });
const installed = await listStyleSelectors({
  root,
  selector: ".root",
  path: "node_modules/@acme/ui",
});
```

The CLI equivalent is:

```sh
query style selectors '.root' --contains --path src
query style selectors
```

Each row is one selector with its `path`, `span`, enclosing `conditions`,
and `declarations`. Each selector in a comma-separated list is its own row.
`contains` matches selector text that contains the input, so `.root` also
matches `.rootLarge`. `path` limits the search to a project-relative
directory. The search skips `node_modules` unless `path` points into it.

Each declaration has its `property`, `value`, `important`, and `span`.
`value` leaves out `!important`, and `important` is `true` when the
declaration had it.

A nested rule matches by its full selector. `&` stands for the parent
selector, and a selector without `&` is a descendant of it:

```scss
.wrap {
  [data-component="Button"] { color: red !important; } // .wrap [data-component="Button"]
  &:hover { color: blue; }                             // .wrap:hover
  &--large { padding: 8px; }                           // .wrap--large
}
```

Each parent and nested selector pair is its own row. With several parents,
each `&` can stand for any of them, so `.a, .b { & + & {} }` makes rows for
`.a + .a`, `.a + .b`, `.b + .a`, and `.b + .b`. An `&` inside a functional
selector keeps the whole parent list, so `.a, .b { :not(&) {} }` makes
`:not(:is(.a, .b))`, and an SCSS suffix applies to each parent, so
`:not(&--off)` makes `:not(:is(.a--off, .b--off))`. In `.css` files, a
complex parent stays grouped unless `&` starts the selector, so
`.a .b { .c & {} }` makes `.c :is(.a .b)`. In `.scss` files, it makes
`.c .a .b`, as Sass does. An `&` in a string or comment is not a parent
reference. The row's `span`
points to the nested selector as written. Declarations directly inside a
nested `@media`, `@supports`, `@container`, or `@layer` rule, or a Sass
`@include` with a content block, make a row for the parent selector with
that condition added. This applies to CSS nesting in `.css` files too.

Each step in a `@keyframes` block is a rule, and each selector in a step
list, such as `from, to`, is its own row. `conditions` includes the
`@keyframes` rule, so you can tell steps apart from other rules. A Sass
`@include` with a content block inside a step adds its own condition after
it, such as `["@keyframes fade", "@include tokens"]`. `selector`
and `contains` match the step as written, such as `50%`:

```css
@keyframes pulse {
  from, to { opacity: 1; } /* rows "from" and "to" */
  50% { opacity: 0.5; }    /* row "50%" */
}
```

Vendor-prefixed rules such as `@-webkit-keyframes` work the same way. Steps
don't nest under an enclosing style rule, as in Sass, but keep any enclosing
`@media` or other conditions.

`diagnostics` lists stylesheets that Query can't read and the Sass blocks
that it skips.

### SCSS

Query reads `.scss` files without compiling them, so selectors and values
appear as written.

Supported:

- Nested rules, `&` parent references (including suffixes such as
  `&__icon`), and nested `@media`, `@supports`, `@container`, and `@layer`
- `//` comments
- `$variables`, functions such as `math.div()`, and `#{...}` interpolation
  in selectors, properties, and values, which keep their source text, such
  as `.icon-#{$name}`
- `#{&}` in selectors, outside strings
- `@include` with a content block, which adds the `@include` rule to
  `conditions`
- `@keyframes`, including inside a rule and with `#{...}` interpolation in
  the name or steps
- Placeholder selectors such as `%button`, which are listed like other rules

Not supported:

- `@mixin`, `@if`, `@else`, `@each`, `@for`, `@while`, and `@at-root`
  blocks. Query skips them and adds a diagnostic.
- Nested properties such as `font: { family: serif; }`. Query skips them and
  adds a diagnostic.
- `@include` without a content block, `@extend`, `@use`, `@forward`, and
  `@import`. Query skips them without a diagnostic, so declarations that a
  mixin or `@extend` adds don't appear.
- `#{&}` inside a quoted string in a selector, such as
  `[data-token="#{&}"]`. Query keeps it as written.
- `&` inside other interpolation, such as `#{if(&, ".a", ".b")}`. Query
  keeps the expression as written and treats the rule as a descendant.
- `//` comments inside `#{...}` interpolation. A `}` in the comment can end
  the interpolation early.
- The indented `.sass` syntax

## `listStyleImpact`

Pass `root`, `stylesheet` (a project-relative `.module.css` path), and
`selector` (one selector as written in the stylesheet). For a
comma-separated selector list, pass one selector from the list. The
stylesheet can be in an
installed package, such as `node_modules/@acme/ui/Button.module.css`.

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

### Possible `style` overrides

`inlineOverrides` identifies declarations in a JSX `style` object that set
a property of a matching rule on the same DOM element. Each candidate
includes the rule, its declaration, the `inline` declaration, and the
element. `forwardedAt`, when present, points to the JSX site that supplies
the `style` or `className` prop. For example, `Page` may pass
`style={{ color: "red" }}` to a `Card` that puts both `style` and its own
class on a `<div>`.

`inline.property` is the CSS name, such as `background-color` for
`backgroundColor`. `inline.value` is the value React writes, such as `8px`
for `8`. A candidate needs a value that differs from the rule, or a value
that Query cannot read. In that case `value` is absent. Query skips `null`,
`undefined`, and boolean values. It also skips properties that a later
spread or computed key can replace.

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
- `style` object literals in JSX with static keys.
- One hop of explicit `className` or `style` forwarding into a DOM element
  in a project component, using a destructured prop, `props.className`, or
  `props.style`. A prop that the component reassigns does not count as
  forwarding.
- Components imported from installed packages whose source in
  `node_modules` uses JSX and imports a relative `.module.css` file.

An explicit `className` before a spread counts only if the spread comes
from an object literal with no computed keys, nested spreads, or `className`
property. Dynamic keys, spread-only props, `composes`, CSS nesting, alias
imports, and third-party implementations do not supply override evidence. Check
`diagnostics` for modules or competing stylesheets that Query skipped.
