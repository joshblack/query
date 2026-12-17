import { readFileSync, readdirSync, writeFileSync } from "node:fs";

const mode = process.argv[2] ?? "--dry-run";
if (!["--dry-run", "--write", "--check"].includes(mode)) {
  throw new Error("Expected --dry-run, --write, or --check");
}

const fixtures = new URL("./fixtures/", import.meta.url);
for (const entry of readdirSync(fixtures, { withFileTypes: true }).toSorted((a, b) => {
  return a.name.localeCompare(b.name, "en");
})) {
  if (!entry.isDirectory()) {
    continue;
  }
  const directory = new URL(`${entry.name}/`, fixtures);
  const { query, args } = JSON.parse(readFileSync(new URL("query.json", directory), "utf8"));
  if (query !== "list_components" && query !== "list_project_components") {
    continue;
  }
  const output = new URL("output.json", directory);
  const original = readFileSync(output, "utf8");
  const rows = JSON.parse(original);
  const updated = rows.map((row) => {
    const moduleId = query === "list_components" ? args.module : row.moduleId;
    if (typeof moduleId !== "string" || !moduleId.startsWith("@") || !row.binding) {
      throw new Error(`Missing module placeholder or binding in ${entry.name}`);
    }
    return {
      ...row,
      id: `${moduleId}#${row.binding}`,
    };
  });
  if (JSON.stringify(rows) === JSON.stringify(updated)) {
    continue;
  }
  console.log(entry.name);
  if (mode === "--write") {
    writeFileSync(output, `${JSON.stringify(updated, null, 2)}\n`);
  } else if (mode === "--check") {
    process.exitCode = 1;
  }
}
