import { expect, test } from "vitest";
import { insertField, matchesFilter, parseFilter, suggestFields } from "./filter";

function matches(filter: string, row: object) {
  return matchesFilter(parseFilter(filter), row);
}

test("matches free text against any column but the span path", () => {
  const row = {
    binding: "Button",
    modulePath: "src/button.tsx",
    spanPath: "src/span.tsx",
  };
  expect(matches("butt", row)).toBe(true);
  expect(matches("BUTTON.TSX", row)).toBe(true);
  expect(matches("span", row)).toBe(false);
  expect(matches("", row)).toBe(true);
});

test("requires every term to match", () => {
  const row = {
    name: "disabled",
    type: "boolean",
  };
  expect(matches("type:boolean disabled", row)).toBe(true);
  expect(matches("type:boolean label", row)).toBe(false);
});

test("normalizes column names and aliases module paths", () => {
  const row = {
    importKind: "value",
    modulePath: "src/a.ts",
    path: "src/b.ts",
  };
  expect(matches("import-kind:VALUE", row)).toBe(true);
  expect(matches("import_kind:value", row)).toBe(true);
  expect(matches("module:a.ts", row)).toBe(true);
  expect(matches("modulepath:b.ts", row)).toBe(false);
  expect(matches("path:b.ts", row)).toBe(true);
});

test("matches numbers and objects by their JSON text and never matches null", () => {
  const row = {
    degree: 2,
    origin: {
      package: "react",
    },
    default: null,
  };
  expect(matches("degree:2", row)).toBe(true);
  expect(matches("origin:react", row)).toBe(true);
  expect(matches("default:null", row)).toBe(false);
});

test("keeps quoted whitespace, escapes, and colons in values", () => {
  expect(matches('name:"has space"', { name: "Has Space" })).toBe(true);
  expect(matches('name:"say \\"hi\\""', { name: 'say "hi"' })).toBe(true);
  expect(matches("see:https://primer.style", { see: "https://primer.style/button" })).toBe(true);
  expect(matches('"a:b"', { name: "a:b" })).toBe(true);
});

test("rejects an unclosed quote or an empty column value", () => {
  expect(() => {
    return parseFilter('name:"disabled');
  }).toThrow("Close the quote in the filter.");
  expect(() => {
    return parseFilter("name:");
  }).toThrow("Enter a value after name:.");
});

const fields = [
  {
    qualifier: "import-kind",
    label: "Import kind",
  },
  {
    qualifier: "module",
    label: "Module",
  },
  {
    qualifier: "binding",
    label: "Component",
  },
];

function qualifiers(input: string, caret = input.length) {
  return suggestFields(input, caret, fields)?.fields.map(({ qualifier }) => {
    return qualifier;
  });
}

test("suggests every field for an empty term", () => {
  expect(qualifiers("")).toEqual(["import-kind", "module", "binding"]);
  expect(qualifiers("module:x ")).toEqual(["import-kind", "module", "binding"]);
});

test("suggests fields by qualifier or label prefix", () => {
  expect(qualifiers("importk")).toEqual(["import-kind"]);
  expect(qualifiers("comp")).toEqual(["binding"]);
  expect(qualifiers("button")).toBeUndefined();
});

test("stops suggesting once the term has a column or is quoted", () => {
  expect(qualifiers("module:")).toBeUndefined();
  expect(qualifiers('name:"a ')).toBeUndefined();
  expect(qualifiers('name:"a \\" b" ')).toEqual(["import-kind", "module", "binding"]);
});

test("replaces the whole term at the caret with the chosen field", () => {
  const input = "button mod.tsx";
  const suggestions = suggestFields(input, 10, fields)!;
  expect(insertField(input, suggestions, fields[1])).toEqual({
    value: "button module:",
    caret: 14,
  });
});
