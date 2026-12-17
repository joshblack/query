// Sets the version of each platform package (packages/query-*) to the
// version of @joshblack/query. Changesets only versions npm workspaces, and
// the platform packages are excluded from our workspaces.
//
// Usage:
//   node scripts/sync-platform-versions.mjs          update platform packages
//   node scripts/sync-platform-versions.mjs --check  exit 1 if any version differs

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const check = process.argv.includes("--check");
const packages = fileURLToPath(new URL("../packages", import.meta.url));
const { version } = JSON.parse(readFileSync(join(packages, "query", "package.json"), "utf8"));

const platforms = readdirSync(packages).filter((entry) => {
  return entry.startsWith("query-");
});
if (platforms.length === 0) {
  console.error(`No platform packages found in ${packages}`);
  process.exit(1);
}

const mismatched = [];
for (const platform of platforms) {
  const manifestPath = join(packages, platform, "package.json");
  const source = readFileSync(manifestPath, "utf8");
  const manifest = JSON.parse(source);
  if (manifest.version === version) {
    continue;
  }
  mismatched.push(`${manifest.name}@${manifest.version}`);
  if (!check) {
    writeFileSync(
      manifestPath,
      source.replace(`"version": "${manifest.version}"`, `"version": "${version}"`),
    );
  }
}

if (check && mismatched.length > 0) {
  console.error(
    `Platform packages do not match @joshblack/query@${version}: ${mismatched.join(", ")}. ` +
      "Run `node scripts/sync-platform-versions.mjs`.",
  );
  process.exit(1);
}
if (!check) {
  console.log(`Synced ${mismatched.length} platform packages to ${version}`);
}
