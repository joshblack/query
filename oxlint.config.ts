import { defineConfig } from "oxlint";

const plugins = [
  "typescript",
  "unicorn",
  "oxc",
  "import",
  "promise",
  "node",
  "react",
  "jsx-a11y",
  "nextjs",
] as const;

export default defineConfig({
  plugins: [...plugins],
  categories: {
    correctness: "error",
    suspicious: "warn",
    perf: "warn",
  },
  env: {
    builtin: true,
    es2024: true,
  },
  ignorePatterns: [
    "crates/{query,query-cli}/tests/fixtures/**",
    "website/next-env.d.ts",
  ],
  rules: {
    curly: ["error", "all"],
    eqeqeq: ["error", "always"],
    "no-var": "error",
    "prefer-const": "error",
    "typescript/array-type": [
      "error",
      {
        default: "generic",
        readonly: "generic",
      },
    ],
    "typescript/consistent-type-imports": "error",
    "typescript/no-explicit-any": "warn",
    "import/no-duplicates": "error",
    "import/no-unassigned-import": [
      "warn",
      {
        allow: ["server-only", "**/*.css"],
      },
    ],
    "react/rules-of-hooks": "error",
    "react/exhaustive-deps": "warn",
    "react/jsx-key": "error",
    "react/react-in-jsx-scope": "off",
    // Our index-keyed lists are derived from static data and never reorder.
    "react/no-array-index-key": "off",
    // We prefer immutable updates over the micro-optimization this suggests.
    "oxc/no-map-spread": "off",
  },
  overrides: [
    {
      files: ["website/**"],
      env: {
        browser: true,
        node: true,
      },
    },
    {
      files: ["scripts/**", "packages/**", "crates/**/*.mjs", "*.config.ts"],
      env: {
        node: true,
      },
    },
    {
      files: ["**/*.test.*"],
      plugins: [...plugins, "vitest"],
      rules: {
        // Tests assert result shapes at runtime.
        "typescript/no-explicit-any": "off",
      },
    },
  ],
});
