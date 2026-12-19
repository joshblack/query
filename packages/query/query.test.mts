import { mkdtempDisposableSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import path from "node:path";
import { expect, test } from "vitest";
import type * as Native from "./index.js";

const require = createRequire(import.meta.url);
const native = require("./index.cjs") as typeof Native;
const {
  componentProps,
  componentRender,
  listComponentExportCandidates,
  listComponentImpact,
  listComponentImpacts,
  listComponentReuse,
  listModuleComponents,
  listModuleExportDependents,
  listModuleExports,
  listModuleImports,
  listPackageEntrypointExports,
  listPackageExportDependents,
  listPackageExportImpact,
  listPackageUsage,
  listProjectComponents,
  listStyleImpact,
  listStyleSelectors,
  listUsedPackageEntrypoints,
  listUsedPackageExports,
  listWorkspaceComponents,
  listWorkspaceEntrypointExportDependents,
  listWorkspaceEntrypointExports,
  listWorkspaceModules,
  listWorkspaces,
  lookupWorkspace,
  moduleSource,
  nodeParents,
} = native;

function fixture(name: string) {
  return path.join(import.meta.dirname, "../../crates/query/tests/fixtures", name);
}

test("exports every binding function by name", () => {
  const binding = require("./query.node") as Record<string, unknown>;
  const declared = [
    ...readFileSync(path.join(import.meta.dirname, "index.d.ts"), "utf8").matchAll(
      /export declare function (\w+)\(/g,
    ),
  ].map(([, name]) => {
    return name;
  });
  expect(new Set(Object.keys(native))).toStrictEqual(new Set(declared));
  expect(Object.keys(native)).toHaveLength(declared.length);
  for (const name of declared) {
    expect(native[name as keyof typeof native]).toBe(binding[name]);
  }
});

test("requires named inputs for both queries and ID lookups", () => {
  const root = fixture("workspace-modules");
  expect(() => {
    Reflect.apply(listWorkspaces, undefined, [root]);
  }).toThrow("Missing field `root`");
  expect(() => {
    Reflect.apply(nodeParents, undefined, ["w_OxtEyuHeqVA"]);
  }).toThrow("Missing field `id`");
  expect(() => {
    Reflect.apply(lookupWorkspace, undefined, [{ root }]);
  }).toThrow("Missing field `workspace`");
});

test("traces exports by module or public workspace entrypoint", async () => {
  const root = fixture("workspace-export-impact");
  const [module, entrypoint] = await Promise.all([
    listModuleExportDependents({
      root,
      module: "packages/lib/index.ts",
      imported: "formatValue",
      page: 1,
      pageSize: 1,
    }),
    listWorkspaceEntrypointExportDependents({
      root,
      entrypoint: "@fixture/tools#./alternate",
      imported: "formatValue",
    }),
  ]);
  expect(module.totalRows).toBe(5);
  expect(entrypoint.rows).toHaveLength(1);
  expect(entrypoint.rows[0]?.path).toBe("packages/app/alternate.ts");
  expect(module.rows).toStrictEqual(entrypoint.rows);
});

test("reports skipped consumers on both export trace pages", async () => {
  using root = mkdtempDisposableSync(path.join(tmpdir(), "query-export-diagnostics-"));
  writeFileSync(
    path.join(root.path, "package.json"),
    JSON.stringify({
      name: "fixture",
      exports: "./index.ts",
    }),
  );
  writeFileSync(path.join(root.path, "index.ts"), "export const value = 1;");
  writeFileSync(path.join(root.path, "broken.ts"), "import {value} from 'fixture'; const =");
  const [module, entrypoint] = await Promise.all([
    listModuleExportDependents({
      root: root.path,
      module: "index.ts",
      imported: "value",
    }),
    listWorkspaceEntrypointExportDependents({
      root: root.path,
      entrypoint: ".#.",
      imported: "value",
    }),
  ]);
  expect(module.totalRows).toBe(0);
  expect(module.diagnostics).toHaveLength(1);
  expect(module.diagnostics[0]).toContain("broken.ts");
  expect(entrypoint).toStrictEqual(module);
});

test("ranks JSX reuse and pages the splash zone", async () => {
  const root = fixture("component-splash-zone");
  const reuse = await listComponentReuse({
    root,
    page: 1,
    pageSize: 1,
  });
  expect(reuse.rows[0]).toStrictEqual({
    binding: "Button",
    package: "@fixture/ui",
    consumers: 3,
    renderSites: 4,
  });
  const impact = await listComponentImpact({
    root,
    component: "Button",
    package: "@fixture/ui",
    prop: "size",
    page: 2,
    pageSize: 1,
  });
  expect(impact.totalRows).toBeGreaterThan(2);
  expect(impact.page).toBe(2);
  expect(impact.pageSize).toBe(1);
  expect(impact.rows).toHaveLength(1);
  expect(impact.diagnostics).toStrictEqual([]);
});

test("returns one independently paged impact result per selector", async () => {
  const root = fixture("component-splash-zone");
  const options = {
    package: "@fixture/ui",
    prop: "size",
    page: 2,
    pageSize: 1,
  };
  const button = await listComponentImpact({
    root,
    component: "Button",
    ...options,
  });
  const { pages, diagnostics } = await listComponentImpacts({
    root,
    components: ["Button", "Missing", "Button"],
    ...options,
  });
  expect(pages).toStrictEqual([
    button,
    { rows: [], totalRows: 0, page: 2, pageSize: 1, diagnostics: [] },
    button,
  ]);
  expect(diagnostics).toStrictEqual([]);
});

test("traces exact prop values and reports unresolved expressions", async () => {
  const root = path.join(
    import.meta.dirname,
    "../../crates/query/tests/projects/component-prop-flow",
  );
  const options = {
    prop: "variant",
    value: "danger",
  };
  const { rows } = await listComponentImpact({
    root,
    component: "button.tsx#Button",
    ...options,
  });
  expect(
    rows.find(({ binding }) => {
      return binding === "Danger";
    }),
  ).toMatchObject({
    evidence: "prop-value-match",
    propTrace: [
      { binding: "Danger", kind: "literal", prop: "tone" },
      { binding: "Forward", kind: "spread", prop: "tone", inputProp: "tone" },
      { binding: "Rename", kind: "forward", prop: "variant", inputProp: "tone" },
    ],
  });
  expect(
    rows.find(({ binding }) => {
      return binding === "Dynamic";
    })?.evidence,
  ).toBe("possible-prop-value");
  expect(
    rows.some(({ binding }) => {
      return binding === "Plain";
    }),
  ).toBe(false);
  await expect(
    listComponentImpacts({
      root,
      components: ["Button"],
      value: "danger",
    }),
  ).rejects.toThrow("prop is required with value");
});

test("pages CSS selector impact without dropping the selector source", async () => {
  const root = fixture("css-module-splash-zone");
  const { rows, rules, totalRows, diagnostics } = await listStyleImpact({
    root,
    stylesheet: "Button.module.css",
    selector: ".root:hover",
    property: "background-color",
    page: 3,
    pageSize: 1,
  });
  expect(totalRows).toBe(4);
  expect(diagnostics).toStrictEqual([]);
  expect(rules[0]).toMatchObject({
    path: "Button.module.css",
    selector: ".root:hover",
  });
  expect(rows).toHaveLength(1);
  expect(rows[0]).toMatchObject({
    binding: "Toolbar",
    degree: 1,
    overrides: [
      { competingDeclaration: { value: "navy" } },
      { competingDeclaration: { value: "blue" } },
    ],
  });
  const missing = await listStyleImpact({
    root,
    stylesheet: "Button.module.css",
    selector: ".root:hover",
    property: "color",
  });
  expect(missing.rules).toStrictEqual([]);
  expect(missing.rows).toStrictEqual([]);
});

test("searches stylesheets by selector text", async () => {
  const root = fixture("css-style-overrides");
  const exact = await listStyleSelectors({ root, selector: ".root" });
  expect(exact.rows.map((row) => row.selector)).toStrictEqual([".root"]);
  const contained = await listStyleSelectors({
    root,
    selector: ".root",
    contains: true,
    page: 2,
    pageSize: 1,
  });
  expect(contained).toMatchObject({
    totalRows: 2,
    rows: [{ path: "Card.module.css", selector: ".root:hover", declarations: [{ value: "gray" }] }],
  });
});

test("lists unresolved package entrypoint exports as rows", async () => {
  const page = await listPackageEntrypointExports({
    root: fixture("package-entrypoint-exports-pnpm"),
    name: "@fixture/ui",
    version: "1.2.0",
    subpath: ".",
    page: 2,
    pageSize: 1,
  });
  expect(page.totalRows).toBe(3);
  expect(page.rows).toHaveLength(1);
  const [row] = page.rows;
  if (row.resolution !== "unresolved") {
    throw new Error(`expected an unresolved row, got ${row.resolution}`);
  }
  expect(row).toStrictEqual({
    resolution: "unresolved",
    binding: "missing",
    reason: 'cannot resolve export "missing" in node_modules/@fixture/ui/values.js',
    span: {
      start: {
        line: 2,
        column: 10,
      },
      end: {
        line: 2,
        column: 17,
      },
    },
    spanPath: "node_modules/@fixture/ui/index.js",
  });
  expect(page.diagnostics).toHaveLength(1);
});

test("lists unresolved module and workspace entrypoint exports as rows", async () => {
  const root = fixture("workspace-entrypoint-exports-unresolved");
  const pages = await Promise.all([
    listModuleExports({
      root,
      module: "index.js",
      page: 2,
      pageSize: 1,
    }),
    listWorkspaceEntrypointExports({
      root,
      entrypoint: ".#.",
      page: 2,
      pageSize: 1,
    }),
  ]);
  for (const page of pages) {
    expect(page.totalRows).toBe(2);
    expect(page.rows).toStrictEqual([
      {
        resolution: "unresolved",
        binding: "Missing",
        reason: 'Cannot resolve "./missing.js" from index.js',
        span: {
          start: {
            line: 1,
            column: 10,
          },
          end: {
            line: 1,
            column: 17,
          },
        },
        spanPath: "index.js",
      },
    ]);
    expect(page.diagnostics).toHaveLength(1);
  }
});

test("lists every SCSS rule with nested selectors and !important", async () => {
  const result = await listStyleSelectors({
    root: fixture("style-selectors-scss"),
  });
  expect(result.rows.map((row) => row.selector)).toStrictEqual([
    ".wrap",
    ".wrap [data-component='Button']",
    ".wrap:hover",
    ".wrap",
  ]);
  expect(result.rows[1]?.declarations).toMatchObject([
    {
      property: "color",
      value: "red",
      important: true,
    },
  ]);
  expect(result.diagnostics).toStrictEqual([
    "Stylesheet styles.scss:20: skipped @mixin block (Sass mixins and control flow are not expanded)",
  ]);
});

test("links a used package export to its transitive component consumers", async () => {
  const root = fixture("package-export-dependents");
  const entrypoints = await listUsedPackageEntrypoints({
    root,
    name: "@fixture/ui",
    version: "1.2.0",
  });
  expect(entrypoints.rows).toStrictEqual([
    {
      subpath: "./controls",
    },
  ]);
  const exports = await listUsedPackageExports({
    root,
    name: "@fixture/ui",
    version: "1.2.0",
    subpath: entrypoints.rows[0].subpath,
  });
  const button = exports.rows.find((row) => {
    return row.binding === "Button";
  });
  expect(button).toStrictEqual({
    subpath: "./controls",
    binding: "Button",
  });
  const dependents = await listPackageExportDependents({
    root,
    name: "@fixture/ui",
    version: "1.2.0",
    subpath: button!.subpath,
    imported: button!.binding,
  });
  expect(
    dependents.rows.flatMap((row) => {
      if (row.kind === "component") {
        return [row.modulePath];
      }
      return [];
    }),
  ).toStrictEqual(["consumer.tsx", "packages/app/view.tsx"]);
});

test("lists package imports and JSX sites in one call", async () => {
  const root = fixture("package-usage");
  const usage = await listPackageUsage({
    root,
    packages: ["@fixture/*"],
  });
  expect(usage.diagnostics).toStrictEqual([]);
  expect(
    usage.imports.map((row) => {
      return [row.package, row.version, row.imported, row.localName, row.importKind];
    }),
  ).toStrictEqual([
    ["@fixture/ui", "1.2.0", "ActionList", "ActionList", "value"],
    ["@fixture/ui", "1.2.0", "Button", "PrimaryButton", "value"],
    ["@fixture/ui", "1.2.0", "ButtonProps", "ButtonProps", "type"],
    ["@fixture/icons", "3.0.1", "*", "Icons", "value"],
  ]);
  expect(
    usage.sites.map((row) => {
      return [row.tagName, row.imported, row.evidence, row.attributes.length];
    }),
  ).toStrictEqual([
    ["ActionList.Item", "ActionList", "direct-render", 1],
    ["PrimaryButton", "Button", "direct-render", 1],
    ["Icons.CheckIcon", "CheckIcon", "outside-component", 1],
  ]);
  await expect(listPackageUsage({ root, packages: [] })).rejects.toThrow();
});

test("reports exact package export impact, trace sites, and skipped files", async () => {
  const root = fixture("release-impact");
  const report = await listPackageExportImpact({
    root,
    name: "@fixture/ui",
    version: "1.0.0",
    subpath: "./controls",
    imported: "Button",
    page: 1,
    pageSize: 1,
  });
  expect(report.target.resolution).toBe("resolved");
  expect(report.coverage.complete).toBe(false);
  expect(report.coverage.filesSkipped[0].path).toBe("packages/v1/broken.tsx");
  expect(report.sites.totalRows).toBe(4);
  expect(report.sites.rows).toHaveLength(1);
  expect(report.sites.rows[0].attributes).toStrictEqual([
    {
      name: "variant",
      value: "primary",
      span: {
        start: {
          line: 8,
          column: 20,
        },
        end: {
          line: 8,
          column: 37,
        },
      },
    },
  ]);
  expect(report.traceSites.rows[0]).toMatchObject({
    path: "packages/v1/base.tsx",
    localName: "LocalButton",
    imported: "Button",
  });
  await expect(
    listPackageExportImpact({
      root,
      name: "@fixture/ui",
      version: "1.0.0",
      subpath: "./controls",
      imported: "Typo",
      strict: true,
    }),
  ).rejects.toThrow("cannot resolve component export");
});

test("finds all matching package versions and workspace public aliases", async () => {
  const root = fixture("release-impact");
  const packageCandidates = await listComponentExportCandidates({
    root,
    exportedName: "Button",
    package: "@fixture/ui",
  });
  expect(packageCandidates.totalRows).toBe(3);
  expect(
    new Set(
      packageCandidates.rows.map((candidate) => {
        return candidate.version;
      }),
    ),
  ).toStrictEqual(new Set(["1.0.0", "2.0.0"]));
  const workspaceCandidates = await listComponentExportCandidates({
    root,
    exportedName: "PublicButton",
    workspace: "packages/v1",
  });
  expect(workspaceCandidates.rows[0].definingSelector).toBe("packages/v1/button.tsx#Button");
});

test("links a component list to props by opaque ID", async () => {
  const root = fixture("props-wrapper");
  const components = await listModuleComponents({
    root,
    module: "input.tsx",
    page: 1,
    pageSize: 1,
  });
  expect(components.totalRows).toBe(1);
  expect(components.rows[0].id).toMatch(/^c_/);
  const projectComponents = await listProjectComponents({
    root,
  });
  expect(
    nodeParents({
      id: components.rows[0].id,
    }).moduleId,
  ).toBe(projectComponents.rows[0].moduleId);
  const { props } = await componentProps({
    root,
    component: components.rows[0].id,
  });
  expect(
    props.map((row) => {
      return row.name;
    }),
  ).toStrictEqual(["label", "disabled"]);
});

test("opens source from a workspace module result", async () => {
  const root = fixture("workspace-modules");
  const modules = await listWorkspaceModules({
    root,
    workspace: "packages/t1",
  });
  expect(modules.page).toBe(1);
  expect(modules.pageSize).toBe(modules.totalRows);
  const source = await moduleSource({
    root,
    module: modules.rows[0].id,
  });
  expect(source.path).toBe(modules.rows[0].path);
  expect(source.source.length).toBeGreaterThan(0);
  const workspace = await lookupWorkspace({
    root,
    workspace: "packages/t1",
  });
  expect(
    nodeParents({
      id: modules.rows[0].id,
    }).workspaceId,
  ).toBe(workspace.id);
});

test("omits a missing workspace name", async () => {
  const { rows } = await listWorkspaces({
    root: fixture("workspace-modules"),
  });
  expect(
    rows.every((row) => {
      return row.name === undefined || typeof row.name === "string";
    }),
  ).toBe(true);
  expect(Object.keys(rows[0])).toStrictEqual(
    rows[0].name === undefined ? ["id", "path"] : ["id", "path", "name"],
  );
});

test("lists components owned by a workspace", async () => {
  const data = await listWorkspaceComponents({
    root: fixture("workspace-components"),
    workspace: "ui",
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
    listWorkspaces({
      root: fixture("props-wrapper"),
      page: 0,
    }),
  ).rejects.toThrow(/page must be positive/);
  await expect(
    listWorkspaces({
      root: fixture("props-wrapper"),
      pageSize: 2,
    }),
  ).rejects.toThrow(/pageSize requires page/);
  await expect(
    listWorkspaces({
      root: fixture("props-wrapper"),
      page: 1.5,
    }),
  ).rejects.toThrow(/page must be a non-negative integer/);
});

test("lists sorted imports across page boundaries", async () => {
  const root = fixture("import-resolution");
  const first = await listModuleImports({
    root,
    module: "input.ts",
    page: 1,
    pageSize: 2,
  });
  const second = await listModuleImports({
    root,
    module: "input.ts",
    page: 2,
    pageSize: 2,
  });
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
  const data = await componentProps({
    root: fixture("props-composed"),
    component: "input.tsx#T",
  });
  expect(data.type?.kind).toBe("reference");
  expect(
    new Set(
      data.props.map((prop) => {
        return prop.spanPath;
      }),
    ),
  ).toStrictEqual(new Set(["base.ts", "input.tsx"]));
});

test("returns resolved props and JSDoc", async () => {
  const resolved = await componentProps({
    root: fixture("props-resolved"),
    component: "input.tsx#T",
  });
  expect(resolved.resolved?.tsconfig).toBe("tsconfig.json");
  const jsdoc = await componentProps({
    root: fixture("props-jsdoc"),
    component: "input.tsx#T",
  });
  const variant = jsdoc.props.find((prop) => {
    return prop.name === "variant";
  });
  expect(variant?.jsdoc?.description).toMatch(/visual/);
  expect(variant?.optional).toBe(true);
  expect(variant?.type).toBeTypeOf("string");
});

test("returns render trees with nested nodes and every attribute kind", async () => {
  const nodes = await componentRender({
    root: fixture("render-attributes"),
    component: "input.tsx#T1",
  });
  expect(nodes).toStrictEqual(
    JSON.parse(readFileSync(fixture("render-attributes/output.json"), "utf8")),
  );
});

test("reports literal values for literal attribute expressions", async () => {
  const nodes = await componentRender({
    root: fixture("render-literals"),
    component: "input.tsx#App",
  });
  expect(nodes).toStrictEqual(
    JSON.parse(readFileSync(fixture("render-literals/output.json"), "utf8")),
  );
});
