import type { QueryName } from "./explore/run-query";
import { pageLink, type Search } from "./nodes";

export interface View {
  key: string;
  label: string;
  query: QueryName;
}

export const workspaceViews: ReadonlyArray<View> = [
  { key: "details", label: "Details", query: "workspace" },
  { key: "workspaces", label: "Workspaces", query: "workspace-workspaces" },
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
  { key: "used-by", label: "Used by", query: "component-used-by" },
];

export const entrypointViews: ReadonlyArray<View> = [
  { key: "exports", label: "Exports", query: "workspace-entrypoint-exports" },
];

/** The kinds of nodes with their own pages, by URL collection and ID prefix. */
export const nodeCollections = [
  { collection: "workspaces", prefix: "w_", views: workspaceViews },
  { collection: "modules", prefix: "m_", views: moduleViews },
  { collection: "components", prefix: "c_", views: componentViews },
  { collection: "entrypoints", prefix: "e_", views: entrypointViews },
];

export function nodeCollection(collection: string, id: string) {
  return nodeCollections.find((entry) => {
    return entry.collection === collection && id.startsWith(entry.prefix);
  });
}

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

/** Links to a view of a node, which is the view's key as the last path segment. */
export function viewLink(href: string, view: View, selection?: Search) {
  const url = new URL(href, "http://localhost");
  return pageLink(`${url.pathname}/${encodeURIComponent(view.key)}`, {
    ...Object.fromEntries(url.searchParams),
    ...selection,
  });
}

/**
 * Selects the view from a node's optional `[[...view]]` segments. Returns the
 * default view without segments and `undefined` for an unknown view.
 */
export function selectView(
  views: ReadonlyArray<View>,
  segments: ReadonlyArray<string> | undefined,
  fallback: View,
): View | undefined {
  if (!segments?.length) {
    return fallback;
  }
  if (segments.length > 1) {
    return undefined;
  }
  return views.find(({ key }) => {
    return key === segments[0];
  });
}
