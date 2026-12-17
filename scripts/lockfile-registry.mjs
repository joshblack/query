// Rewrites package-lock.json `resolved` URLs from registry mirrors (such as
// Azure Artifacts feeds behind a local proxy) to registry.npmjs.org so the
// lockfile works for everyone. Integrity hashes are content-based and stay
// valid across hosts.
//
// Usage:
//   node scripts/lockfile-registry.mjs          rewrite package-lock.json
//   node scripts/lockfile-registry.mjs --check  exit 1 if any URL needs a rewrite

import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const NPMJS = "https://registry.npmjs.org/";
const MIRRORS = [
  /^http:\/\/registry\.npmjs\.org\//,
  /^https?:\/\/pkgs\.dev\.azure\.com\/[^/]+\/(?:[^/]+\/)?_packaging\/[^/]+\/npm\/registry\//,
  /^https?:\/\/[^/]+\.pkgs\.visualstudio\.com\/(?:[^/]+\/)?_packaging\/[^/]+\/npm\/registry\//,
  /^https?:\/\/packagefeedproxy\.microsoft\.io\/npm\//,
];

const check = process.argv.includes("--check");
const lockfilePath = fileURLToPath(new URL("../package-lock.json", import.meta.url));
const source = readFileSync(lockfilePath, "utf8");
const lockfile = JSON.parse(source);

const rewritten = [];
const unknown = [];
for (const [key, entry] of Object.entries(lockfile.packages ?? {})) {
  const resolved = entry.resolved;
  if (typeof resolved !== "string" || !/^https?:\/\//.test(resolved)) {
    continue;
  }
  if (resolved.startsWith(NPMJS)) {
    continue;
  }
  const mirror = MIRRORS.find((pattern) => {
    return pattern.test(resolved);
  });
  if (mirror === undefined) {
    unknown.push(`${key}: ${new URL(resolved).host}`);
    continue;
  }
  entry.resolved = resolved.replace(mirror, NPMJS);
  rewritten.push(key);
}

if (unknown.length > 0) {
  console.error(`Unrecognized registry hosts in package-lock.json:\n  ${unknown.join("\n  ")}`);
  process.exit(1);
}

if (check) {
  if (rewritten.length > 0) {
    console.error(
      `${rewritten.length} package-lock.json entries resolve outside ${NPMJS}. Run \`npm run lockfile:fix\`.`,
    );
    process.exit(1);
  }
  process.exit(0);
}

if (rewritten.length > 0) {
  const indent = source.match(/^\{\n(\s+)/)?.[1] ?? "  ";
  writeFileSync(lockfilePath, `${JSON.stringify(lockfile, null, indent)}\n`);
}
console.log(`Rewrote ${rewritten.length} resolved URLs to ${NPMJS}`);
