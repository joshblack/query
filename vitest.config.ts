import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    projects: [
      "packages/*",
      "!packages/query-darwin-*",
      "!packages/query-linux-*",
      "!packages/query-win32-*",
      "!packages/query-cli-*",
      "website",
    ],
  },
});
