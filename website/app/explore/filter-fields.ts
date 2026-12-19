import type * as Native from "@joshblack/query";
import type { propRow, resolvedRow } from "./columns";
import type { QueryName } from "./run-query";

/** A column that a table filter can select with `qualifier:value`. */
export interface FilterField {
  qualifier: string;
  label: string;
}

type KeysOf<T> = T extends unknown ? keyof T : never;

type RowOf<F> = F extends (...args: never) => Promise<{ rows: Array<infer R> }> ? R : never;

/** Component rows also count the project components that render them. */
type ComponentRowOf<F> = RowOf<F> & { usedBy: number };

// Source locations and nested traces are not searchable columns.
type Labels<Row> = Record<Exclude<KeysOf<Row>, "span" | "spanPath" | "propTrace">, string>;

/**
 * Lists the filter fields for a row type. `Labels` requires a label for every
 * key of the row, so a new binding field fails type-checking until it is listed.
 */
function fields<Row>(labels: Labels<Row>): ReadonlyArray<FilterField> {
  return Object.entries<string>(labels).map(([key, label]) => {
    return {
      qualifier: qualifierFor(key),
      label,
    };
  });
}

// `filter.ts` normalizes column names, so `importKind` also matches `import-kind`.
// `module` selects both `modulePath` and `path`.
function qualifierFor(key: string) {
  if (key === "modulePath") {
    return "module";
  }
  return key.replace(/[A-Z]/g, (letter) => {
    return `-${letter.toLowerCase()}`;
  });
}

const componentFields = fields<ComponentRowOf<typeof Native.listProjectComponents>>({
  id: "ID",
  binding: "Component",
  moduleId: "Module ID",
  path: "Module",
  usedBy: "Used by",
});

const exportFields = fields<RowOf<typeof Native.listModuleExports>>({
  resolution: "Resolution",
  binding: "Export",
  exportKind: "Export kind",
  reason: "Reason",
});

const packageFields = fields<RowOf<typeof Native.listPackages>>({
  name: "Name",
  version: "Version",
});

const dependentFields = fields<RowOf<typeof Native.listPackageDependents>>({
  id: "ID",
  kind: "Kind",
  modulePath: "Module",
});

const propFields = fields<ReturnType<typeof propRow> | ReturnType<typeof resolvedRow>>({
  name: "Name",
  type: "Type",
  optional: "Optional",
  default: "Default",
  docDefault: "Documented default",
  description: "Description",
  deprecated: "Deprecated",
  examples: "Examples",
  see: "See",
  tags: "Tags",
  moduleId: "Module ID",
  modulePath: "Module",
  package: "Package",
});

const workspaceFields = fields<RowOf<typeof Native.listWorkspaces>>({
  id: "ID",
  name: "Name",
  path: "Path",
});

const filterFields: Record<
  Exclude<QueryName, "workspace" | "module-source" | "component-render">,
  ReadonlyArray<FilterField>
> = {
  workspaces: workspaceFields,
  "workspace-workspaces": workspaceFields,
  "workspace-modules": fields<RowOf<typeof Native.listWorkspaceModules>>({
    id: "ID",
    path: "Path",
  }),
  "workspace-components": componentFields,
  "workspace-dependencies": fields<RowOf<typeof Native.listWorkspaceDependencies>>({
    name: "Name",
    kind: "Kind",
    specifier: "Specifier",
    workspaceId: "Workspace ID",
  }),
  "workspace-packages": packageFields,
  "workspace-entrypoints": fields<RowOf<typeof Native.listWorkspaceEntrypoints>>({
    id: "ID",
    subpath: "Subpath",
    moduleId: "Module ID",
    modulePath: "Module",
  }),
  "workspace-entrypoint-exports": exportFields,
  "module-imports": fields<RowOf<typeof Native.listModuleImports>>({
    specifier: "Specifier",
    source: "Source module ID",
    imported: "Imported name",
    importKind: "Import kind",
    modulePath: "Module",
  }),
  "module-exports": exportFields,
  "module-dependencies": fields<RowOf<typeof Native.listModuleDependencies>>({
    id: "ID",
    degree: "Degree",
    modulePath: "Module",
  }),
  "module-components": fields<ComponentRowOf<typeof Native.listModuleComponents>>({
    id: "ID",
    binding: "Component",
    modulePath: "Module",
    usedBy: "Used by",
  }),
  components: componentFields,
  "component-props": propFields,
  "component-dependencies": fields<ComponentRowOf<typeof Native.listComponentDependencies>>({
    id: "ID",
    binding: "Component",
    moduleId: "Module ID",
    degree: "Degree",
    modulePath: "Module",
    usedBy: "Used by",
  }),
  "component-used-by": fields<
    Omit<RowOf<typeof Native.listComponentImpact>, "degree" | "evidence"> & { usedBy: number }
  >({
    id: "ID",
    binding: "Component",
    moduleId: "Module ID",
    path: "Module",
    usedBy: "Used by",
  }),
  "component-reuse": fields<RowOf<typeof Native.listComponentReuse>>({
    id: "ID",
    binding: "Component",
    package: "Package",
    moduleId: "Module ID",
    path: "Module",
    consumers: "Used by",
    renderSites: "JSX sites",
  }),
  "component-impact": fields<RowOf<typeof Native.listComponentImpact>>({
    id: "ID",
    binding: "Component",
    moduleId: "Module ID",
    path: "Module",
    degree: "Degree",
    evidence: "Evidence",
  }),
  packages: packageFields,
  "package-entrypoints": fields<RowOf<typeof Native.listPackageEntrypoints>>({
    subpath: "Subpath",
    moduleId: "Module ID",
    modulePath: "Module",
  }),
  "package-entrypoint-exports": exportFields,
  "package-dependents": dependentFields,
  "package-import-dependents": dependentFields,
  "used-package-entrypoints": fields<RowOf<typeof Native.listUsedPackageEntrypoints>>({
    subpath: "Subpath",
  }),
  "used-package-exports": fields<RowOf<typeof Native.listUsedPackageExports>>({
    subpath: "Subpath",
    binding: "Export",
  }),
  "package-export-dependents": dependentFields,
};

/** Lists the fields a query's table filter can select, or none for unfiltered queries. */
export function filterFieldsFor(query: QueryName): ReadonlyArray<FilterField> {
  return query in filterFields ? filterFields[query as keyof typeof filterFields] : [];
}
