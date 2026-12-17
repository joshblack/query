#!/usr/bin/env node

const { spawnSync } = require("node:child_process");
const { getBinaryPath } = require("../index.cjs");

let binary;
try {
  binary = getBinaryPath();
} catch (error) {
  console.error(error.message);
  process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), {
  stdio: "inherit",
});

if (result.error) {
  console.error(`@joshblack/query-cli could not run ${binary}: ${result.error.message}`);
  process.exit(1);
}

if (result.signal) {
  // Re-raise the signal so our parent sees the same termination as the binary.
  process.kill(process.pid, result.signal);
} else {
  process.exit(result.status ?? 1);
}
