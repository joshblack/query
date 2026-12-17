# query

Query JavaScript and TypeScript projects: workspaces, modules, imports and
exports, React components and props, and how packages are used.

```ts
import { queryProject } from "@joshblack/query";

const { data } = await queryProject("/path/to/project", {
  query: "component-impact",
  target: "Button",
  package: "@primer/react",
});
```

## Packages

| Package                                             | Description                                                               |
| :-------------------------------------------------- | :------------------------------------------------------------------------ |
| [`@joshblack/query`](packages/query)                | Node.js API for running queries against a project. Start here.            |
| [`@joshblack/query-<platform>`](#platform-packages) | Prebuilt native binaries for `@joshblack/query`. Installed automatically. |
| [`website`](website)                                | A private Next.js explorer for browsing projects with `@joshblack/query`. |

The engine is written in Rust:

| Crate                                      | Description                                                               |
| :----------------------------------------- | :------------------------------------------------------------------------ |
| [`crates/query`](crates/query)             | The library that discovers projects, parses modules, and runs every query |
| [`crates/query-cli`](crates/query-cli)     | The `query` command line tool, built on the same library                  |
| [`crates/query-bench`](crates/query-bench) | Runtime and peak memory benchmarks on pinned projects                     |

### Platform packages

`@joshblack/query` installs one of these as an optional dependency, so you
should not need to install them directly:

- [`@joshblack/query-darwin-arm64`](packages/query-darwin-arm64)
- [`@joshblack/query-darwin-x64`](packages/query-darwin-x64)
- [`@joshblack/query-linux-arm64-gnu`](packages/query-linux-arm64-gnu)
- [`@joshblack/query-linux-x64-gnu`](packages/query-linux-x64-gnu)
- [`@joshblack/query-win32-arm64-msvc`](packages/query-win32-arm64-msvc)
- [`@joshblack/query-win32-x64-msvc`](packages/query-win32-x64-msvc)

## Repository layout

```text
crates/
  query/          Rust library and query fixtures (tests/fixtures)
  query-cli/      `query` CLI
  query-bench/    Benchmarks (results in benchmarks/)
packages/
  query/          @joshblack/query: Node-API binding, types, and docs
  query-<target>/ Platform packages with the prebuilt binary
website/          Next.js explorer
scripts/          Release and lockfile scripts
```

## Contributing

We use [mise](https://mise.jdx.dev) to pin Node.js, npm, and cargo-nextest,
and `rust-toolchain.toml` to pin Rust.

```sh
mise install
npm ci
npm run build
```

`npm run build` uses [turbo](https://turborepo.com) to build every package,
including the native addon in `packages/query/query.node`. To rebuild only the
addon after changing Rust code, run `npm run build -w @joshblack/query`.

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

To run the explorer, add your projects to `website/.env.local`, then start the
dev server with `npm run dev -w website`:

```sh
QUERY_PROJECTS='[{"name":"owner/repo","root":"/path/to/checkout"}]'
```

If your change affects consumers of `@joshblack/query`, add a changeset with
`npm run changeset`. See [AGENTS.md](AGENTS.md) for commit, pull request, and
performance guidelines.

## License

[MIT](LICENSE)
