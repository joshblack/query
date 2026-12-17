// Sets the version of each platform package to the version of the package
// that depends on it. Changesets only versions npm workspaces, and the
// platform packages are excluded from our workspaces.
//
//   packages/query-<platform>      follow  @joshblack/query
//   packages/query-cli-<platform>  follow  @joshblack/query-cli
//
// Usage:
//   node scripts/sync-platform-versions.mjs          update platform packages
//   node scripts/sync-platform-versions.mjs --check  exit 1 if any version differs

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const check = process.argv.includes("--check");
const packages = fileURLToPath(new URL("../packages", import.meta.url));
const entries = readdirSync(packages);

// Matches the platform part of a directory name, like `darwin-arm64` in
// `query-darwin-arm64` or `query-cli-darwin-arm64`.
const platformPattern = /^(darwin|linux|win32)-/;

const groups = [
  {
    main: "query",
    prefix: "query-",
  },
  {
    main: "query-cli",
    prefix: "query-cli-",
  },
];

let synced = 0;
const mismatched = [];
for (const { main, prefix } of groups) {
  const { name, version } = JSON.parse(readFileSync(join(packages, main, "package.json"), "utf8"));
  const platforms = entries.filter((entry) => {
    return entry.startsWith(prefix) && platformPattern.test(entry.slice(prefix.length));
  });
  if (platforms.length === 0) {
    console.error(`No platform packages found for ${name} in ${packages}`);
    process.exit(1);
  }

  for (const platform of platforms) {
    const manifestPath = join(packages, platform, "package.json");
    const source = readFileSync(manifestPath, "utf8");
    const manifest = JSON.parse(source);
    if (manifest.version === version) {
      continue;
    }
    mismatched.push(`${manifest.name}@${manifest.version} (expected ${name}@${version})`);
    if (!check) {
      writeFileSync(
        manifestPath,
        source.replace(`"version": "${manifest.version}"`, `"version": "${version}"`),
      );
      synced += 1;
    }
  }
}

if (check && mismatched.length > 0) {
  console.error(
    `Platform package versions do not match: ${mismatched.join(", ")}. ` +
      "Run `node scripts/sync-platform-versions.mjs`.",
  );
  process.exit(1);
}
if (!check) {
  console.log(`Synced ${synced} platform packages`);
}
