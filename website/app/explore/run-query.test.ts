import { createRequire } from "node:module";
import path from "node:path";
import type * as Native from "@joshblack/query";
import { expect, test } from "vitest";
import { runQuery, type QueryRequest } from "./run-query";

const native = createRequire(import.meta.url)("@joshblack/query") as typeof Native;

type Row = Record<string, any>;

interface Data {
  rows: Array<Row>;
  props: Array<Row>;
  totalRows: number;
  [key: string]: any;
}

function fixture(name: string) {
  return path.join(import.meta.dirname, "../../../crates/query/tests/fixtures", name);
}

async function query(root: string, request: QueryRequest) {
  const { data } = await runQuery(native, fixture(root), request);
  return data as Data;
}

test("filters the splash zone by degree before paging", async () => {
  const impact = await query("component-splash-zone", {
    query: "component-impact",
    target: "Button",
    package: "@fixture/ui",
    prop: "size",
    filter: "degree:2",
    page: 2,
    pageSize: 1,
  });
  expect(impact.totalRows).toBe(2);
  expect(impact.page).toBe(2);
  expect(impact.pageSize).toBe(1);
  expect(impact.rows[0].binding).toBe("Possible");
  expect(impact.rows[0].evidence).toBe("possible-downstream");
});

test("pages without a filter and keeps diagnostics out of the data", async () => {
  const result = await runQuery(native, fixture("component-splash-zone"), {
    query: "component-reuse",
    page: 1,
    pageSize: 1,
  });
  expect(result.diagnostics).toStrictEqual([]);
  expect(result.data).toStrictEqual({
    rows: [
      {
        binding: "Button",
        package: "@fixture/ui",
        consumers: 3,
        renderSites: 4,
      },
    ],
    totalRows: expect.any(Number),
    page: 1,
    pageSize: 1,
  });
});

test("filters package exports and dependents", async () => {
  const selection = {
    package: "@fixture/ui",
    version: "1.2.0",
  };
  const exports = await query("package-export-dependents", {
    ...selection,
    query: "used-package-exports",
    subpath: "./controls",
    filter: "binding:Button",
  });
  expect(exports.totalRows).toBe(1);
  const dependents = await query("package-export-dependents", {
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

test("filters and counts matches before paging", async () => {
  const data = await query("import-resolution", {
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

test("rejects invalid paging when it filters", async () => {
  await expect(
    query("import-resolution", {
      query: "module-imports",
      target: "input.ts",
      filter: "a",
      page: 0,
    }),
  ).rejects.toThrow(/page must be positive/);
});

test("filters props by column or by free text", async () => {
  const data = await query("props-composed", {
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
    query("props-composed", {
      query: "component-props",
      target: "input.tsx#T",
      filter: 'name:"disabled',
    }),
  ).rejects.toThrow(/Close the quote/);
});

test("filters resolved props with the same filter", async () => {
  const data = await query("props-resolved", {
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
  const data = await query("props-jsdoc", {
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
