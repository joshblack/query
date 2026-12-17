// Publishes the platform packages (packages/query-*) and then @joshblack/query.
//
// Each platform package needs its query.node binding. Pass --bindings with a
// directory of bindings-<platform>/query.node folders, which is the layout of
// the publish workflow's artifacts:
//
//   gh run download <run-id> --pattern 'bindings-*' --dir artifacts
//   node scripts/publish.mjs --bindings artifacts --dry-run
//
// Options:
//   --bindings <dir>  copy bindings from <dir>/bindings-<platform>/query.node
//   --dry-run         run npm publish with --dry-run
//   --provenance      run npm publish with --provenance (CI only)
//
// Versions that are already on npm are skipped, so a partial publish can be
// re-run. package.json and LICENSE copies are restored when the script exits.

import { execFileSync, spawnSync } from "node:child_process";
import {
  copyFileSync,
  existsSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const { values: options } = parseArgs({
  options: {
    bindings: {
      type: "string",
    },
    "dry-run": {
      type: "boolean",
      default: false,
    },
    provenance: {
      type: "boolean",
      default: false,
    },
  },
});

// Always publish to npm, even when the local npm config points at a mirror.
const registry = "https://registry.npmjs.org/";
const root = fileURLToPath(new URL("..", import.meta.url));
const packages = join(root, "packages");
const main = join(packages, "query");
const mainManifestPath = join(main, "package.json");
const mainSource = readFileSync(mainManifestPath, "utf8");
const mainManifest = JSON.parse(mainSource);

const platforms = readdirSync(packages)
  .filter((entry) => {
    return entry.startsWith("query-");
  })
  .toSorted()
  .map((entry) => {
    const dir = join(packages, entry);
    const manifest = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    return {
      dir,
      platform: entry.slice("query-".length),
      manifest,
    };
  });

const errors = [];
for (const { dir, platform, manifest } of platforms) {
  if (options.bindings !== undefined) {
    const binding = join(options.bindings, `bindings-${platform}`, "query.node");
    if (existsSync(binding)) {
      copyFileSync(binding, join(dir, "query.node"));
    }
  }
  if (!existsSync(join(dir, "query.node"))) {
    errors.push(`${manifest.name} is missing ${join(dir, "query.node")}`);
  }
  if (manifest.version !== mainManifest.version) {
    errors.push(
      `${manifest.name}@${manifest.version} does not match @joshblack/query@${mainManifest.version}`,
    );
  }
}
if (platforms.length === 0) {
  errors.push(`No platform packages found in ${packages}`);
}
if (errors.length > 0) {
  console.error(`Cannot publish:\n  ${errors.join("\n  ")}`);
  process.exit(1);
}

function isPublished(name, version) {
  const result = spawnSync(
    "npm",
    [
      "view",
      `${name}@${version}`,
      "version",
      "--registry",
      registry,
      "--fetch-retries",
      "0",
      "--fetch-timeout",
      "30000",
    ],
    {
      encoding: "utf8",
    },
  );
  if (result.status === 0) {
    return true;
  }
  if (result.stderr.includes("E404")) {
    return false;
  }
  throw new Error(
    `Could not check whether ${name}@${version} is published on ${registry}:\n${result.stderr}`,
  );
}

function publish(dir, name, version) {
  if (isPublished(name, version)) {
    console.log(`Skipping ${name}@${version}, it is already published`);
    return;
  }
  const args = ["publish", dir, "--access", "public", "--registry", registry];
  if (options.provenance) {
    args.push("--provenance");
  }
  if (options["dry-run"]) {
    args.push("--dry-run");
  }
  execFileSync("npm", args, {
    cwd: root,
    stdio: "inherit",
  });
}

const licenses = [
  main,
  ...platforms.map(({ dir }) => {
    return dir;
  }),
].map((dir) => {
  return join(dir, "LICENSE");
});

try {
  for (const license of licenses) {
    copyFileSync(join(root, "LICENSE"), license);
  }

  // The platform packages are added as optional dependencies at publish time
  // so that local and CI installs do not depend on them being published.
  const optionalDependencies = {};
  for (const { manifest } of platforms) {
    optionalDependencies[manifest.name] = manifest.version;
  }
  writeFileSync(
    mainManifestPath,
    `${JSON.stringify(
      {
        ...mainManifest,
        optionalDependencies,
      },
      null,
      2,
    )}\n`,
  );

  for (const { dir, manifest } of platforms) {
    publish(dir, manifest.name, manifest.version);
  }
  publish(main, mainManifest.name, mainManifest.version);
} finally {
  writeFileSync(mainManifestPath, mainSource);
  for (const license of licenses) {
    rmSync(license, {
      force: true,
    });
  }
}
