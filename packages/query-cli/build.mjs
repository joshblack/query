import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, rmSync } from "node:fs";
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

// Build only the CLI. Other workspace crates are not needed here, and
// `query-bench` is Unix-only, so it would fail on Windows.
const cargoArgs = ["build", "--package", "query-cli", "--release"];
if (values.target !== undefined) {
  cargoArgs.push("--target", values.target);
}
execFileSync("cargo", cargoArgs, {
  cwd,
  stdio: "inherit",
});

const windows =
  values.target === undefined ? process.platform === "win32" : values.target.includes("-windows-");
const filename = windows ? "query.exe" : "query";
const releaseDir =
  values.target === undefined
    ? join(metadata.target_directory, "release")
    : join(metadata.target_directory, values.target, "release");
const out = resolve(values.out);
mkdirSync(out, {
  recursive: true,
});
const binary = join(out, filename);
// Recreate the file so macOS does not reuse cached signature data for its inode.
rmSync(binary, {
  force: true,
});
copyFileSync(join(releaseDir, filename), binary);
console.log(`Wrote ${binary}`);
