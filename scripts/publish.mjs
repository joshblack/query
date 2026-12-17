// Publishes the platform packages and then the packages that depend on them:
//
//   packages/query-<platform>      then  @joshblack/query      (query.node)
//   packages/query-cli-<platform>  then  @joshblack/query-cli  (query or query.exe)
//
// Each platform package needs its binary. Pass --bindings with a directory of
// bindings-<platform> folders, which is the layout of the publish workflow's
// artifacts. Each folder has query.node and the CLI executable (query, or
// query.exe on Windows):
//
//   artifacts/
//     bindings-darwin-arm64/query.node
//     bindings-darwin-arm64/query
//     bindings-win32-x64-msvc/query.node
//     bindings-win32-x64-msvc/query.exe
//     ...
//
//   gh run download <run-id> --pattern 'bindings-*' --dir artifacts
//   node scripts/publish.mjs --bindings artifacts --dry-run
//
// Options:
//   --bindings <dir>    copy binaries from <dir>/bindings-<platform>/
//   --stage             stage packages for npm approval instead of publishing
//   --dry-run           preview the publish or staging command
//   --provenance        attach npm provenance (CI only)
//   --verify-published  check that all versions are live and match this Actions run's commit
//
// Versions that are already on npm are skipped, so a partial publish can be
// re-run. package.json and LICENSE copies are restored when the script exits.

import { execFileSync, spawnSync } from "node:child_process";
import {
  appendFileSync,
  chmodSync,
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
    stage: {
      type: "boolean",
      default: false,
    },
    provenance: {
      type: "boolean",
      default: false,
    },
    "verify-published": {
      type: "boolean",
      default: false,
    },
  },
});

// Always publish to npm, even when the local npm config points at a mirror.
const registry = "https://registry.npmjs.org/";
const root = fileURLToPath(new URL("..", import.meta.url));
const packages = join(root, "packages");

function readManifest(dir) {
  const path = join(dir, "package.json");
  const source = readFileSync(path, "utf8");
  return {
    path,
    source,
    manifest: JSON.parse(source),
  };
}

// Matches the platform part of a directory name, like `darwin-arm64` in
// `query-darwin-arm64` or `query-cli-darwin-arm64`.
const platformPattern = /^(darwin|linux|win32)-/;

function platformPackages(prefix, binary) {
  return readdirSync(packages)
    .filter((entry) => {
      return entry.startsWith(prefix) && platformPattern.test(entry.slice(prefix.length));
    })
    .toSorted()
    .map((entry) => {
      const dir = join(packages, entry);
      const platform = entry.slice(prefix.length);
      return {
        dir,
        platform,
        binary: binary(platform),
        ...readManifest(dir),
      };
    });
}

const groups = [
  {
    dir: join(packages, "query"),
    platforms: platformPackages("query-", () => {
      return "query.node";
    }),
    executable: false,
  },
  {
    dir: join(packages, "query-cli"),
    platforms: platformPackages("query-cli-", (platform) => {
      return platform.startsWith("win32-") ? "query.exe" : "query";
    }),
    executable: true,
  },
].map((group) => {
  return {
    ...group,
    ...readManifest(group.dir),
  };
});

const releasePackages = [
  ...groups.flatMap(({ platforms }) => {
    return platforms;
  }),
  ...groups,
];

if (options["verify-published"]) {
  const { GITHUB_SERVER_URL, GITHUB_REPOSITORY, GITHUB_SHA } = process.env;
  if (!GITHUB_SERVER_URL || !GITHUB_REPOSITORY || !GITHUB_SHA) {
    throw new Error("--verify-published requires the GitHub Actions repository and commit.");
  }
  const repository = `${GITHUB_SERVER_URL}/${GITHUB_REPOSITORY}`;
  const problems = await Promise.all(
    releasePackages.map(({ manifest }) => {
      return checkPublishedSource(manifest, repository, GITHUB_SHA);
    }),
  );
  const failures = problems.filter(Boolean);
  if (failures.length > 0) {
    console.error(`Cannot finalize the GitHub release:\n  ${failures.join("\n  ")}`);
    console.error("Resume or retry the original publish run instead of starting a new run.");
    process.exit(1);
  }
  process.exit(0);
}

async function registryJson(path) {
  const url = new URL(registry);
  url.pathname = path;
  const response = await fetch(url, {
    redirect: "error",
    signal: AbortSignal.timeout(15_000),
  });
  if (response.status === 404) {
    return null;
  }
  if (!response.ok) {
    throw new Error(`npm returned HTTP ${response.status} for ${url}`);
  }
  return response.json();
}

async function checkPublishedSource({ name, version }, repository, commit) {
  const spec = `${name}@${version}`;
  const published = await registryJson(
    `/${encodeURIComponent(name)}/${encodeURIComponent(version)}`,
  );
  if (published?.name !== name || published.version !== version) {
    return `${spec} is not yet live on npm.`;
  }
  const url = published.dist?.attestations?.url;
  const result = url ? await registryJson(new URL(url).pathname) : null;
  const matches = result?.attestations?.some(({ predicateType, bundle }) => {
    if (predicateType !== "https://slsa.dev/provenance/v1" || !bundle?.dsseEnvelope?.payload) {
      return false;
    }
    const statement = JSON.parse(
      Buffer.from(bundle.dsseEnvelope.payload, "base64").toString("utf8"),
    );
    return statement.predicate?.buildDefinition?.resolvedDependencies?.some(({ uri, digest }) => {
      return uri?.startsWith(`git+${repository}@`) && digest?.gitCommit === commit;
    });
  });
  return matches ? null : `${spec} has no npm provenance for ${repository}@${commit}.`;
}

const errors = [];
for (const group of groups) {
  if (group.platforms.length === 0) {
    errors.push(`No platform packages found for ${group.manifest.name} in ${packages}`);
  }
  for (const { dir, platform, binary, manifest } of group.platforms) {
    const destination = join(dir, binary);
    if (options.bindings !== undefined) {
      const source = join(options.bindings, `bindings-${platform}`, binary);
      if (existsSync(source)) {
        copyFileSync(source, destination);
      }
    }
    if (!existsSync(destination)) {
      errors.push(`${manifest.name} is missing ${destination}`);
    } else if (group.executable && !platform.startsWith("win32-")) {
      // Artifacts do not keep file modes, and npm packs the mode we set here.
      chmodSync(destination, 0o755);
    }
    if (manifest.version !== group.manifest.version) {
      errors.push(
        `${manifest.name}@${manifest.version} does not match ${group.manifest.name}@${group.manifest.version}`,
      );
    }
  }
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
      "--prefer-online",
      "--json",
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
    const published = JSON.parse(result.stdout.trim() || "null");
    return Array.isArray(published) ? published.includes(version) : published === version;
  }
  if (result.stderr?.includes("E404")) {
    return false;
  }
  throw new Error(
    `Could not check whether ${name}@${version} is published on ${registry}:\n${result.error ?? result.stderr}`,
  );
}

let stagedVersions;
let pendingApproval = false;

function publish(dir, name, version) {
  if (isPublished(name, version)) {
    console.log(`Skipping ${name}@${version}, it is already published`);
    return;
  }
  if (options.stage && !options["dry-run"]) {
    pendingApproval = true;
    stagedVersions ??= new Set(
      JSON.parse(
        execFileSync("npm", ["stage", "list", "--json", "--registry", registry], {
          encoding: "utf8",
        }),
      ).map(({ packageName, version: stagedVersion }) => {
        return `${packageName}@${stagedVersion}`;
      }),
    );
    if (stagedVersions.has(`${name}@${version}`)) {
      console.log(`Skipping ${name}@${version}, it is already staged`);
      return;
    }
  }
  const args = options.stage ? ["stage", "publish"] : ["publish"];
  args.push(dir, "--access", "public", "--registry", registry);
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

const licenses = groups
  .flatMap((group) => {
    return [
      group.dir,
      ...group.platforms.map(({ dir }) => {
        return dir;
      }),
    ];
  })
  .map((dir) => {
    return join(dir, "LICENSE");
  });

try {
  for (const license of licenses) {
    copyFileSync(join(root, "LICENSE"), license);
  }

  // The platform packages are added as optional dependencies at publish time
  // so that local and CI installs do not depend on them being published.
  for (const group of groups) {
    const optionalDependencies = {};
    for (const { manifest } of group.platforms) {
      optionalDependencies[manifest.name] = manifest.version;
    }
    writeFileSync(
      group.path,
      `${JSON.stringify(
        {
          ...group.manifest,
          optionalDependencies,
        },
        null,
        2,
      )}\n`,
    );
  }

  for (const { dir, manifest } of releasePackages) {
    publish(dir, manifest.name, manifest.version);
  }
} finally {
  for (const group of groups) {
    writeFileSync(group.path, group.source);
  }
  for (const license of licenses) {
    rmSync(license, {
      force: true,
    });
  }
}

if (options.stage && process.env.GITHUB_OUTPUT) {
  appendFileSync(process.env.GITHUB_OUTPUT, `pending-approval=${pendingApproval}\n`);
}
