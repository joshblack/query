# @joshblack/query-cli

## 0.5.1

### Patch Changes

- a9cd4d0: Resolve additional Yarn workspace dependencies and local resolution overrides.

## 0.5.0

### Minor Changes

- 27205be: JSX attribute expressions now include a `literal` with the parsed value when the expression is a string, number, or boolean literal, such as `size={'small'}` or `block={false}`.
- 881a599: Report compound component members such as `<ActionList.Item>` as impact sites, add `tagName` to each site, and accept member selectors such as `ActionList.Item` in component impact queries.
- 27205be: Package export impact sites now include the JSX attributes passed at each site, in source order, with a span for each attribute.
- 6d7b339: List `@keyframes` steps such as `from` and `50%` in `listStyleSelectors` and `query style selectors`, with the `@keyframes` rule in `conditions`.
- 29289d4: `listModuleExports` and `listWorkspaceEntrypointExports` rows have a `resolution` field. Exports they can't resolve appear as `unresolved` rows with a `reason` and in `diagnostics`, instead of failing the query.
- 881a599: Report JSX outside detected components, such as module-level JSX and callbacks in data, as impact sites with `outside-component` evidence.
- e90f227: `listPackageEntrypointExports` rows have a `resolution` field. Exports it can't resolve appear as `unresolved` rows with a `reason` instead of failing the query, so every page is full. Unresolvable entrypoints are reported in `diagnostics`, non-module entrypoint targets are skipped, and dependencies of pnpm-installed packages resolve
- 950dc40: Add `listPackageUsage` and `query package usage list` to list every import binding and JSX site of packages that match names or globs, such as `@primer/*`, in one call.
- de4f13d: Report whether each style declaration is `!important` with `important`. Declaration `value` no longer includes `!important`, so check `important` instead.
- de4f13d: Search `.scss` files with `listStyleSelectors` and `query style selectors`, and resolve nested rules to their full selector. Omit `selector` to list every rule.
- 8987af3: Resolve package versions from yarn v1 and yarn berry lockfiles, including root `resolutions` overrides.

## 0.4.0

### Minor Changes

- 7a6e067: Trace style impact through components from installed packages, including selectors in their `.module.css` files.
- 7a6e067: Report `style` prop declarations that compete with a CSS Modules rule on the same element in style impact `inlineOverrides`, including `style` passed through a component.
- 7a6e067: Find CSS rules by exact or partial selector across `.css` and `.module.css` files with `listStyleSelectors` and `query style selectors`.

## 0.3.0

### Minor Changes

- d324560: Find the impact of several changed components with one project analysis using `listComponentImpacts` or `query component impact list-many`.
- f84512c: Analyze package-export impact across multiple repositories.
- 7af2209: Follow lazy imports, wrapper calls, and component maps when listing component dependencies and finding component paths.
- a224ce9: List component dependencies from a route config or other value, or from a whole module.
- ad31e96: Add `query component dependents` to find which JSX components render a target. Use `--transitive` to include indirect renderers.
- 667aa3c: Add `query component diff` to report added, removed, and changed JSX components on a pull request branch, including changes to render trees, props, and direct component dependencies.
- f84512c: Find public component exports across installed packages or a workspace.
- d324560: Keep a component impact session open to query new selectors without rescanning the project for each request.
- 82fa863: Add `query component path` to find the shortest dependency path from a component to another component or a package export.
- ba949d2: Remove support for macOS on Intel. Use a Mac with Apple silicon.
- f84512c: Add exact package-export impact reports with source sites and scan coverage.
- cc66c10: Find components that pass a specific string prop value through JSX wrappers, and see how the value reaches the target.
- d16a972: Find the files that import or re-export a function, constant, or type from a module or workspace package entrypoint.

### Patch Changes

- d324560: Support two-document pnpm lockfiles in queries that use project dependencies.

## 0.2.0

### Minor Changes

- 4e76f9d: Trace CSS Modules selectors to their JSX uses and find possible downstream overrides.

## 0.1.1

### Patch Changes

- 9b532af: Add descriptions to every `query` command in `--help`, and document each command with examples in the README.

## 0.1.0

### Minor Changes

- a72d30f: Initial release of `@joshblack/query` and the `query` CLI.
