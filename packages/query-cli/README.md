# @joshblack/query-cli

Query JavaScript and TypeScript projects from the command line: workspaces,
modules, imports and exports, components and props, and how packages are
used.

## Getting started

Install `@joshblack/query-cli` by running the following command with
[`npm`](https://npmjs.org):

```bash
npm install --global @joshblack/query-cli
```

This adds the `query` command. You can also run it without installing it:

```bash
npx @joshblack/query-cli --help
```

The package runs a prebuilt executable. npm installs the executable for your
platform from one of these optional dependencies:

| Platform              | Package                                 |
| :-------------------- | :-------------------------------------- |
| macOS (Apple silicon) | `@joshblack/query-cli-darwin-arm64`     |
| macOS (Intel)         | `@joshblack/query-cli-darwin-x64`       |
| Linux arm64 (glibc)   | `@joshblack/query-cli-linux-arm64-gnu`  |
| Linux x64 (glibc)     | `@joshblack/query-cli-linux-x64-gnu`    |
| Windows arm64         | `@joshblack/query-cli-win32-arm64-msvc` |
| Windows x64           | `@joshblack/query-cli-win32-x64-msvc`   |

Other platforms, including Linux with musl, are not supported yet. If you
install with `--omit=optional`, the executable is skipped and `query` exits
with an error.

## Usage

```text
$ query --help
Query a JavaScript or TypeScript project

Usage: query [OPTIONS] <COMMAND>

Commands:
  component  List JSX components or query their props and render trees
  module     Query imports, exports, or components of a JavaScript or TypeScript module
  package
  workspace
  help       Print this message or the help of the given subcommand(s)

Options:
      --root <ROOT>  Project root directory [default: .]
  -h, --help         Print help
  -V, --version      Print version
```

Each command prints its result as JSON. `--root` sets the project root and
defaults to the current directory. Run `query <command> --help` to see the
subcommands and options for each command.

List the workspaces in a project:

```bash
query --root path/to/project workspace list
```

```json
{
  "rows": [
    { "id": "w_q4qBWj1zWtM", "path": ".", "name": "t" },
    { "id": "w_61D7T4YOmFU", "path": "packages/t1", "name": "t1" },
    { "id": "w_BkZ6ll0NAgc", "path": "packages/t2", "name": "t2" }
  ],
  "totalRows": 3,
  "page": 1,
  "pageSize": 3
}
```

List the imports of a module, one page at a time:

```bash
query module import list input.ts --page 1 --per-page 1
```

```json
{
  "rows": [
    {
      "specifier": "./values",
      "source": "m_AAAAAAAAAAARiZMcJJ-c1E",
      "imported": "t",
      "importKind": "value",
      "span": {
        "start": { "line": 1, "column": 1 },
        "end": { "line": 1, "column": 29 }
      }
    }
  ],
  "totalRows": 1,
  "page": 1,
  "pageSize": 1
}
```

To run queries from Node.js instead, use
[`@joshblack/query`](https://github.com/joshblack/query/tree/main/packages/query#readme).
See the [project README](https://github.com/joshblack/query#readme) for more
about the project.

### Executable path

The package also exports `getBinaryPath`, which returns the path to the
executable for your platform. Use it to run `query` from your own scripts
without going through the Node.js wrapper:

```js
const { execFileSync } = require("node:child_process");
const { getBinaryPath } = require("@joshblack/query-cli");

const workspaces = JSON.parse(
  execFileSync(getBinaryPath(), ["workspace", "list"], {
    encoding: "utf8",
  }),
);
```

## License

Licensed under the [MIT License](https://github.com/joshblack/query/blob/main/LICENSE).
