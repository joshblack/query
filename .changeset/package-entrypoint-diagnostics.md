---
"@joshblack/query": minor
"@joshblack/query-cli": minor
---

`listPackageEntrypointExports` rows have a `resolution` field. Exports it can't resolve appear as `unresolved` rows with a `reason` instead of failing the query, so every page is full. Unresolvable entrypoints are reported in `diagnostics`, non-module entrypoint targets are skipped, and dependencies of pnpm-installed packages resolve
