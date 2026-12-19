const { existsSync } = require("node:fs");
const { join } = require("node:path");

const supportedPackages = new Set([
  "@joshblack/query-darwin-arm64",
  "@joshblack/query-linux-arm64-gnu",
  "@joshblack/query-linux-x64-gnu",
  "@joshblack/query-win32-arm64-msvc",
  "@joshblack/query-win32-x64-msvc",
]);

function isMusl() {
  const report = process.report.getReport();
  return report.header.glibcVersionRuntime === undefined;
}

function platformPackage() {
  const { arch, platform } = process;
  if (platform === "linux") {
    return `@joshblack/query-linux-${arch}-${isMusl() ? "musl" : "gnu"}`;
  }
  if (platform === "win32") {
    return `@joshblack/query-win32-${arch}-msvc`;
  }
  return `@joshblack/query-${platform}-${arch}`;
}

function load() {
  // Local builds from `npm run build` take precedence over published binaries.
  const local = join(__dirname, "query.node");
  if (existsSync(local)) {
    return require(local);
  }

  const name = platformPackage();
  if (!supportedPackages.has(name)) {
    throw new Error(
      `@joshblack/query does not support this platform. It expects the platform package ${name}, ` +
        `which is not published. Supported platform packages: ${[...supportedPackages].join(", ")}.`,
    );
  }

  try {
    return require(name);
  } catch (error) {
    throw new Error(
      `@joshblack/query could not load its platform package ${name}. ` +
        "Make sure optional dependencies are installed (for example, run `npm install --include=optional`).",
      {
        cause: error,
      },
    );
  }
}

const binding = load();

// Assign each export by name so Node's CommonJS export analysis exposes them as
// named exports to ESM consumers (`import { listWorkspaces } from "@joshblack/query"`).
exports.componentProps = binding.componentProps;
exports.componentRender = binding.componentRender;
exports.listComponentDependencies = binding.listComponentDependencies;
exports.listComponentExportCandidates = binding.listComponentExportCandidates;
exports.listComponentImpact = binding.listComponentImpact;
exports.listComponentImpacts = binding.listComponentImpacts;
exports.listComponentReuse = binding.listComponentReuse;
exports.listStyleImpact = binding.listStyleImpact;
exports.listStyleSelectors = binding.listStyleSelectors;
exports.listModuleComponents = binding.listModuleComponents;
exports.listModuleDependencies = binding.listModuleDependencies;
exports.listModuleExportDependents = binding.listModuleExportDependents;
exports.listModuleExports = binding.listModuleExports;
exports.listModuleImports = binding.listModuleImports;
exports.listPackageDependents = binding.listPackageDependents;
exports.listPackageEntrypointExports = binding.listPackageEntrypointExports;
exports.listPackageEntrypoints = binding.listPackageEntrypoints;
exports.listPackageExportDependents = binding.listPackageExportDependents;
exports.listPackageExportImpact = binding.listPackageExportImpact;
exports.listPackageImportDependents = binding.listPackageImportDependents;
exports.listPackages = binding.listPackages;
exports.listPackageUsage = binding.listPackageUsage;
exports.listProjectComponents = binding.listProjectComponents;
exports.listUsedPackageEntrypoints = binding.listUsedPackageEntrypoints;
exports.listUsedPackageExports = binding.listUsedPackageExports;
exports.listWorkspaceComponents = binding.listWorkspaceComponents;
exports.listWorkspaceDependencies = binding.listWorkspaceDependencies;
exports.listWorkspaceEntrypointExportDependents = binding.listWorkspaceEntrypointExportDependents;
exports.listWorkspaceEntrypointExports = binding.listWorkspaceEntrypointExports;
exports.listWorkspaceEntrypoints = binding.listWorkspaceEntrypoints;
exports.listWorkspaceModules = binding.listWorkspaceModules;
exports.listWorkspacePackages = binding.listWorkspacePackages;
exports.listWorkspaces = binding.listWorkspaces;
exports.lookupWorkspace = binding.lookupWorkspace;
exports.moduleSource = binding.moduleSource;
exports.nodeParents = binding.nodeParents;
