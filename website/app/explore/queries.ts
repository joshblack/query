import type { QueryName, QueryRequest } from "./run-query";
import { parseSort } from "./sort";

type Field = "target" | "package" | "version" | "subpath" | "imported" | "prop" | "maxDepth";

interface Definition {
  name: QueryName;
  label: string;
  fields?: ReadonlyArray<Field>;
  optionalFields?: ReadonlyArray<"subpath" | "package" | "prop">;
  paged?: boolean;
  targetLabel?: string;
}

export const groups: ReadonlyArray<{ label: string; queries: ReadonlyArray<Definition> }> = [
  {
    label: "Workspaces",
    queries: [
      { name: "workspaces", label: "List workspaces", paged: true },
      { name: "workspace", label: "Get workspace", fields: ["target"] },
      {
        name: "workspace-workspaces",
        label: "List child workspaces",
        fields: ["target"],
        paged: true,
      },
      {
        name: "workspace-modules",
        label: "List workspace modules",
        fields: ["target"],
        paged: true,
      },
      {
        name: "workspace-components",
        label: "List workspace components",
        fields: ["target"],
        paged: true,
      },
      {
        name: "workspace-dependencies",
        label: "List workspace dependencies",
        fields: ["target"],
        paged: true,
      },
      {
        name: "workspace-packages",
        label: "List workspace packages",
        fields: ["target"],
        paged: true,
      },
      {
        name: "workspace-entrypoints",
        label: "List workspace entrypoints",
        fields: ["target"],
        paged: true,
      },
      {
        name: "workspace-entrypoint-exports",
        label: "List workspace entrypoint exports",
        fields: ["target"],
        paged: true,
        targetLabel: "Entrypoint ID or workspace#subpath",
      },
    ],
  },
  {
    label: "Modules",
    queries: [
      { name: "module-source", label: "Read module source", fields: ["target"] },
      { name: "module-imports", label: "List module imports", fields: ["target"], paged: true },
      { name: "module-exports", label: "List module exports", fields: ["target"], paged: true },
      {
        name: "module-dependencies",
        label: "List module dependencies",
        fields: ["target", "maxDepth"],
        paged: true,
      },
      {
        name: "module-components",
        label: "List module components",
        fields: ["target"],
        paged: true,
      },
    ],
  },
  {
    label: "Components",
    queries: [
      { name: "components", label: "List project components", paged: true },
      { name: "component-reuse", label: "Component reuse", paged: true },
      {
        name: "component-impact",
        label: "Affected components",
        fields: ["target"],
        optionalFields: ["package", "prop"],
        targetLabel: "Component name, ID, or module#binding",
        paged: true,
      },
      { name: "component-props", label: "Show component props", fields: ["target"] },
      { name: "component-render", label: "Show component render trees", fields: ["target"] },
      {
        name: "component-dependencies",
        label: "List component dependencies",
        fields: ["target", "maxDepth"],
        paged: true,
      },
      {
        name: "component-used-by",
        label: "List components that render a component",
        fields: ["target"],
        paged: true,
      },
    ],
  },
  {
    label: "Packages",
    queries: [
      { name: "packages", label: "List packages", paged: true },
      {
        name: "used-package-entrypoints",
        label: "List used package entrypoints",
        fields: ["package", "version"],
        paged: true,
      },
      {
        name: "used-package-exports",
        label: "List used package exports",
        fields: ["package", "version"],
        optionalFields: ["subpath"],
        paged: true,
      },
      {
        name: "package-export-dependents",
        label: "List package export dependents",
        fields: ["package", "version", "subpath", "imported"],
        paged: true,
      },
      {
        name: "package-entrypoints",
        label: "List package entrypoints",
        fields: ["package", "version"],
        paged: true,
      },
      {
        name: "package-entrypoint-exports",
        label: "List package entrypoint exports",
        fields: ["package", "version", "subpath"],
        paged: true,
      },
      {
        name: "package-dependents",
        label: "List package dependents",
        fields: ["package", "version"],
        paged: true,
      },
      {
        name: "package-import-dependents",
        label: "List package import dependents",
        fields: ["package", "version", "subpath", "imported"],
        paged: true,
      },
    ],
  },
];

export function definitionFor(query: string) {
  return groups
    .flatMap(({ queries }) => {
      return queries;
    })
    .find(({ name }) => {
      return name === query;
    });
}

export function isFilterable(query: QueryName) {
  return definitionFor(query)?.paged === true || query === "component-props";
}

export function labelFor(field: Field, definition: Definition): string {
  switch (field) {
    case "target":
      if (definition.targetLabel) {
        return definition.targetLabel;
      }
      if (definition.name.startsWith("component-")) {
        return "Component ID or module#binding";
      }
      if (definition.name.startsWith("module-")) {
        return "Module ID or project-relative path";
      }
      return "Workspace ID, name, or path";
    case "package":
      return "Package name";
    case "version":
      return "Version";
    case "subpath":
      return "Public subpath";
    case "imported":
      return "Exported name";
    case "prop":
      return "Prop name";
    case "maxDepth":
      return "Maximum depth";
  }
}

export function requestFrom(
  search: Record<string, string | Array<string> | undefined>,
): QueryRequest {
  const get = (field: string) => {
    const value = search[field];
    return typeof value === "string" && value.trim() !== "" ? value.trim() : undefined;
  };
  const number = (field: string, minimum: number, fallback?: number) => {
    const value = get(field);
    if (value === undefined) {
      return fallback;
    }
    const parsed = Number(value);
    if (!/^\d+$/.test(value) || !Number.isSafeInteger(parsed) || parsed < minimum) {
      throw new Error(`Invalid ${field}.`);
    }
    return parsed;
  };
  const name = get("query") ?? "workspaces";
  const definition = definitionFor(name);
  if (!definition) {
    throw new Error(`Unknown query: ${name}`);
  }
  const request: QueryRequest = {
    query: definition.name,
  };
  for (const field of definition.fields ?? []) {
    if (field === "maxDepth") {
      const depth = number(field, 0);
      if (depth !== undefined) {
        request.maxDepth = depth;
      }
    } else {
      const value = get(field);
      if (value === undefined) {
        throw new Error(`${labelFor(field, definition)} is required.`);
      }
      request[field] = value;
    }
  }
  for (const field of definition.optionalFields ?? []) {
    request[field] = get(field);
  }
  if (definition.paged) {
    request.page = number("page", 1, 1);
    request.pageSize = Math.min(number("pageSize", 1, 25) ?? 25, 100);
    const sort = get("sort");
    if (sort !== undefined) {
      request.sort = parseSort(sort);
    }
  }
  if (isFilterable(request.query)) {
    request.filter = get("filter");
  }
  return request;
}
