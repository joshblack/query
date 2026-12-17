const assert = require("node:assert/strict");
const path = require("node:path");
const { test } = require("node:test");
const { nodeParents, queryProject } = require("./index.cjs");

function fixture(name) {
  return path.join(__dirname, "../../crates/query/tests/fixtures", name);
}

test("ranks JSX reuse and filters the splash zone by degree before paging", async () => {
  const root = fixture("component-splash-zone");
  const { data: reuse } = await queryProject(root, {
    query: "component-reuse",
    page: 1,
    pageSize: 1,
  });
  assert.deepEqual(reuse.rows[0], {
    binding: "Button",
    package: "@fixture/ui",
    consumers: 3,
    renderSites: 4,
  });
  const { data: impact } = await queryProject(root, {
    query: "component-impact",
    target: "Button",
    package: "@fixture/ui",
    prop: "size",
    filter: "degree:2",
    page: 2,
    pageSize: 1,
  });
  assert.equal(impact.totalRows, 2);
  assert.equal(impact.rows[0].binding, "Possible");
  assert.equal(impact.rows[0].evidence, "possible-downstream");
});

test("links a used package export to its transitive component consumers", async () => {
  const root = fixture("package-export-dependents");
  const selection = {
    package: "@fixture/ui",
    version: "1.2.0",
  };
  const { data: entrypoints } = await queryProject(root, {
    ...selection,
    query: "used-package-entrypoints",
  });
  assert.deepEqual(entrypoints.rows, [{ subpath: "./controls" }]);
  const { data: exports } = await queryProject(root, {
    ...selection,
    ...entrypoints.rows[0],
    query: "used-package-exports",
    filter: "binding:Button",
  });
  assert.equal(exports.totalRows, 1);
  const { data: dependents } = await queryProject(root, {
    ...selection,
    query: "package-export-dependents",
    subpath: exports.rows[0].subpath,
    imported: exports.rows[0].binding,
    filter: "kind:component",
  });
  assert.deepEqual(
    dependents.rows.map(({ modulePath }) => {
      return modulePath;
    }),
    ["consumer.tsx", "packages/app/view.tsx"],
  );
});

test("links a component list to props by opaque ID", async () => {
  const root = fixture("props-wrapper");
  const { data: components } = await queryProject(root, {
    query: "module-components",
    target: "input.tsx",
    page: 1,
    pageSize: 1,
  });
  assert.equal(components.totalRows, 1);
  assert.match(components.rows[0].id, /^c_/);
  const { data: projectComponents } = await queryProject(root, { query: "components" });
  assert.equal(nodeParents(components.rows[0].id).moduleId, projectComponents.rows[0].moduleId);
  const {
    data: { props },
  } = await queryProject(root, {
    query: "component-props",
    target: components.rows[0].id,
  });
  assert.deepEqual(
    props.map((row) => {
      return row.name;
    }),
    ["label", "disabled"],
  );
});

test("opens source from a workspace module result", async () => {
  const root = fixture("workspace-modules");
  const { data } = await queryProject(root, {
    query: "workspace-modules",
    target: "packages/t1",
  });
  const { data: module } = await queryProject(root, {
    query: "module-source",
    target: data.rows[0].id,
  });
  assert.equal(module.path, data.rows[0].path);
  assert.ok(module.source.length > 0);
  const { data: workspace } = await queryProject(root, {
    query: "workspace",
    target: "packages/t1",
  });
  assert.equal(nodeParents(data.rows[0].id).workspaceId, workspace.id);
});

test("lists components owned by a workspace", async () => {
  const { data } = await queryProject(fixture("workspace-components"), {
    query: "workspace-components",
    target: "ui",
  });
  assert.equal(data.totalRows, 2);
  assert.deepEqual(
    data.rows.map((row) => {
      return [row.binding, row.spanPath];
    }),
    [
      ["Button", "packages/ui/src/button.tsx"],
      ["Link", "packages/ui/src/link.tsx"],
    ],
  );
});

test("rejects invalid pagination", async () => {
  await assert.rejects(
    queryProject(fixture("props-wrapper"), {
      query: "workspaces",
      page: 0,
    }),
    /page must be positive/,
  );
});

test("lists sorted imports across page boundaries", async () => {
  const root = fixture("import-resolution");
  const request = {
    query: "module-imports",
    target: "input.ts",
    pageSize: 2,
  };
  const { data: first } = await queryProject(root, { ...request, page: 1 });
  const { data: second } = await queryProject(root, { ...request, page: 2 });
  assert.equal(first.totalRows, 4);
  assert.equal(second.totalRows, 4);
  assert.equal(first.rows[0].modulePath, "a.ts");
  assert.equal(first.rows[0].spanPath, "input.ts");
  assert.deepEqual(
    [first, second].map(({ rows }) => {
      return rows.map(({ specifier }) => {
        return specifier;
      });
    }),
    [
      ["./a.js", "./dir"],
      ["@src/z", "fixture-package/feature"],
    ],
  );
});

test("reports the file that declares an imported prop", async () => {
  const {
    data: { props },
  } = await queryProject(fixture("props-composed"), {
    query: "component-props",
    target: "input.tsx#T",
  });
  assert.deepEqual(
    new Set(
      props.map((prop) => {
        return prop.spanPath;
      }),
    ),
    new Set(["base.ts", "input.tsx"]),
  );
});

test("filters and counts matches before paging", async () => {
  const root = fixture("import-resolution");
  const { data } = await queryProject(root, {
    query: "module-imports",
    target: "input.ts",
    filter: 'specifier:"./" import-kind:VALUE',
    page: 2,
    pageSize: 1,
  });
  assert.equal(data.totalRows, 2);
  assert.deepEqual(
    data.rows.map((row) => {
      return row.specifier;
    }),
    ["./dir"],
  );
});

test("filters props by column or by free text", async () => {
  const root = fixture("props-composed");
  const { data } = await queryProject(root, {
    query: "component-props",
    target: "input.tsx#T",
    filter: "type:boolean disabled",
  });
  assert.equal(data.type.kind, "reference");
  assert.deepEqual(
    data.props.map((row) => {
      return row.name;
    }),
    ["disabled"],
  );
  await assert.rejects(
    queryProject(root, {
      query: "component-props",
      target: "input.tsx#T",
      filter: 'name:"disabled',
    }),
    /Close the quote/,
  );
});

test("filters resolved props with the same filter", async () => {
  const { data } = await queryProject(fixture("props-resolved"), {
    query: "component-props",
    target: "input.tsx#T",
    filter: "name:label",
  });
  assert.deepEqual(data.props, []);
  assert.equal(data.resolved.tsconfig, "tsconfig.json");
  assert.deepEqual(
    data.resolved.props.map((prop) => {
      return prop.name;
    }),
    ["label"],
  );
});

test("filters props by their displayed JSDoc columns", async () => {
  const root = fixture("props-jsdoc");
  const cases = [
    ["description:visual", ["variant"]],
    ["deprecated:variant", ["danger"]],
    ["deprecated:deprecated", ["inactive"]],
    ["docdefault:medium", ["size"]],
    ["examples:save", ["onPress"]],
    ["see:primer.style", ["onPress"]],
    ["tags:@alpha", ["onPress"]],
  ];
  for (const [filter, names] of cases) {
    const { data } = await queryProject(root, {
      query: "component-props",
      target: "input.tsx#T",
      filter,
    });
    assert.deepEqual(
      data.props.map((row) => {
        return row.name;
      }),
      names,
      filter,
    );
    assert.ok(data.props[0].jsdoc, filter);
  }
});
