const { existsSync } = require("node:fs");
const { dirname, join } = require("node:path");

const supportedPackages = new Set([
  "@joshblack/query-cli-darwin-arm64",
  "@joshblack/query-cli-darwin-x64",
  "@joshblack/query-cli-linux-arm64-gnu",
  "@joshblack/query-cli-linux-x64-gnu",
  "@joshblack/query-cli-win32-arm64-msvc",
  "@joshblack/query-cli-win32-x64-msvc",
]);

const executable = process.platform === "win32" ? "query.exe" : "query";

function isMusl() {
  const report = process.report.getReport();
  return report.header.glibcVersionRuntime === undefined;
}

function platformPackage() {
  const { arch, platform } = process;
  if (platform === "linux") {
    return `@joshblack/query-cli-linux-${arch}-${isMusl() ? "musl" : "gnu"}`;
  }
  if (platform === "win32") {
    return `@joshblack/query-cli-win32-${arch}-msvc`;
  }
  return `@joshblack/query-cli-${platform}-${arch}`;
}

function getBinaryPath() {
  // Local builds from `npm run build` take precedence over published binaries.
  const local = join(__dirname, executable);
  if (existsSync(local)) {
    return local;
  }

  const name = platformPackage();
  if (!supportedPackages.has(name)) {
    throw new Error(
      `@joshblack/query-cli does not support this platform. It expects the platform package ${name}, ` +
        `which is not published. Supported platform packages: ${[...supportedPackages].join(", ")}.`,
    );
  }

  let packageDir;
  try {
    packageDir = dirname(require.resolve(`${name}/package.json`));
  } catch (error) {
    throw new Error(
      `@joshblack/query-cli could not find its platform package ${name}. ` +
        "Make sure optional dependencies are installed (for example, run `npm install --include=optional`).",
      {
        cause: error,
      },
    );
  }

  const binary = join(packageDir, executable);
  if (!existsSync(binary)) {
    throw new Error(
      `@joshblack/query-cli could not find ${executable} in its platform package ${name} at ${binary}. ` +
        "Try reinstalling @joshblack/query-cli.",
    );
  }
  return binary;
}

exports.getBinaryPath = getBinaryPath;
