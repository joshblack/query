import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterAll, beforeAll, expect, test } from "vitest";

const packageDir = import.meta.dirname;
const fixture = path.join(packageDir, "../../crates/query/tests/fixtures/components-project");

function hostPackage() {
  const { arch, platform } = process;
  if (platform === "linux") {
    return `query-linux-${arch}-gnu`;
  }
  if (platform === "win32") {
    return `query-win32-${arch}-msvc`;
  }
  return `query-${platform}-${arch}`;
}

const platformDir = path.join(packageDir, "..", hostPackage());
const supported = existsSync(platformDir) && existsSync(path.join(packageDir, "query.node"));

// npm sets `npm_*` variables for scripts. Drop them so nested npm commands don't
// inherit the workspace settings of the outer `npm test`.
const env = Object.fromEntries(
  Object.entries(process.env).filter(([key]) => {
    return !key.toLowerCase().startsWith("npm_");
  }),
);

function run(command: string, args: Array<string>, cwd: string) {
  return execFileSync(command, args, {
    cwd,
    env,
    encoding: "utf8",
    shell: process.platform === "win32",
  });
}

function pack(dir: string, destination: string) {
  // npm 12 keys the result by package name; older versions return an array.
  const [result] = Object.values(
    JSON.parse(run("npm", ["pack", "--json", "--pack-destination", destination], dir)),
  ) as Array<{ filename: string }>;
  return path.join(destination, result.filename);
}

let temp = "";
let project = "";

beforeAll(() => {
  if (!supported) {
    return;
  }
  temp = mkdtempSync(path.join(os.tmpdir(), "query-install-"));

  // Stage the platform package the same way the publish workflow does: its
  // manifest plus the binary built for this host.
  const staged = path.join(temp, "platform");
  mkdirSync(staged);
  copyFileSync(path.join(platformDir, "package.json"), path.join(staged, "package.json"));
  copyFileSync(path.join(packageDir, "query.node"), path.join(staged, "query.node"));

  const tarballs = [pack(packageDir, temp), pack(staged, temp)];

  project = path.join(temp, "project");
  mkdirSync(project);
  run("npm", ["init", "--yes"], project);
  run(
    "npm",
    ["install", "--offline", "--no-audit", "--no-fund", "--no-package-lock", ...tarballs],
    project,
  );
}, 120_000);

afterAll(() => {
  if (temp) {
    rmSync(temp, {
      recursive: true,
      force: true,
    });
  }
});

test.runIf(supported)("installs without a local binary and loads the platform package", () => {
  expect(existsSync(path.join(project, "node_modules/@joshblack/query/query.node"))).toBe(false);
  expect(existsSync(path.join(project, `node_modules/@joshblack/${hostPackage()}/query.node`))).toBe(
    true,
  );

  const script = `
    const { queryProject } = require("@joshblack/query");
    queryProject(${JSON.stringify(fixture)}, { query: "workspaces" }).then((result) => {
      console.log(JSON.stringify(result.data.rows.length));
    });
  `;
  expect(Number(run("node", ["-e", script], project))).toBeGreaterThan(0);
});

test.runIf(supported)("exposes named exports to ESM consumers", () => {
  const script = `
    import { nodeParents, queryProject } from "@joshblack/query";
    console.log(typeof queryProject, typeof nodeParents);
  `;
  expect(run("node", ["--input-type=module", "-e", script], project).trim()).toBe(
    "function function",
  );
});
