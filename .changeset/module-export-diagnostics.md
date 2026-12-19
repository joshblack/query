---
"@joshblack/query": minor
"@joshblack/query-cli": minor
---

`listModuleExports` and `listWorkspaceEntrypointExports` rows have a `resolution` field. Exports they can't resolve appear as `unresolved` rows with a `reason` and in `diagnostics`, instead of failing the query.
