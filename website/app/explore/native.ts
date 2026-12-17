import "server-only";
import { createRequire } from "node:module";
import { join } from "node:path";
import { io } from "next/cache";
import type {
  nodeParents as NodeParents,
  queryProject as QueryProject,
  QueryRequest,
} from "@query/native";
import type { Project } from "../project-config";

const requireNative = createRequire(join(process.cwd(), "package.json"));

function native() {
  return requireNative("@query/native") as {
    queryProject: typeof QueryProject;
    nodeParents: typeof NodeParents;
  };
}

export function nodeParents(id: string) {
  return native().nodeParents(id);
}

export async function queryLocalProject(
  project: Project,
  request: QueryRequest,
): ReturnType<typeof QueryProject> {
  await io();
  return native().queryProject(project.root, request);
}
