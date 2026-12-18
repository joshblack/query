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

The `publish` workflow publishes to npm with
[trusted publishing](https://docs.npmjs.com/trusted-publishers/) and
provenance. It uses GitHub's OIDC token, so it doesn't need `NPM_TOKEN` or an
approval step. After the publish job succeeds, the final job creates the GitHub
release without checking every version's availability or provenance. On a
non-dry-run publish, versions already on npm (such as on a retry) are skipped
only after their provenance is verified against the run's repository and commit.
Releases are immutable once published, so the final job creates a draft
release, attaches the `query` executable for each platform as
`query-v<version>-<target>.tar.gz` (or `.zip` on Windows) along with a
`SHA256SUMS` file, and then publishes it. Re-running the job resumes an
existing draft and replaces its assets. It skips a release that is already
published, so a rerun can't change a published release's assets.
If a release fails partway through, retry the original run so it keeps the same
commit.

Each of the 14 packages needs a trusted publisher on npm for both workflows.
npm checks the calling workflow, so Changesets releases match `release.yml`
and manual runs match `publish.yml`. To set them up, log in with `npm login`
and run the loop below. npm asks for 2FA for each package.

```sh
for dir in packages/query packages/query-cli packages/query-*-*; do
  name="$(node -p "require('./$dir/package.json').name")"
  for file in release.yml publish.yml; do
    npm trust github "$name" --repo joshblack/query --file "$file" --allow-publish --yes
  done
done
```

To publish a version already on `main`:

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

To measure first and follow-up impact queries in one process, see
[Measure live component impact](../.agents/skills/benchmark/references/regression-check.md#measure-live-component-impact).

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
