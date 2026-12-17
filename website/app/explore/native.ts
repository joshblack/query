import "server-only";
import { createRequire } from "node:module";
import { join } from "node:path";
import { io } from "next/cache";
import { cache } from "react";
import type {
  nodeParents as NodeParents,
  queryProject as QueryProject,
  QueryRequest,
} from "@joshblack/query";
import type { Project } from "../project-config";

const requireNative = createRequire(join(process.cwd(), "package.json"));

function native() {
  return requireNative("@joshblack/query") as {
    queryProject: typeof QueryProject;
    nodeParents: typeof NodeParents;
  };
}

export function nodeParents(id: string) {
  return native().nodeParents(id);
}

export const projectWorkspaceIds = cache(async (root: string): Promise<ReadonlySet<string>> => {
  await io();
  const { data } = await native().queryProject(root, {
    query: "workspaces",
  });
  const rows = (data as { rows: ReadonlyArray<{ id: string }> }).rows;
  return new Set(
    rows.map(({ id }) => {
      return id;
    }),
  );
});

export async function queryLocalProject(
  project: Project,
  request: QueryRequest,
): ReturnType<typeof QueryProject> {
  await io();
  return native().queryProject(project.root, request);
}
