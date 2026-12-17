import type * as Native from "@joshblack/query";
import type { ComponentProps, PageOptions } from "@joshblack/query";
import { propRow, resolvedRow } from "./columns";
import { matchesFilter, parseFilter, type Filter } from "./filter";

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

/** A query as the explorer encodes it in the URL. */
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

interface Page<T> {
  rows: Array<T>;
  totalRows: number;
  page: number;
  pageSize: number;
  diagnostics: Array<string>;
}

function required(
  request: QueryRequest,
  field: "target" | "package" | "version" | "subpath" | "imported",
) {
  const value = request[field];
  if (value === undefined) {
    throw new Error(`${field} is required for ${request.query}`);
  }
  return value;
}

/**
 * Lists rows with a filter applied before paging, so `totalRows` and each page
 * count only the rows that match.
 */
async function list<T extends object>(
  request: QueryRequest,
  filter: Filter,
  run: (options: PageOptions) => Promise<Page<T>>,
): Promise<QueryResult> {
  const { page, pageSize } = request;
  if (filter.length === 0) {
    const { diagnostics, ...data } = await run({
      page,
      pageSize,
    });
    return {
      data,
      diagnostics,
    };
  }
  // The binding only checks paging it receives, and this request has none.
  if (page === 0 || pageSize === 0) {
    throw new Error(`${page === 0 ? "page" : "pageSize"} must be positive`);
  }
  if (page === undefined && pageSize !== undefined) {
    throw new Error("pageSize requires page");
  }
  const { diagnostics, rows } = await run({});
  const matches = rows.filter((row) => {
    return matchesFilter(filter, row);
  });
  const size = page === undefined ? matches.length : (pageSize ?? 10);
  const number = page ?? 1;
  return {
    data: {
      rows: matches.slice((number - 1) * size, number * size),
      totalRows: matches.length,
      page: number,
      pageSize: size,
    },
    diagnostics,
  };
}

function filterProps(props: ComponentProps, filter: Filter): ComponentProps {
  if (filter.length === 0) {
    return props;
  }
  return {
    ...props,
    props: props.props.filter((prop) => {
      return matchesFilter(filter, propRow(prop));
    }),
    resolved: props.resolved && {
      ...props.resolved,
      props: props.resolved.props.filter((prop) => {
        return matchesFilter(filter, resolvedRow(prop));
      }),
    },
  };
}

/** Runs an explorer query with the binding function that answers it. */
export async function runQuery(
  native: typeof Native,
  root: string,
  request: QueryRequest,
): Promise<QueryResult> {
  const filter = parseFilter(request.filter ?? "");
  const target = () => {
    return required(request, "target");
  };
  const name = () => {
    return required(request, "package");
  };
  const version = () => {
    return required(request, "version");
  };
  const subpath = () => {
    return required(request, "subpath");
  };
  const imported = () => {
    return required(request, "imported");
  };
  switch (request.query) {
    case "workspace":
      return {
        data: await native.lookupWorkspace(root, target()),
        diagnostics: [],
      };
    case "module-source":
      return {
        data: await native.moduleSource(root, target()),
        diagnostics: [],
      };
    case "component-props":
      return {
        data: filterProps(await native.componentProps(root, target()), filter),
        diagnostics: [],
      };
    case "component-render":
      return {
        data: await native.componentRender(root, target()),
        diagnostics: [],
      };
    case "workspaces":
      return list(request, filter, (options) => {
        return native.listWorkspaces(root, options);
      });
    case "workspace-modules":
      return list(request, filter, (options) => {
        return native.listWorkspaceModules(root, target(), options);
      });
    case "workspace-components":
      return list(request, filter, (options) => {
        return native.listWorkspaceComponents(root, target(), options);
      });
    case "workspace-dependencies":
      return list(request, filter, (options) => {
        return native.listWorkspaceDependencies(root, target(), options);
      });
    case "workspace-packages":
      return list(request, filter, (options) => {
        return native.listWorkspacePackages(root, target(), options);
      });
    case "workspace-entrypoints":
      return list(request, filter, (options) => {
        return native.listWorkspaceEntrypoints(root, target(), options);
      });
    case "workspace-entrypoint-exports":
      return list(request, filter, (options) => {
        return native.listWorkspaceEntrypointExports(root, target(), options);
      });
    case "module-imports":
      return list(request, filter, (options) => {
        return native.listModuleImports(root, target(), options);
      });
    case "module-exports":
      return list(request, filter, (options) => {
        return native.listModuleExports(root, target(), options);
      });
    case "module-dependencies":
      return list(request, filter, (options) => {
        return native.listModuleDependencies(root, target(), {
          ...options,
          maxDepth: request.maxDepth,
        });
      });
    case "module-components":
      return list(request, filter, (options) => {
        return native.listModuleComponents(root, target(), options);
      });
    case "components":
      return list(request, filter, (options) => {
        return native.listProjectComponents(root, options);
      });
    case "component-dependencies":
      return list(request, filter, (options) => {
        return native.listComponentDependencies(root, target(), {
          ...options,
          maxDepth: request.maxDepth,
        });
      });
    case "component-reuse":
      return list(request, filter, (options) => {
        return native.listComponentReuse(root, options);
      });
    case "component-impact":
      return list(request, filter, (options) => {
        return native.listComponentImpact(root, target(), {
          ...options,
          package: request.package,
          prop: request.prop,
        });
      });
    case "packages":
      return list(request, filter, (options) => {
        return native.listPackages(root, options);
      });
    case "package-entrypoints":
      return list(request, filter, (options) => {
        return native.listPackageEntrypoints(root, name(), version(), options);
      });
    case "package-entrypoint-exports":
      return list(request, filter, (options) => {
        return native.listPackageEntrypointExports(root, name(), version(), subpath(), options);
      });
    case "package-dependents":
      return list(request, filter, (options) => {
        return native.listPackageDependents(root, name(), version(), options);
      });
    case "package-import-dependents":
      return list(request, filter, (options) => {
        return native.listPackageImportDependents(
          root,
          name(),
          version(),
          subpath(),
          imported(),
          options,
        );
      });
    case "used-package-entrypoints":
      return list(request, filter, (options) => {
        return native.listUsedPackageEntrypoints(root, name(), version(), options);
      });
    case "used-package-exports":
      return list(request, filter, (options) => {
        return native.listUsedPackageExports(root, name(), version(), {
          ...options,
          subpath: request.subpath,
        });
      });
    case "package-export-dependents":
      return list(request, filter, (options) => {
        return native.listPackageExportDependents(
          root,
          name(),
          version(),
          subpath(),
          imported(),
          options,
        );
      });
  }
}
