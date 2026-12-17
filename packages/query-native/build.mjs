import { execFileSync } from "node:child_process";
import { copyFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const cwd = fileURLToPath(new URL("../..", import.meta.url));
const metadata = JSON.parse(
  execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1"], {
    cwd,
    encoding: "utf8",
  }),
);
execFileSync("cargo", ["build", "--workspace", "--release"], {
  cwd,
  stdio: "inherit",
});
const filenames = {
  darwin: "libquery_native.dylib",
  linux: "libquery_native.so",
  win32: "query_native.dll",
};
const filename = filenames[process.platform];
if (!filename) {
  throw new Error(`Unsupported native build platform: ${process.platform}`);
}
const addon = new URL("query-native.node", import.meta.url);
// Recreate the file so macOS does not reuse cached signature data for its inode.
rmSync(addon, { force: true });
copyFileSync(join(metadata.target_directory, "release", filename), addon);
