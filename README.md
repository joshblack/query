# query

Query JavaScript and TypeScript projects: workspaces, modules, imports and
exports, React components and props, and how packages are used.

```ts
import { listComponentImpact } from "@joshblack/query";

const data = await listComponentImpact("/path/to/project", "Button", {
  package: "@primer/react",
});
```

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
