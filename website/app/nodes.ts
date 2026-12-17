import type { QueryRequest } from "./explore/run-query";

export type Search = Record<string, string | Array<string> | undefined>;

export function pageLink(pathname: string, search: Search) {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(search)) {
    if (typeof value === "string") {
      params.set(key, value);
    }
  }
  const query = params.toString();
  return query ? `${pathname}?${query}` : pathname;
}

export function nodePath(base: string, collection: string, ...segments: Array<string>): string {
  return `${base}/${collection}/${segments.map(encodeURIComponent).join("/")}`;
}

export function moduleLink(base: string, id: string, path?: string) {
  return pageLink(nodePath(base, "modules", id), {
    path: path?.split("/").includes("node_modules") ? path : undefined,
  });
}

export function splashZoneLink(base: string, row: Record<string, unknown>) {
  const { binding, package: source, path } = row;
  if (typeof binding !== "string") {
    return;
  }
  return pageLink(`${base}/splash-zone`, {
    target: typeof path === "string" ? `${path}#${binding}` : binding,
    package: typeof source === "string" ? source : undefined,
  });
}

export function nodeLink(base: string, request: QueryRequest, row: Record<string, unknown>) {
  const { id, modulePath, name, version, binding, subpath } = row;
  if (typeof id === "string") {
    if (id.startsWith("w_")) {
      return {
        field: "id",
        href: nodePath(base, "workspaces", id),
      };
    }
    if (id.startsWith("m_")) {
      return {
        field: "id",
        href: moduleLink(base, id, typeof modulePath === "string" ? modulePath : undefined),
      };
    }
    if (id.startsWith("c_")) {
      return {
        field: "id",
        href: nodePath(base, "components", id),
      };
    }
    if (id.startsWith("e_")) {
      return {
        field: "id",
        href: nodePath(base, "entrypoints", id),
      };
    }
  }
  if (typeof name === "string" && typeof version === "string") {
    return {
      field: "name",
      href: nodePath(base, "packages", name, version),
    };
  }
  if (
    (request.query === "package-entrypoints" || request.query === "used-package-entrypoints") &&
    request.package &&
    request.version &&
    typeof subpath === "string"
  ) {
    return {
      field: "subpath",
      href: pageLink(
        nodePath(
          base,
          "packages",
          request.package,
          request.version,
          request.query === "used-package-entrypoints" ? "used-exports" : "exports",
        ),
        {
          subpath,
        },
      ),
    };
  }
  if (typeof row.workspaceId === "string" && typeof name === "string") {
    return {
      field: "name",
      href: nodePath(base, "workspaces", row.workspaceId),
    };
  }
  if (
    (request.query === "package-entrypoint-exports" || request.query === "used-package-exports") &&
    request.package &&
    request.version &&
    typeof binding === "string"
  ) {
    return {
      field: "binding",
      href: pageLink(
        nodePath(
          base,
          "packages",
          request.package,
          request.version,
          request.query === "used-package-exports" ? "export-dependents" : "import-dependents",
        ),
        {
          subpath: typeof subpath === "string" ? subpath : request.subpath,
          imported: binding,
        },
      ),
    };
  }
  if (request.query === "component-reuse") {
    const href = splashZoneLink(base, row);
    if (href) {
      return { field: "binding", href };
    }
  }
}
