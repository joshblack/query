import { execFileSync, spawnSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
} from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterAll, beforeAll, expect, test } from "vitest";

const packageDir = import.meta.dirname;
const fixture = path.join(packageDir, "../../crates/query/tests/fixtures/workspaces-package-json");
const executable = process.platform === "win32" ? "query.exe" : "query";

function hostPackage() {
  const { arch, platform } = process;
  if (platform === "linux") {
    return `query-cli-linux-${arch}-gnu`;
  }
  if (platform === "win32") {
    return `query-cli-win32-${arch}-msvc`;
  }
  return `query-cli-${platform}-${arch}`;
}

const platformDir = path.join(packageDir, "..", hostPackage());
const supported = existsSync(platformDir) && existsSync(path.join(packageDir, executable));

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

function query(args: Array<string>) {
  const bin = path.join(project, "node_modules", ".bin", "query");
  return spawnSync(bin, args, {
    cwd: project,
    env,
    encoding: "utf8",
    shell: process.platform === "win32",
  });
}

beforeAll(() => {
  if (!supported) {
    return;
  }
  temp = mkdtempSync(path.join(os.tmpdir(), "query-cli-install-"));

  // Stage the platform package the same way the publish script does: its
  // manifest plus the executable built for this host.
  const staged = path.join(temp, "platform");
  mkdirSync(staged);
  copyFileSync(path.join(platformDir, "package.json"), path.join(staged, "package.json"));
  copyFileSync(path.join(packageDir, executable), path.join(staged, executable));
  chmodSync(path.join(staged, executable), 0o755);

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

test.runIf(supported)("installs without a local binary and runs the platform executable", () => {
  expect(existsSync(path.join(project, "node_modules/@joshblack/query-cli", executable))).toBe(
    false,
  );
  expect(
    existsSync(path.join(project, `node_modules/@joshblack/${hostPackage()}`, executable)),
  ).toBe(true);

  const help = query(["--help"]);
  expect(help.status).toBe(0);
  expect(help.stdout).toContain("Usage: query");

  const workspaces = query(["--root", fixture, "workspace", "list"]);
  expect(workspaces.status).toBe(0);
  expect(
    JSON.parse(workspaces.stdout).rows.map((row: { name: string }) => {
      return row.name;
    }),
  ).toEqual(["t", "t1", "t2"]);
});

test.runIf(supported)("reports the version of the npm package", () => {
  const { version } = JSON.parse(readFileSync(path.join(packageDir, "package.json"), "utf8"));
  const result = query(["--version"]);
  expect(result.status).toBe(0);
  expect(result.stdout.trim()).toBe(`query-cli ${version}`);
});

test.runIf(supported)("forwards the exit code of the executable", () => {
  const result = query(["not-a-command"]);
  expect(result.status).toBe(2);
  expect(result.stderr).toContain("unrecognized subcommand 'not-a-command'");
});
