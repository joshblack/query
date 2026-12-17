import { expect, test } from "vitest";
import { parseSort, sortRows } from "./sort";

function column(rows: ReadonlyArray<Record<string, unknown>>, key: string) {
  return rows.map((row) => {
    return row[key];
  });
}

test("parses column:direction and rejects anything else", () => {
  expect(parseSort("usedBy:desc")).toEqual({
    column: "usedBy",
    direction: "desc",
  });
  expect(() => {
    return parseSort("usedBy");
  }).toThrow("Sort by column:asc or column:desc.");
  expect(() => {
    return parseSort("usedBy:up");
  }).toThrow();
});

test("sorts numbers numerically and strings naturally", () => {
  const rows = [
    { n: 10, s: "item10" },
    { n: 9, s: "Item9" },
    { n: 100, s: "item100" },
  ];
  expect(column(sortRows(rows, parseSort("n:asc")), "n")).toEqual([9, 10, 100]);
  expect(column(sortRows(rows, parseSort("s:desc")), "s")).toEqual(["item100", "item10", "Item9"]);
});

test("keeps rows without a value last in both directions", () => {
  const rows = [{ name: undefined }, { name: "b" }, { name: null }, { name: "a" }];
  expect(column(sortRows(rows, parseSort("name:asc")), "name")).toEqual([
    "a",
    "b",
    undefined,
    null,
  ]);
  expect(column(sortRows(rows, parseSort("name:desc")), "name")).toEqual([
    "b",
    "a",
    undefined,
    null,
  ]);
});

test("sorts the module column by module path or path", () => {
  const rows = [{ path: "src/b.ts" }, { modulePath: "src/a.ts" }];
  expect(sortRows(rows, parseSort("module:asc"))).toEqual([
    { modulePath: "src/a.ts" },
    { path: "src/b.ts" },
  ]);
});
