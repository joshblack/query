# @joshblack/query-cli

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
