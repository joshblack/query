import { createRequire } from "node:module";
import path from "node:path";
import { expect, test } from "vitest";
import type * as Native from "./index.js";

const require = createRequire(import.meta.url);
const { nodeParents, queryProject } = require("./index.cjs") as typeof Native;

function fixture(name: string) {
  return path.join(import.meta.dirname, "../../crates/query/tests/fixtures", name);
}

// Results are typed as `unknown`; these tests assert their shape at runtime.
type Row = Record<string, any>;

interface Data {
  rows: Array<Row>;
  props: Array<Row>;
  totalRows: number;
  [key: string]: any;
}

async function query(root: string, request: Native.QueryRequest): Promise<{ data: Data }> {
  return queryProject(root, request) as Promise<{ data: Data }>;
}

test("ranks JSX reuse and filters the splash zone by degree before paging", async () => {
  const root = fixture("component-splash-zone");
  const { data: reuse } = await query(root, {
    query: "component-reuse",
    page: 1,
    pageSize: 1,
  });
  expect(reuse.rows[0]).toStrictEqual({
    binding: "Button",
    package: "@fixture/ui",
    consumers: 3,
    renderSites: 4,
  });
  const { data: impact } = await query(root, {
    query: "component-impact",
    target: "Button",
    package: "@fixture/ui",
    prop: "size",
    filter: "degree:2",
    page: 2,
    pageSize: 1,
  });
  expect(impact.totalRows).toBe(2);
  expect(impact.rows[0].binding).toBe("Possible");
  expect(impact.rows[0].evidence).toBe("possible-downstream");
});

test("links a used package export to its transitive component consumers", async () => {
  const root = fixture("package-export-dependents");
  const selection = {
    package: "@fixture/ui",
    version: "1.2.0",
  };
  const { data: entrypoints } = await query(root, {
    ...selection,
    query: "used-package-entrypoints",
  });
  expect(entrypoints.rows).toStrictEqual([{ subpath: "./controls" }]);
  const { data: exports } = await query(root, {
    ...selection,
    ...entrypoints.rows[0],
    query: "used-package-exports",
    filter: "binding:Button",
  });
  expect(exports.totalRows).toBe(1);
  const { data: dependents } = await query(root, {
    ...selection,
    query: "package-export-dependents",
    subpath: exports.rows[0].subpath,
    imported: exports.rows[0].binding,
    filter: "kind:component",
  });
  expect(
    dependents.rows.map(({ modulePath }) => {
      return modulePath;
    }),
  ).toStrictEqual(["consumer.tsx", "packages/app/view.tsx"]);
});

test("links a component list to props by opaque ID", async () => {
  const root = fixture("props-wrapper");
  const { data: components } = await query(root, {
    query: "module-components",
    target: "input.tsx",
    page: 1,
    pageSize: 1,
  });
  expect(components.totalRows).toBe(1);
  expect(components.rows[0].id).toMatch(/^c_/);
  const { data: projectComponents } = await query(root, { query: "components" });
  expect(nodeParents(components.rows[0].id).moduleId).toBe(projectComponents.rows[0].moduleId);
  const {
    data: { props },
  } = await query(root, {
    query: "component-props",
    target: components.rows[0].id,
  });
  expect(
    props.map((row) => {
      return row.name;
    }),
  ).toStrictEqual(["label", "disabled"]);
});

test("opens source from a workspace module result", async () => {
  const root = fixture("workspace-modules");
  const { data } = await query(root, {
    query: "workspace-modules",
    target: "packages/t1",
  });
  const { data: module } = await query(root, {
    query: "module-source",
    target: data.rows[0].id,
  });
  expect(module.path).toBe(data.rows[0].path);
  expect(module.source.length).toBeGreaterThan(0);
  const { data: workspace } = await query(root, {
    query: "workspace",
    target: "packages/t1",
  });
  expect(nodeParents(data.rows[0].id).workspaceId).toBe(workspace.id);
});

test("lists components owned by a workspace", async () => {
  const { data } = await query(fixture("workspace-components"), {
    query: "workspace-components",
    target: "ui",
  });
  expect(data.totalRows).toBe(2);
  expect(
    data.rows.map((row) => {
      return [row.binding, row.spanPath];
    }),
  ).toStrictEqual([
    ["Button", "packages/ui/src/button.tsx"],
    ["Link", "packages/ui/src/link.tsx"],
  ]);
});

test("rejects invalid pagination", async () => {
  await expect(
    query(fixture("props-wrapper"), {
      query: "workspaces",
      page: 0,
    }),
  ).rejects.toThrow(/page must be positive/);
});

test("lists sorted imports across page boundaries", async () => {
  const root = fixture("import-resolution");
  const request = {
    query: "module-imports",
    target: "input.ts",
    pageSize: 2,
  } as const;
  const { data: first } = await query(root, { ...request, page: 1 });
  const { data: second } = await query(root, { ...request, page: 2 });
  expect(first.totalRows).toBe(4);
  expect(second.totalRows).toBe(4);
  expect(first.rows[0].modulePath).toBe("a.ts");
  expect(first.rows[0].spanPath).toBe("input.ts");
  expect(
    [first, second].map(({ rows }) => {
      return rows.map(({ specifier }) => {
        return specifier;
      });
    }),
  ).toStrictEqual([
    ["./a.js", "./dir"],
    ["@src/z", "fixture-package/feature"],
  ]);
});

test("reports the file that declares an imported prop", async () => {
  const {
    data: { props },
  } = await query(fixture("props-composed"), {
    query: "component-props",
    target: "input.tsx#T",
  });
  expect(
    new Set(
      props.map((prop) => {
        return prop.spanPath;
      }),
    ),
  ).toStrictEqual(new Set(["base.ts", "input.tsx"]));
});

test("filters and counts matches before paging", async () => {
  const root = fixture("import-resolution");
  const { data } = await query(root, {
    query: "module-imports",
    target: "input.ts",
    filter: 'specifier:"./" import-kind:VALUE',
    page: 2,
    pageSize: 1,
  });
  expect(data.totalRows).toBe(2);
  expect(
    data.rows.map((row) => {
      return row.specifier;
    }),
  ).toStrictEqual(["./dir"]);
});

test("filters props by column or by free text", async () => {
  const root = fixture("props-composed");
  const { data } = await query(root, {
    query: "component-props",
    target: "input.tsx#T",
    filter: "type:boolean disabled",
  });
  expect(data.type.kind).toBe("reference");
  expect(
    data.props.map((row) => {
      return row.name;
    }),
  ).toStrictEqual(["disabled"]);
  await expect(
    query(root, {
      query: "component-props",
      target: "input.tsx#T",
      filter: 'name:"disabled',
    }),
  ).rejects.toThrow(/Close the quote/);
});

test("filters resolved props with the same filter", async () => {
  const { data } = await query(fixture("props-resolved"), {
    query: "component-props",
    target: "input.tsx#T",
    filter: "name:label",
  });
  expect(data.props).toStrictEqual([]);
  expect(data.resolved.tsconfig).toBe("tsconfig.json");
  expect(
    data.resolved.props.map((prop: Row) => {
      return prop.name;
    }),
  ).toStrictEqual(["label"]);
});

test.each([
  ["description:visual", ["variant"]],
  ["deprecated:variant", ["danger"]],
  ["deprecated:deprecated", ["inactive"]],
  ["docdefault:medium", ["size"]],
  ["examples:save", ["onPress"]],
  ["see:primer.style", ["onPress"]],
  ["tags:@alpha", ["onPress"]],
])("filters props by their displayed JSDoc columns (%s)", async (filter, names) => {
  const { data } = await query(fixture("props-jsdoc"), {
    query: "component-props",
    target: "input.tsx#T",
    filter,
  });
  expect(
    data.props.map((row) => {
      return row.name;
    }),
  ).toStrictEqual(names);
  expect(data.props[0].jsdoc).toBeTruthy();
});
