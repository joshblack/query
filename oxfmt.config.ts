import { defineConfig } from "oxfmt";

export default defineConfig({
  // Fixture sources are inputs to our tests, and their expected output
  // includes source positions, so we leave their formatting alone.
  ignorePatterns: [
    "crates/{query,query-cli}/tests/fixtures/**/*.{js,jsx,ts,tsx,mjs,cjs,mts,cts}",
  ],
  overrides: [
    {
      files: ["crates/query/tests/fixtures/**/*.json"],
      options: {
        printWidth: 1,
      },
    },
  ],
});
