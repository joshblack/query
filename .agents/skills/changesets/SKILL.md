---
name: changesets
description: Use when a change affects the public API or user-visible behavior of the published @joshblack/query or @joshblack/query-cli npm packages, or when preparing a release. Do not use for website, benchmark, test, CI, or internal refactor changes that do not reach consumers of those packages.
---

# Changesets

We use [changesets](https://github.com/changesets/changesets) to version and
publish `@joshblack/query` and `@joshblack/query-cli`. Merging changesets to
`main` opens a `chore: release` pull request. Merging that pull request builds
the native bindings and the `query` executable for each platform and publishes
them.

`@joshblack/query` and `@joshblack/query-cli` are a `fixed` group in
`.changeset/config.json`. They share the Rust core, so they always release
together with the same version, even if only one of them has a changeset.

## When to add a changeset

Add a changeset when a pull request changes the public API or user-visible
behavior of `@joshblack/query` or `@joshblack/query-cli`. Public API includes:

- Exported functions and types in `packages/query/index.d.ts`, such as
  `listWorkspaces` and `nodeParents`
- Query function arguments, options, and the shape of returned data
- `query` commands, arguments, options, and output in `crates/query-cli`
- Error messages and diagnostics that consumers rely on
- Supported platforms and Node.js versions
- Changes in `crates/query` that change what either package returns

Do not add a changeset for the website, benchmarks, tests, CI, repository
tooling, or internal refactors that do not affect consumers.

Do not add a changeset for a fix or follow-up to a change that has not been
released yet. Update the existing changeset instead, if needed.

Do not add a changeset to introduce a new package. Its first release publishes
the version in its `package.json`.

## Write a changeset

1. Give each distinct change its own changeset. Do not group changes.
2. Create `.changeset/<short-kebab-case-summary>.md`. `npm run changeset` does
   the same thing but is interactive.
3. List the package that consumers see the change in: `@joshblack/query`,
   `@joshblack/query-cli`, or both if a `crates/query` change reaches both.
   Never list the platform packages (`@joshblack/query-<platform>` or
   `@joshblack/query-cli-<platform>`). `npm run version-packages` syncs their
   versions, along with the `query-cli` crate version in
   `crates/query-cli/Cargo.toml` and `Cargo.lock` that `query --version`
   reports. Do not bump the crate version by hand.
4. Choose the bump based on consumer impact:
   - `patch` for a backwards-compatible fix
   - `minor` for a new feature, an enhancement, or a breaking change

   Do not use `major` while the packages are pre-1.0.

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

Each `bindings-<platform>` artifact has `query.node` for
`@joshblack/query-<platform>` and the executable (`query`, or `query.exe` on
Windows) for `@joshblack/query-cli-<platform>`. The script publishes every
platform package first, then `@joshblack/query` and `@joshblack/query-cli`.

```sh
gh run download <run-id> --pattern 'bindings-*' --dir artifacts
npm run publish-packages -- --bindings artifacts --dry-run
npm run publish-packages -- --bindings artifacts
```
