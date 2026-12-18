import { globSync, readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { format } from "oxfmt";
import { parseSync } from "rolldown/utils";

const root = new URL("../", import.meta.url);
const signatures = new Map(
  [
    ["listWorkspaces listProjectComponents listComponentReuse listPackages", "root ?"],
    ["lookupWorkspace", "root workspace"],
    [
      "listWorkspaceModules listWorkspaceComponents listWorkspaceDependencies listWorkspacePackages listWorkspaceEntrypoints",
      "root workspace ?",
    ],
    ["listWorkspaceEntrypointExports", "root entrypoint ?"],
    ["listWorkspaceEntrypointExportDependents", "root entrypoint imported ?"],
    ["moduleSource", "root module"],
    [
      "listModuleImports listModuleExports listModuleDependencies listModuleComponents",
      "root module ?",
    ],
    ["listModuleExportDependents", "root module imported ?"],
    ["componentProps componentRender", "root component"],
    ["listComponentDependencies listComponentImpact", "root component ?"],
    ["listComponentExportCandidates", "root exportedName ?"],
    ["listComponentImpacts", "root components ?"],
    ["listStyleImpact", "root stylesheet selector ?"],
    [
      "listPackageEntrypoints listPackageDependents listUsedPackageEntrypoints listUsedPackageExports",
      "root name version ?",
    ],
    ["listPackageEntrypointExports", "root name version subpath ?"],
    [
      "listPackageImportDependents listPackageExportDependents listPackageExportImpact",
      "root name version subpath imported ?",
    ],
    ["nodeParents", "id"],
  ].flatMap(([names, fields]) => {
    return names.split(" ").map((name) => {
      return [name, fields.split(" ")];
    });
  }),
);
const queryCall = new RegExp(`\\b(?:${[...signatures.keys()].join("|")})\\s*\\(`);

function isBindingReceiver(node) {
  switch (node.type) {
    case "Identifier":
      return node.name === "native" || node.name === "query";
    case "ParenthesizedExpression":
      return isBindingReceiver(node.expression);
    case "AwaitExpression":
      return isBindingReceiver(node.argument);
    case "CallExpression":
      return node.callee.type === "Identifier" && ["native", "binding"].includes(node.callee.name);
    default:
      return false;
  }
}

function migrateCalls(path, source, direct) {
  const { program, comments, errors } = parseSync(path, source);
  if (errors.length > 0) {
    throw new Error(`${path}: ${errors[0].message}`);
  }
  const edits = [];
  function visit(node) {
    if (!node || typeof node !== "object") {
      return;
    }
    if (node.type === "CallExpression") {
      const { callee, arguments: args } = node;
      const name =
        callee.type === "Identifier" && direct
          ? callee.name
          : callee.type === "MemberExpression" &&
              !callee.computed &&
              isBindingReceiver(callee.object)
            ? callee.property.name
            : undefined;
      const signature = signatures.get(name);
      if (signature && !(args.length === 1 && args[0].type === "ObjectExpression")) {
        const [fields, optional] =
          signature.at(-1) === "?" ? [signature.slice(0, -1), 1] : [signature, 0];
        const unsupported = () => {
          throw new Error(`${path}: unsupported ${name} call at offset ${node.start}`);
        };
        if (
          args.length < fields.length ||
          args.length > fields.length + optional ||
          args.some((arg) => {
            return arg.type === "SpreadElement";
          }) ||
          comments.some((comment) => {
            return comment.start >= callee.end && comment.end < node.end;
          })
        ) {
          unsupported();
        }

        const text = (value) => {
          return source.slice(value.start, value.end);
        };
        const properties = fields.map((field, index) => {
          const value = text(args[index]);
          return field === value ? field : `${field}: ${value}`;
        });
        const options = args[fields.length];
        if (options?.type === "ObjectExpression") {
          for (const property of options.properties) {
            if (
              property.type !== "SpreadElement" &&
              (property.computed || fields.includes(property.key.name ?? property.key.value))
            ) {
              unsupported();
            }
            properties.push(text(property));
          }
        } else if (options?.type === "Identifier" && options.name !== "undefined") {
          properties.push(`...${options.name}`);
        } else if (options && text(options) !== "null" && text(options) !== "undefined") {
          unsupported();
        }
        edits.push({
          start: args[0].start,
          end: node.end - 1,
          replacement: `{\n${properties.join(",\n")},\n}`,
        });
      }
    }
    for (const child of Object.values(node)) {
      visit(child);
    }
  }
  visit(program);

  let end = source.length;
  for (const edit of edits.toSorted((a, b) => {
    return b.start - a.start;
  })) {
    if (edit.end > end) {
      throw new Error(`${path}: nested query calls require a manual edit`);
    }
    source = source.slice(0, edit.start) + edit.replacement + source.slice(edit.end);
    end = edit.start;
  }
  return source;
}

async function migrate(path, source) {
  if (!path.endsWith(".md")) {
    return migrateCalls(path, source, path.endsWith("query.test.mts"));
  }
  const snippets = [...source.matchAll(/^```([jt]sx?)\n([\s\S]*?)^```$/gm)].filter(([, , code]) => {
    return queryCall.test(code);
  });
  const replacements = await Promise.all(
    snippets.map(async ([fence, extension, code]) => {
      const snippet = `${path}.${extension}`;
      const migrated = migrateCalls(snippet, code, true);
      if (migrated === code) {
        return [fence, fence];
      }
      const { code: formatted, errors } = await format(snippet, migrated);
      if (errors.length > 0) {
        throw new Error(`${snippet}: ${errors[0].message}`);
      }
      return [fence, `\`\`\`${extension}\n${formatted}\`\`\``];
    }),
  );
  for (const [fence, replacement] of replacements) {
    source = source.replace(fence, () => {
      return replacement;
    });
  }
  return source;
}

const [mode, ...rest] = process.argv.slice(2);
if (!["--dry-run", "--write", "--check"].includes(mode) || rest.length !== 0) {
  throw new Error("Usage: node scripts/migrate-query-options.mjs --dry-run|--write|--check");
}

// Keep released changelogs, CLI examples, and the website's own wrappers out of the migration.
const paths = globSync(
  [
    "README.md",
    "packages/query/README.md",
    "packages/query/docs/**/*.md",
    "packages/query/query.test.mts",
    "website/app/explore/{native,run-query,run-query.test}.ts",
  ],
  { cwd: fileURLToPath(root) },
).toSorted();
const changes = (
  await Promise.all(
    paths.map(async (path) => {
      const url = new URL(path, root);
      const source = readFileSync(url, "utf8");
      const migrated = await migrate(path, source);
      return source === migrated ? undefined : [path, url, migrated];
    }),
  )
).filter(Boolean);
for (const [path, url, migrated] of changes) {
  console.log(path);
  if (mode === "--write") {
    writeFileSync(url, migrated);
  }
}
if (mode === "--check" && changes.length > 0) {
  process.exitCode = 1;
}
