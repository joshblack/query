import "server-only";
import { createRequire } from "node:module";
import { join } from "node:path";
import { io } from "next/cache";
import { cache } from "react";
import type * as Native from "@joshblack/query";
import type { Project } from "../project-config";
import { runQuery, type QueryRequest, type QueryResult } from "./run-query";

const requireNative = createRequire(join(process.cwd(), "package.json"));

function native() {
  return requireNative("@joshblack/query") as typeof Native;
}

export function nodeParents(id: string) {
  return native().nodeParents(id);
}

export const projectWorkspaceIds = cache(async (root: string): Promise<ReadonlySet<string>> => {
  await io();
  const { rows } = await native().listWorkspaces(root);
  return new Set(
    rows.map(({ id }) => {
      return id;
    }),
  );
});

export async function lookupWorkspace(project: Project, selector: string) {
  await io();
  return native().lookupWorkspace(project.root, selector);
}

export async function listProjectComponents(project: Project, options?: Native.PageOptions) {
  await io();
  return native().listProjectComponents(project.root, options);
}

export async function queryLocalProject(
  project: Project,
  request: QueryRequest,
): Promise<QueryResult> {
  await io();
  return runQuery(native(), project.root, request);
}
