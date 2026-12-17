import "server-only";
import { statSync } from "node:fs";
import { cacheLife } from "next/cache";
import { notFound } from "next/navigation";

export interface Project {
  /** GitHub-style `owner/repo` name, unique across the configured projects. */
  name: string;
  /** Local checkout directory. Never send this to the client. */
  root: string;
  /** Site path for the project, such as `/projects/github/github-ui`. */
  base: string;
}

export interface ProjectParams {
  owner: string;
  repo: string;
}

const example = `QUERY_PROJECTS='[{"name":"owner/repo","root":"/path/to/checkout"}]'`;

function invalid(message: string): never {
  throw new Error(
    `${message} Set it in website/.env.local, for example ${example}, then restart the server.`,
  );
}

function parseProjects(raw: string | undefined): ReadonlyArray<Project> {
  if (!raw?.trim()) {
    invalid("QUERY_PROJECTS is not set.");
  }
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    invalid("QUERY_PROJECTS must be a JSON array.");
  }
  if (!Array.isArray(value) || value.length === 0) {
    invalid("QUERY_PROJECTS must be a non-empty JSON array.");
  }
  const names = new Set<string>();
  return value.map((entry: unknown, index) => {
    const { name, root } =
      typeof entry === "object" && entry !== null ? (entry as Record<string, unknown>) : {};
    if (typeof name !== "string" || !/^[\w.-]+\/[\w.-]+$/.test(name)) {
      invalid(`QUERY_PROJECTS[${index}].name must be an owner/repo name.`);
    }
    const key = name.toLowerCase();
    if (names.has(key)) {
      invalid(`QUERY_PROJECTS lists ${name} more than once.`);
    }
    names.add(key);
    let directory = false;
    try {
      directory = typeof root === "string" && root !== "" && statSync(root).isDirectory();
    } catch {
      directory = false;
    }
    if (!directory) {
      invalid(`QUERY_PROJECTS root for ${name} must be an existing directory.`);
    }
    return {
      name,
      root: root as string,
      base: `/projects/${name}`,
    };
  });
}

type Parsed = { ok: true; projects: ReadonlyArray<Project> } | { ok: false; message: string };

/**
 * Parses `QUERY_PROJECTS` once per server. It is cached, not read per request,
 * so link prefetches can render the project's data ahead of a click. Errors
 * are returned as values because thrown messages are hidden across the cache
 * boundary in production.
 */
async function readProjects(): Promise<Parsed> {
  "use cache";
  cacheLife("max");
  try {
    return {
      ok: true,
      projects: parseProjects(process.env.QUERY_PROJECTS),
    };
  } catch (error) {
    return {
      ok: false,
      message: error instanceof Error ? error.message : String(error),
    };
  }
}

export async function listProjects(): Promise<ReadonlyArray<Project>> {
  const parsed = await readProjects();
  if (!parsed.ok) {
    throw new Error(parsed.message);
  }
  return parsed.projects;
}

export async function findProject(params: ProjectParams | Promise<ProjectParams>) {
  const { owner, repo } = await params;
  const name = `${owner}/${repo}`.toLowerCase();
  const project = (await listProjects()).find((entry) => {
    return entry.name.toLowerCase() === name;
  });
  if (!project) {
    notFound();
  }
  return project;
}
