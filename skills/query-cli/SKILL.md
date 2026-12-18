---
name: query-cli
description: Use when answering structural questions about a JavaScript or TypeScript project with the `query` command from @joshblack/query-cli, such as listing workspaces, modules, imports, exports, or React components, reading component props or render trees, finding where a package export or component is used, or checking what a prop or CSS Modules change affects. Do not use for runtime behavior, type checking, editing files, or plain text searches for strings.
---

# query CLI

`query` parses a JavaScript or TypeScript project and answers questions about
its structure as JSON by default. Use it instead of `grep` or reading many files
when the answer depends on imports, exports, re-exports, JSX, or workspaces. It follows
aliases, barrel files, and workspace links that text search misses.

## Install

Install from GitHub with the GitHub CLI:

```bash
gh skill install joshblack/query query-cli --allow-hidden-dirs
```

Or use skills.sh:

```bash
npx skills add joshblack/query --skill query-cli
```

## Run it

```bash
query --version                          # installed globally
npx @joshblack/query-cli --version       # not installed
```

- Run from the project root, or pass `--root <dir>` before the command:
  `query --root path/to/project workspace list`
- Paths in arguments and output are relative to the project root.
- Run `query <command> --help` to check arguments before you use an
  unfamiliar command. Do not guess flags.

## Output contract

- stdout is JSON by default. Pipe JSON to `jq`; `component render --output tree`
  prints plain text instead, so do not pipe tree output to `jq`.
- List commands print `{ "rows": [...], "totalRows", "page", "pageSize" }`.
- Warnings go to stderr. Project-wide component scans and `style impact`
  report skipped invalid modules, but package usage and importer scans silently
  skip them. Read stderr, but do not treat silence or an empty result as proof
  of completeness or absence.
- Errors print `error: <message>` to stderr. Exit status is `1` for query
  errors (such as no match) and `2` for invalid arguments.
- Spans use one-based `line` and `column`.

## Choose a command

| Question                                                     | Command                                                                 |
| :----------------------------------------------------------- | :---------------------------------------------------------------------- |
| What workspaces does the project have?                       | `query workspace list`                                                  |
| What does a workspace depend on?                             | `query workspace dependency list <workspace>`                           |
| What does a workspace publish?                               | `query workspace entrypoint list <workspace>`                           |
| What does a workspace entrypoint export?                     | `query workspace entrypoint export list <workspace>#<subpath>`          |
| Which files or components are in a workspace?                | `query workspace module list <workspace>`, `workspace component list`   |
| What does a file import or export?                           | `query module import list <module>`, `module export list <module>`      |
| What does a file depend on, directly or transitively?        | `query module dependency list <module> [--max-depth N]`                 |
| Which components exist?                                      | `query component list`, `query module component list <module>`          |
| What props does a component take?                            | `query component props <module>#<Binding>`                              |
| What does a component render?                                | `query component render <module>#<Binding> --output tree`               |
| Which components does a component render?                    | `query component dependency list <module>#<Binding>`                    |
| Which components are reused the most?                        | `query component reuse list`                                            |
| Who renders a component, or passes a prop to it?             | `query component impact list <Name> [--package <pkg>] [--prop <prop>]`  |
| What does changing a CSS Modules rule affect?                | `query style impact <file.module.css> '<selector>' [--property <prop>]` |
| Where is a CSS selector defined?                             | `query style selectors '<selector>' [--contains] [--path <dir>]`        |
| Which external packages and versions does the project use?   | `query package list`, `query workspace package list <workspace>`        |
| Which exports of a package does the project use?             | `query package export list <pkg> <version>`                             |
| Who imports a package export, including through barrels?     | `query package export dependent list <pkg> <version> <subpath> <name>`  |
| Who imports a package export directly?                       | `query package import-dependent list <pkg> <version> <subpath> <name>`  |
| Which workspaces and modules depend on a package?            | `query package dependent list <pkg> <version>`                          |
| What does an installed package publish and export?           | `query package entrypoint list <pkg> <version>`, `entrypoint export list` |

## Selectors

| Item       | Forms                                                       | Examples                      |
| :--------- | :---------------------------------------------------------- | :---------------------------- |
| Workspace  | ID, project-relative directory, or package name             | `w_61D7T4YOmFU`, `packages/ui`, `@acme/ui` |
| Module     | ID or project-relative path                                 | `src/button.tsx`              |
| Component  | ID, or module ID or path, then `#` and the binding name     | `src/button.tsx#Button`       |
| Entrypoint | ID, or workspace selector, then `#` and the subpath         | `@acme/ui#.`, `.#./feature`   |
| Package    | Name and exact version from `query package list`            | `react 19.1.0`                |

## Rules

- Get the package version from `query package list` first. Package commands
  need the exact version from that output, not a semver range.
- Use subpath `.` for a package root entrypoint. `<name>` is the exported
  name, not a local alias.
- Treat IDs (`w_`, `m_`, `c_`, `e_`) as opaque. Copy them from earlier output.
  Do not parse or build them.
- Prefer IDs over names when you chain commands. A name can match more than
  one item.
- List commands return all rows by default. Use `--page` and `--per-page`
  only to limit output. Compare `totalRows` with the row count to know if
  there are more pages.
- The CLI does not filter rows. Filter with `jq`.
- `component impact list` matches by name. Pass `--package` for a component
  from a package so local components with the same name do not match.
- `style impact` reports competing rules in `overrides` and competing
  `style` prop declarations in `inlineOverrides`. It does not tell which
  declaration wins in the browser.

## Resolve IDs to paths

Some commands return only IDs. Resolve them before you report results:

```bash
query workspace get <w_id> | jq -r .path
query module source <m_id> | jq -r .path
query component list | jq -r '.rows[] | select(.id == "<c_id>") | "\(.path)#\(.binding)"'
```

## References

| Name                                  | Description                                                                                   |
| :------------------------------------ | :-------------------------------------------------------------------------------------------- |
| [Recipes](./references/recipes.md)    | Command chains for project orientation, package use, and downstream design-system change reviews |
