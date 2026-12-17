import Link from "next/link";
import { Suspense } from "react";
import { queryLocalProject } from "../../../explore/native";
import { TableLoading } from "../../../loading";
import { NodeDetails } from "../../../node-details";
import { nodePath, type Search } from "../../../nodes";
import { findProject, type Project, type ProjectParams } from "../../../project-config";

const tables = [
  {
    title: "Workspaces",
    query: "workspaces",
    pageKey: "workspacesPage",
    columns: ["id", "path", "name"],
  },
  {
    title: "Components",
    query: "components",
    pageKey: "componentsPage",
    columns: ["binding", "path"],
  },
  { title: "Modules", query: "workspace-modules", pageKey: "modulesPage", columns: ["id", "path"] },
] as const;

export default function ProjectOverview({
  params,
  searchParams,
}: {
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}) {
  const project = findProject(params);
  return (
    <>
      <header className="flex flex-col gap-2">
        <h1 className="m-0 text-title-large">Project overview</h1>
        <Suspense fallback={<TableLoading label="Loading root workspace" />}>
          <RootWorkspace project={project} />
        </Suspense>
      </header>
      <div className="mt-2 flex flex-col gap-6 md:mt-4 md:gap-8">
        {tables.map(({ title, query, pageKey, columns }) => {
          return (
            <section key={query} aria-label={title} className="min-w-0">
              <Suspense fallback={<TableLoading title={title} columns={columns} />}>
                <NodeDetails
                  project={project}
                  resultsTitle={title}
                  path=""
                  selection={{ query, target: query === "workspace-modules" ? "." : undefined }}
                  search={searchParams}
                  pageKey={pageKey}
                />
              </Suspense>
            </section>
          );
        })}
      </div>
    </>
  );
}

async function RootWorkspace({ project: projectInput }: { project: Promise<Project> }) {
  const project = await projectInput;
  const result = await queryLocalProject(project, { query: "workspace", target: "." }).then(
    ({ data }) => {
      return {
        root: data as { id: string; path: string; name?: string },
      };
    },
    (problem: unknown) => {
      return {
        problem: problem instanceof Error ? problem.message : "Could not load the root workspace.",
      };
    },
  );
  if ("problem" in result) {
    return (
      <p role="alert" className="m-0 text-danger">
        {result.problem}
      </p>
    );
  }
  const { root } = result;
  return (
    <p className="m-0 text-muted">
      Root workspace:{" "}
      <Link href={nodePath(project.base, "workspaces", root.id)}>{root.name ?? root.path}</Link>
    </p>
  );
}
