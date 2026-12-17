import { execFileSync } from "node:child_process";
import { copyFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const packageDir = fileURLToPath(new URL(".", import.meta.url));
const { values } = parseArgs({
  options: {
    target: {
      type: "string",
    },
    out: {
      type: "string",
      default: packageDir,
    },
  },
});

const cwd = fileURLToPath(new URL("../..", import.meta.url));
const out = resolve(values.out);

function bin(name, path) {
  const require = createRequire(import.meta.url);
  return join(dirname(require.resolve(`${name}/package.json`)), path);
}

// Local builds use the napi CLI, which also writes `index.d.ts` from the Rust
// API. We build the rest of the workspace first so the CLI stays fresh too.
if (values.target === undefined) {
  execFileSync("cargo", ["build", "--workspace", "--exclude", "query-native", "--release"], {
    cwd,
    stdio: "inherit",
  });
  const dts = join(packageDir, "index.d.ts");
  execFileSync(
    process.execPath,
    [
      bin("@napi-rs/cli", "dist/cli.js"),
      "build",
      "--release",
      "--output-dir",
      out,
      "--no-const-enum",
      "--dts",
      relative(out, dts),
    ],
    {
      cwd: packageDir,
      stdio: "inherit",
    },
  );
  execFileSync(process.execPath, [bin("oxfmt", "bin/oxfmt"), dts], {
    cwd,
    stdio: "inherit",
  });
  console.log(`Wrote ${join(out, "query.node")} and ${dts}`);
  process.exit(0);
}

// Release builds for a specific target only need the addon, and the publish
// workflow runs them without npm dependencies. `query-bench` is Unix-only, so
// building the whole workspace would fail on Windows.
execFileSync(
  "cargo",
  ["build", "--package", "query-native", "--release", "--target", values.target],
  {
    cwd,
    stdio: "inherit",
  },
);
const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    cwd,
    encoding: "utf8",
  }),
);

function libraryFilename(target) {
  if (target.includes("-apple-darwin")) {
    return "libquery_native.dylib";
  }
  if (target.includes("-linux-")) {
    return "libquery_native.so";
  }
  if (target.includes("-windows-")) {
    return "query_native.dll";
  }
  return undefined;
}

const filename = libraryFilename(values.target);
if (!filename) {
  throw new Error(`Unsupported native build target: ${values.target}`);
}
const addon = join(out, "query.node");
// Recreate the file so macOS does not reuse cached signature data for its inode.
rmSync(addon, { force: true });
copyFileSync(join(metadata.target_directory, values.target, "release", filename), addon);
console.log(`Wrote ${addon}`);
