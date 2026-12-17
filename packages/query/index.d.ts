export type QueryName =
  | "workspaces"
  | "workspace"
  | "workspace-modules"
  | "workspace-components"
  | "workspace-dependencies"
  | "workspace-packages"
  | "workspace-entrypoints"
  | "workspace-entrypoint-exports"
  | "module-source"
  | "module-imports"
  | "module-exports"
  | "module-dependencies"
  | "module-components"
  | "components"
  | "component-props"
  | "component-render"
  | "component-dependencies"
  | "component-reuse"
  | "component-impact"
  | "packages"
  | "package-entrypoints"
  | "package-entrypoint-exports"
  | "package-dependents"
  | "package-import-dependents"
  | "used-package-entrypoints"
  | "used-package-exports"
  | "package-export-dependents";

export interface QueryRequest {
  query: QueryName;
  target?: string;
  package?: string;
  version?: string;
  subpath?: string;
  imported?: string;
  prop?: string;
  page?: number;
  pageSize?: number;
  maxDepth?: number;
  filter?: string;
}

export interface QueryResult {
  data: unknown;
  diagnostics: ReadonlyArray<string>;
}

export function queryProject(root: string, request: QueryRequest): Promise<QueryResult>;

export function nodeParents(id: string): { workspaceId?: string; moduleId?: string };
