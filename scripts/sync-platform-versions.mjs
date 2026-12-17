// Sets the version of each platform package to the version of the package
// that depends on it. Changesets only versions npm workspaces, and the
// platform packages are excluded from our workspaces.
//
//   packages/query-<platform>      follow  @joshblack/query
//   packages/query-cli-<platform>  follow  @joshblack/query-cli
//
// It also sets the version of the query-cli crate (in crates/query-cli/Cargo.toml
// and Cargo.lock) to the version of @joshblack/query-cli, since
// `query --version` reports the crate version.
//
// Usage:
//   node scripts/sync-platform-versions.mjs          update platform packages
//   node scripts/sync-platform-versions.mjs --check  exit 1 if any version differs

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const check = process.argv.includes("--check");
const root = fileURLToPath(new URL("..", import.meta.url));
const packages = join(root, "packages");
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

// Each pattern captures the text before and after the query-cli crate version.
const crateFiles = [
  {
    path: join(root, "crates", "query-cli", "Cargo.toml"),
    pattern: /^(\[package\]\nname = "query-cli"\nversion = ")([^"]+)(")/m,
  },
  {
    path: join(root, "Cargo.lock"),
    pattern: /^(\[\[package\]\]\nname = "query-cli"\nversion = ")([^"]+)(")/m,
  },
];
const { version: cliVersion } = JSON.parse(
  readFileSync(join(packages, "query-cli", "package.json"), "utf8"),
);
for (const { path, pattern } of crateFiles) {
  const source = readFileSync(path, "utf8");
  const match = pattern.exec(source);
  if (match === null) {
    console.error(`Could not find the query-cli crate version in ${path}`);
    process.exit(1);
  }
  if (match[2] === cliVersion) {
    continue;
  }
  mismatched.push(`query-cli@${match[2]} in ${path} (expected @joshblack/query-cli@${cliVersion})`);
  if (!check) {
    writeFileSync(path, source.replace(pattern, `$1${cliVersion}$3`));
    synced += 1;
  }
}

if (check && mismatched.length > 0) {
  console.error(
    `Versions do not match: ${mismatched.join(", ")}. ` +
      "Run `node scripts/sync-platform-versions.mjs`.",
  );
  process.exit(1);
}
if (!check) {
  console.log(`Synced ${synced} versions`);
}
