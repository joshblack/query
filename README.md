# query

Query JavaScript and TypeScript projects: workspaces, modules, imports and
exports, React components and props, and how packages are used.

## Getting started

Install the [`query` CLI](packages/query-cli) with npm:

```bash
npm install --global @joshblack/query-cli
```

Or install the release binary with [mise](https://mise.jdx.dev):

```bash
mise use --global github:joshblack/query
```

### Check the impact of a design system change

Run these examples from the root of a project that uses `@primer/react`, or
set the project directory with `query --root path/to/project`. Replace
`@primer/react` with your design system's package name.

Find components that render `Button` directly and downstream components that
render those consumers, such as a page that renders a toolbar with a `Button`:

```bash
query component impact list Button --package @primer/react
```

Before changing the `size` prop, narrow the first hop to callers that pass
`size` explicitly or might pass it through a prop spread:

```bash
query component impact list Button --package @primer/react --prop size
```

The JSON results include source paths and a `degree` for each consumer.
`degree: 1` means direct usage; higher values indicate downstream usage.
See the [CLI command reference](packages/query-cli/README.md#commands) for
more queries.

## Packages

| Package                                      | Description                                  |
| :------------------------------------------- | :------------------------------------------- |
| [`@joshblack/query`](packages/query)         | Run queries against a project from Node.js   |
| [`@joshblack/query-cli`](packages/query-cli) | Run queries from the command line as `query` |

Both packages are built on the same Rust library in [`crates/query`](crates/query).

## Contributing

See [CONTRIBUTING.md](.github/CONTRIBUTING.md) to set up the repo, run tests,
and make changes.

## License

[MIT](LICENSE)
