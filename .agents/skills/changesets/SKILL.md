---
name: changesets
description: Use when a change affects the public API or user-visible behavior of the published @joshblack/query npm package, or when preparing a release. Do not use for website, benchmark, CLI-only, test, CI, or internal refactor changes that do not reach @joshblack/query consumers.
---

# Changesets

We use [changesets](https://github.com/changesets/changesets) to version and
publish `@joshblack/query`. Merging changesets to `main` opens a
`chore: release` pull request. Merging that pull request builds the native
bindings for each platform and publishes them.

## When to add a changeset

Add a changeset when a pull request changes the public API or user-visible
behavior of `@joshblack/query`. Public API includes:

- Exported functions and types in `packages/query/index.d.ts`, such as
  `queryProject` and `nodeParents`
- Query names, request options, and the shape of returned data
- Error messages and diagnostics that consumers rely on
- Supported platforms and Node.js versions
- Changes in `crates/query` that change what `@joshblack/query` returns

Do not add a changeset for the website, benchmarks, the Rust CLI, tests, CI,
repository tooling, or internal refactors that do not affect consumers.

Do not add a changeset for a fix or follow-up to a change that has not been
released yet. Update the existing changeset instead, if needed.

## Write a changeset

1. Give each distinct change its own changeset. Do not group changes.
2. Create `.changeset/<short-kebab-case-summary>.md`. `npm run changeset` does
   the same thing but is interactive.
3. Only list `@joshblack/query`. Never list the platform packages
   (`@joshblack/query-<platform>`). `npm run version-packages` syncs their
   versions.
4. Choose the bump based on consumer impact:
   - `patch` for a backwards-compatible fix
   - `minor` for a new feature, an enhancement, or a breaking change

   Do not use `major` while `@joshblack/query` is pre-1.0.

5. Write a short summary in present tense from the consumer's perspective.
   For breaking changes, say what consumers need to change. Leave out
   implementation details, file changes, and the development process.

```md
---
"@joshblack/query": minor
---

Add the `component-props` query for listing the props of a component.
```

Prefer:

> Add support for filtering imports by import kind.

Avoid:

> Refactor the import resolver and update the napi bindings.

## Publish manually

Releases normally publish from CI with provenance. To publish from your
machine instead, download the bindings from a `publish` workflow run (a
dry run works) and run the publish script. Local publishes skip provenance.

```sh
gh run download <run-id> --pattern 'bindings-*' --dir artifacts
npm run publish-packages -- --bindings artifacts --dry-run
npm run publish-packages -- --bindings artifacts
```
