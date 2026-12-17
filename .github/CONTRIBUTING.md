# Contributing

## Setup

We use [mise](https://mise.jdx.dev) to pin Node.js, npm, and cargo-nextest,
and `rust-toolchain.toml` to pin Rust.

```sh
mise install
npm ci
npm run build
```

`npm run build` uses [turbo](https://turborepo.com) to build every package,
including the native addon in `packages/query/query.node` and the `query`
executable in `packages/query-cli`. To rebuild only the addon after changing
Rust code, run `npm run build -w @joshblack/query`.

## Repository layout

```text
crates/
  query/              Rust library and query fixtures (tests/fixtures)
  query-cli/          `query` CLI
  query-bench/        Benchmarks (results in benchmarks/)
packages/
  query/              @joshblack/query: Node-API binding, types, and docs
  query-<target>/     Platform packages with the prebuilt addon
  query-cli/          @joshblack/query-cli: npm wrapper for the `query` CLI
  query-cli-<target>/ Platform packages with the prebuilt `query` executable
website/              Private Next.js explorer
scripts/              Release and lockfile scripts
```

`@joshblack/query` and `@joshblack/query-cli` each install their platform
package as an optional dependency. Platform packages are published with the
main packages and aren't npm workspaces.

## Releasing

The `publish` workflow stages packages on npm with provenance. It uses
`NPM_TOKEN` with write access to the packages; the token does not need to
bypass 2FA.

The run pauses at the `npm-release` environment. On npmjs.com, open **Staged
Packages** and approve the platform packages first, then `@joshblack/query`
and `@joshblack/query-cli`. npm prompts for 2FA during approval, not in CI.
Then select **Review deployments** in the same Actions run and approve
`npm-release`. The final job verifies that all package versions are live on npm
and that their provenance matches the run's commit before creating the GitHub
release. If finalization fails, retry the original run rather than starting
a new one from `main`.

The `npm-release` environment must have a required reviewer. Leave **Prevent
self-review** off if the person who starts the workflow also approves it.

To stage a version already on `main`:

```sh
gh workflow run publish --ref main -f dry-run=false
```

## Tasks

| Task                       | Command                                        |
| :------------------------- | :--------------------------------------------- |
| Run Node.js tests          | `npm test`                                     |
| Run Rust tests             | `cargo nextest run --workspace --no-fail-fast` |
| Lint                       | `mise run lint`                                |
| Check formatting           | `mise run format:check`                        |
| Type-check TypeScript      | `npm run type-check`                           |
| Check for perf regressions | `mise run perf:check`                          |

To try a query from the command line:

```sh
cargo run --bin query -- --root path/to/project workspace list
```

## Website

The explorer in `website/` browses projects with `@joshblack/query`. Add your
projects to `website/.env.local`, then start the dev server with
`npm run dev -w website`:

```sh
QUERY_PROJECTS='[{"name":"owner/repo","root":"/path/to/checkout"}]'
```

## Making changes

- Add a changeset with `npm run changeset` when your change affects consumers
  of `@joshblack/query` or `@joshblack/query-cli`
- Update the docs in `packages/query/docs` and the package READMEs when you
  change the public API
- See [AGENTS.md](../AGENTS.md) for commit, pull request, and performance
  guidelines
