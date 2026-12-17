import type { QueryName } from "./explore/run-query";
import { pageLink, type Search } from "./nodes";

export interface View {
  key: string;
  label: string;
  query: QueryName;
}

export const workspaceViews: ReadonlyArray<View> = [
  { key: "details", label: "Details", query: "workspace" },
  { key: "modules", label: "Modules", query: "workspace-modules" },
  { key: "components", label: "Components", query: "workspace-components" },
  { key: "dependencies", label: "Dependencies", query: "workspace-dependencies" },
  { key: "entrypoints", label: "Entrypoints", query: "workspace-entrypoints" },
  { key: "packages", label: "Packages", query: "workspace-packages" },
];

export const moduleViews: ReadonlyArray<View> = [
  { key: "source", label: "Source", query: "module-source" },
  { key: "imports", label: "Imports", query: "module-imports" },
  { key: "exports", label: "Exports", query: "module-exports" },
  { key: "components", label: "Components", query: "module-components" },
  { key: "dependencies", label: "Dependencies", query: "module-dependencies" },
];

export const componentViews: ReadonlyArray<View> = [
  { key: "render", label: "Render", query: "component-render" },
  { key: "props", label: "Props", query: "component-props" },
  { key: "dependencies", label: "Dependencies", query: "component-dependencies" },
];

export const entrypointViews: ReadonlyArray<View> = [
  { key: "exports", label: "Exports", query: "workspace-entrypoint-exports" },
];

export const packageViews: ReadonlyArray<View> = [
  { key: "used-entrypoints", label: "Used entrypoints", query: "used-package-entrypoints" },
  { key: "used-exports", label: "Used exports", query: "used-package-exports" },
  { key: "entrypoints", label: "Installed entrypoints", query: "package-entrypoints" },
  { key: "dependents", label: "Dependents", query: "package-dependents" },
];

export const packageExports: View = {
  key: "exports",
  label: "Installed exports",
  query: "package-entrypoint-exports",
};

export const packageExportDependents: View = {
  key: "export-dependents",
  label: "Export dependents",
  query: "package-export-dependents",
};

export const packageImportDependents: View = {
  key: "import-dependents",
  label: "Import dependents",
  query: "package-import-dependents",
};

export function viewLink(href: string, view: View, selection?: Search) {
  const url = new URL(href, "http://localhost");
  return pageLink(url.pathname, {
    ...Object.fromEntries(url.searchParams),
    ...selection,
    view: view.key,
  });
}
