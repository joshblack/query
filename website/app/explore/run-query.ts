import type * as Native from "@joshblack/query";
import type { ComponentProps, ProjectPageOptions, Workspace } from "@joshblack/query";
import { propRow, resolvedRow } from "./columns";
import { matchesFilter, parseFilter, type Filter } from "./filter";
import { sortRows, type Sort } from "./sort";

export type QueryName =
  | "workspaces"
  | "workspace"
  | "workspace-workspaces"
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
  | "component-used-by"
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
  sort?: Sort;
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

type PageOptions = Pick<ProjectPageOptions, "page" | "pageSize">;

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
 * Lists every row, then filters, sorts, and pages them. Fetching every row
 * lets each page, filter, and sort of a query share one cached result, and
 * makes `totalRows` and each page count only the rows that match.
 */
async function list<T extends object>(
  request: QueryRequest,
  filter: Filter,
  run: (options: PageOptions) => Promise<Page<T>>,
): Promise<QueryResult> {
  const { page, pageSize, sort } = request;
  if (page === 0 || pageSize === 0) {
    throw new Error(`${page === 0 ? "page" : "pageSize"} must be positive`);
  }
  if (page === undefined && pageSize !== undefined) {
    throw new Error("pageSize requires page");
  }
  const { diagnostics, rows } = await run({});
  const filtered =
    filter.length === 0
      ? rows
      : rows.filter((row) => {
          return matchesFilter(filter, row);
        });
  const matches = sort ? sortRows(filtered, sort) : filtered;
  return {
    data: pageRows(matches, {
      page,
      pageSize,
    }),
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

function contains(parent: string, child: string) {
  return parent === "." ? child !== "." : child.startsWith(`${parent}/`);
}

/**
 * Lists the workspaces nested directly in a workspace: the ones whose closest
 * enclosing workspace is `parent`.
 */
export function childWorkspaces(
  parent: Workspace,
  workspaces: ReadonlyArray<Workspace>,
): Array<Workspace> {
  return workspaces.filter((workspace) => {
    if (!contains(parent.path, workspace.path)) {
      return false;
    }
    return !workspaces.some((between) => {
      return contains(parent.path, between.path) && contains(between.path, workspace.path);
    });
  });
}

/** Pages rows like the binding does: every row without `page`, 10 per page by default. */
function pageRows<T>(rows: Array<T>, { page, pageSize }: PageOptions) {
  const size = page === undefined ? rows.length : (pageSize ?? 10);
  const number = page ?? 1;
  return {
    rows: rows.slice((number - 1) * size, number * size),
    totalRows: rows.length,
    page: number,
    pageSize: size,
  };
}

/**
 * Adds how many other project components render each component, as `usedBy`.
 * Component reuse leaves out components that nothing renders.
 */
function withUsedBy<T extends { id: string }>(
  native: typeof Native,
  root: string,
  run: (options: PageOptions) => Promise<Page<T>>,
) {
  return async (options: PageOptions): Promise<Page<T & { usedBy: number }>> => {
    const [page, reuse] = await Promise.all([
      run(options),
      native.listComponentReuse({
        root,
      }),
    ]);
    const counts = new Map(
      reuse.rows.flatMap(({ id, consumers }) => {
        return id ? [[id, consumers] as const] : [];
      }),
    );
    return {
      ...page,
      rows: page.rows.map((row) => {
        return {
          ...row,
          usedBy: counts.get(row.id) ?? 0,
        };
      }),
    };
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
        data: await native.lookupWorkspace({
          root,
          workspace: target(),
        }),
        diagnostics: [],
      };
    case "module-source":
      return {
        data: await native.moduleSource({
          root,
          module: target(),
        }),
        diagnostics: [],
      };
    case "component-props":
      return {
        data: filterProps(
          await native.componentProps({
            root,
            component: target(),
          }),
          filter,
        ),
        diagnostics: [],
      };
    case "component-render":
      return {
        data: await native.componentRender({
          root,
          component: target(),
        }),
        diagnostics: [],
      };
    case "workspaces":
      return list(request, filter, (options) => {
        return native.listWorkspaces({
          root,
          ...options,
        });
      });
    case "workspace-workspaces":
      return list(request, filter, async (options) => {
        const [parent, { rows, diagnostics }] = await Promise.all([
          native.lookupWorkspace({
            root,
            workspace: target(),
          }),
          native.listWorkspaces({
            root,
          }),
        ]);
        return {
          ...pageRows(childWorkspaces(parent, rows), options),
          diagnostics,
        };
      });
    case "workspace-modules":
      return list(request, filter, (options) => {
        return native.listWorkspaceModules({
          root,
          workspace: target(),
          ...options,
        });
      });
    case "workspace-components":
      return list(
        request,
        filter,
        withUsedBy(native, root, (options) => {
          return native.listWorkspaceComponents({
            root,
            workspace: target(),
            ...options,
          });
        }),
      );
    case "workspace-dependencies":
      return list(request, filter, (options) => {
        return native.listWorkspaceDependencies({
          root,
          workspace: target(),
          ...options,
        });
      });
    case "workspace-packages":
      return list(request, filter, (options) => {
        return native.listWorkspacePackages({
          root,
          workspace: target(),
          ...options,
        });
      });
    case "workspace-entrypoints":
      return list(request, filter, (options) => {
        return native.listWorkspaceEntrypoints({
          root,
          workspace: target(),
          ...options,
        });
      });
    case "workspace-entrypoint-exports":
      return list(request, filter, (options) => {
        return native.listWorkspaceEntrypointExports({
          root,
          entrypoint: target(),
          ...options,
        });
      });
    case "module-imports":
      return list(request, filter, (options) => {
        return native.listModuleImports({
          root,
          module: target(),
          ...options,
        });
      });
    case "module-exports":
      return list(request, filter, (options) => {
        return native.listModuleExports({
          root,
          module: target(),
          ...options,
        });
      });
    case "module-dependencies":
      return list(request, filter, (options) => {
        return native.listModuleDependencies({
          root,
          module: target(),
          ...options,
          maxDepth: request.maxDepth,
        });
      });
    case "module-components":
      return list(
        request,
        filter,
        withUsedBy(native, root, (options) => {
          return native.listModuleComponents({
            root,
            module: target(),
            ...options,
          });
        }),
      );
    case "components":
      return list(
        request,
        filter,
        withUsedBy(native, root, (options) => {
          return native.listProjectComponents({
            root,
            ...options,
          });
        }),
      );
    case "component-dependencies":
      return list(
        request,
        filter,
        withUsedBy(native, root, (options) => {
          return native.listComponentDependencies({
            root,
            component: target(),
            ...options,
            maxDepth: request.maxDepth,
          });
        }),
      );
    case "component-used-by":
      return list(
        request,
        filter,
        withUsedBy(native, root, async (options) => {
          // Degree 1 is a direct render. Without a prop, impact lists every renderer.
          const { rows, diagnostics } = await native.listComponentImpact({
            root,
            component: target(),
          });
          const users = rows
            .filter((row) => {
              return row.degree === 1;
            })
            .map(({ degree: _degree, evidence: _evidence, ...row }) => {
              return row;
            });
          return {
            ...pageRows(users, options),
            diagnostics,
          };
        }),
      );
    case "component-reuse":
      return list(request, filter, async (options) => {
        // Reuse leaves out components that nothing renders, so add them with zero counts.
        const [reuse, components] = await Promise.all([
          native.listComponentReuse({
            root,
          }),
          native.listProjectComponents({
            root,
          }),
        ]);
        const listed = new Set(
          reuse.rows.map(({ id }) => {
            return id;
          }),
        );
        const unrendered = components.rows
          .filter(({ id }) => {
            return !listed.has(id);
          })
          .map(({ id, binding, moduleId, path }) => {
            return {
              id,
              binding,
              moduleId,
              path,
              consumers: 0,
              renderSites: 0,
            };
          });
        return {
          ...pageRows([...reuse.rows, ...unrendered], options),
          diagnostics: [...new Set([...reuse.diagnostics, ...components.diagnostics])],
        };
      });
    case "component-impact":
      return list(request, filter, (options) => {
        return native.listComponentImpact({
          root,
          component: target(),
          ...options,
          package: request.package,
          prop: request.prop,
        });
      });
    case "packages":
      return list(request, filter, (options) => {
        return native.listPackages({
          root,
          ...options,
        });
      });
    case "package-entrypoints":
      return list(request, filter, (options) => {
        return native.listPackageEntrypoints({
          root,
          name: name(),
          version: version(),
          ...options,
        });
      });
    case "package-entrypoint-exports":
      return list(request, filter, (options) => {
        return native.listPackageEntrypointExports({
          root,
          name: name(),
          version: version(),
          subpath: subpath(),
          ...options,
        });
      });
    case "package-dependents":
      return list(request, filter, (options) => {
        return native.listPackageDependents({
          root,
          name: name(),
          version: version(),
          ...options,
        });
      });
    case "package-import-dependents":
      return list(request, filter, (options) => {
        return native.listPackageImportDependents({
          root,
          name: name(),
          version: version(),
          subpath: subpath(),
          imported: imported(),
          ...options,
        });
      });
    case "used-package-entrypoints":
      return list(request, filter, (options) => {
        return native.listUsedPackageEntrypoints({
          root,
          name: name(),
          version: version(),
          ...options,
        });
      });
    case "used-package-exports":
      return list(request, filter, (options) => {
        return native.listUsedPackageExports({
          root,
          name: name(),
          version: version(),
          ...options,
          subpath: request.subpath,
        });
      });
    case "package-export-dependents":
      return list(request, filter, (options) => {
        return native.listPackageExportDependents({
          root,
          name: name(),
          version: version(),
          subpath: subpath(),
          imported: imported(),
          ...options,
        });
      });
  }
}
