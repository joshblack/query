import "server-only";
import { execFile } from "node:child_process";
import { createRequire } from "node:module";
import { join } from "node:path";
import { promisify } from "node:util";
import { cacheLife } from "next/cache";
import { cache } from "react";
import type * as Native from "@joshblack/query";
import type { Project } from "../project-config";
import { runQuery, type QueryRequest, type QueryResult } from "./run-query";

const requireNative = createRequire(join(process.cwd(), "package.json"));
const execFileAsync = promisify(execFile);

function native() {
  return requireNative("@joshblack/query") as typeof Native;
}

type CallResult =
  | {
      ok: true;
      value: unknown;
    }
  | {
      ok: false;
      message: string;
    };

type Query = Exclude<keyof typeof Native, "nodeParents">;
type QueryOptions = Parameters<(typeof Native)[Query]>[0];

/**
 * Calls a binding function once per project commit and options. Failures
 * come back as values because errors lose their messages across the cache.
 */
async function callBinding(
  revision: string,
  name: Query,
  options: QueryOptions,
): Promise<CallResult> {
  "use cache";
  cacheLife("max");
  try {
    const fn = native()[name] as (options: QueryOptions) => Promise<unknown>;
    return {
      ok: true,
      value: await fn(options),
    };
  } catch (error) {
    return {
      ok: false,
      message: error instanceof Error ? error.message : `${name} failed.`,
    };
  }
}

/**
 * Reads the commit a project's checkout is on, so cached results refresh within
 * a minute of a pull. Uncommitted edits do not change it; restart the server to
 * see them. It is cached, not read per request, so link prefetches can render
 * the project's data ahead of a click.
 */
async function projectRevision(root: string) {
  "use cache";
  cacheLife("minutes");
  try {
    const { stdout } = await execFileAsync("git", ["rev-parse", "HEAD"], {
      cwd: root,
    });
    return stdout.trim();
  } catch {
    return "untracked";
  }
}

/** The binding, with each project query cached per commit. */
const binding = cache(async (root: string): Promise<typeof Native> => {
  const revision = await projectRevision(root);
  const uncached = native();
  return new Proxy(uncached, {
    get(target, name) {
      const value = Reflect.get(target, name);
      // Only wrap binding functions. Other names, like `then`, must stay
      // undefined so `await` does not treat this object as a promise.
      // `nodeParents` only decodes an ID, so it is fast and takes no project.
      if (typeof name !== "string" || typeof value !== "function" || name === "nodeParents") {
        return value;
      }
      return async (options: QueryOptions) => {
        const result = await callBinding(revision, name as Query, options);
        if (!result.ok) {
          throw new Error(result.message);
        }
        return result.value;
      };
    },
  });
});

export function nodeParents(id: string) {
  return native().nodeParents({
    id,
  });
}

export const projectWorkspaces = cache(async (root: string) => {
  const { rows } = await (
    await binding(root)
  ).listWorkspaces({
    root,
  });
  return rows;
});

export const projectWorkspaceIds = cache(async (root: string): Promise<ReadonlySet<string>> => {
  const rows = await projectWorkspaces(root);
  return new Set(
    rows.map(({ id }) => {
      return id;
    }),
  );
});

export const lookupWorkspace = cache(async (project: Project, selector: string) => {
  return (await binding(project.root)).lookupWorkspace({
    root: project.root,
    workspace: selector,
  });
});

/** Finds the path of a module from its ID, or from its path for modules in `node_modules`. */
export const lookupModulePath = cache(async (project: Project, module: string) => {
  const { path } = await (
    await binding(project.root)
  ).moduleSource({
    root: project.root,
    module,
  });
  return path;
});

export const lookupComponent = cache(async (project: Project, module: string, id: string) => {
  const { rows } = await (
    await binding(project.root)
  ).listModuleComponents({
    root: project.root,
    module,
  });
  return rows.find((row) => {
    return row.id === id;
  });
});

export const lookupEntrypoint = cache(async (project: Project, workspace: string, id: string) => {
  const { rows } = await (
    await binding(project.root)
  ).listWorkspaceEntrypoints({
    root: project.root,
    workspace,
  });
  return rows.find((row) => {
    return row.id === id;
  });
});

/** Counts how many project components render each project component. */
export const componentUsage = cache(async (project: Project) => {
  const query = await binding(project.root);
  const [components, reuse] = await Promise.all([
    query.listProjectComponents({
      root: project.root,
    }),
    query.listComponentReuse({
      root: project.root,
    }),
  ]);
  const counts = new Map(
    reuse.rows.flatMap(({ id, consumers }) => {
      return id ? [[id, consumers] as const] : [];
    }),
  );
  return components.rows.map(({ id }) => {
    return counts.get(id) ?? 0;
  });
});

export async function listProjectComponents(
  project: Project,
  options?: Pick<Native.ProjectPageOptions, "page" | "pageSize">,
) {
  return (await binding(project.root)).listProjectComponents({
    root: project.root,
    ...options,
  });
}

export async function listStyleImpact(
  project: Project,
  stylesheet: string,
  selector: string,
  options?: Omit<Native.StyleImpactOptions, "root" | "stylesheet" | "selector">,
) {
  const query = await binding(project.root);
  return query.listStyleImpact({
    root: project.root,
    stylesheet,
    selector,
    ...options,
  });
}

export async function queryLocalProject(
  project: Project,
  request: QueryRequest,
): Promise<QueryResult> {
  return runQuery(await binding(project.root), project.root, request);
}
