import { execFileSync } from "node:child_process";
import { copyFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: {
    target: {
      type: "string",
    },
    out: {
      type: "string",
      default: fileURLToPath(new URL(".", import.meta.url)),
    },
  },
});

const cwd = fileURLToPath(new URL("../..", import.meta.url));
const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    cwd,
    encoding: "utf8",
  }),
);

// Release builds for a specific target only need the addon. `query-bench` is
// Unix-only, so building the whole workspace would fail on Windows.
const cargoArgs =
  values.target === undefined
    ? ["build", "--workspace", "--release"]
    : ["build", "--package", "query-native", "--release", "--target", values.target];
execFileSync("cargo", cargoArgs, {
  cwd,
  stdio: "inherit",
});

function libraryFilename(target) {
  if (target === undefined) {
    const filenames = {
      darwin: "libquery_native.dylib",
      linux: "libquery_native.so",
      win32: "query_native.dll",
    };
    return filenames[process.platform];
  }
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
  throw new Error(`Unsupported native build target: ${values.target ?? process.platform}`);
}
const releaseDir =
  values.target === undefined
    ? join(metadata.target_directory, "release")
    : join(metadata.target_directory, values.target, "release");
const addon = join(resolve(values.out), "query.node");
// Recreate the file so macOS does not reuse cached signature data for its inode.
rmSync(addon, { force: true });
copyFileSync(join(releaseDir, filename), addon);
console.log(`Wrote ${addon}`);
