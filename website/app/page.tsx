import { Suspense } from "react";
import { projectCheckout } from "./explore/github-source";
import { ResultTable, type TableRow } from "./explore/result-table";
import { TableLoading } from "./loading";
import { listProjects } from "./project-config";

const columns = {
  name: "Project",
  repository: "Repository",
  commit: "Commit",
};

export default function Projects() {
  return (
    <>
      <h1 id="projects" className="m-0 text-title-large">
        Projects
      </h1>
      <Suspense
        fallback={<TableLoading label="Loading projects" columns={Object.values(columns)} />}
      >
        <ProjectTable />
      </Suspense>
    </>
  );
}

async function ProjectTable() {
  let rows: Array<TableRow>;
  try {
    const projects = await listProjects();
    rows = await Promise.all(
      projects.map(async (project) => {
        const checkout = await projectCheckout(project.root);
        const cells: TableRow["cells"] = {
          name: project.name,
        };
        const links: TableRow["links"] = {
          name: project.base,
        };
        if (checkout) {
          cells.repository = checkout.repo;
          cells.commit = checkout.sha.slice(0, 12);
          links.repository = `https://github.com/${checkout.repo}`;
          links.commit = `https://github.com/${checkout.repo}/tree/${checkout.sha}`;
        }
        return {
          id: project.name,
          cells,
          links,
          edges: {},
        };
      }),
    );
  } catch (problem) {
    return (
      <p role="alert" className="m-0 text-danger">
        {problem instanceof Error ? problem.message : "Could not load projects."}
      </p>
    );
  }
  return (
    <ResultTable
      headings={Object.keys(columns)}
      columnLabels={columns}
      labelledBy="projects"
      rows={rows}
    />
  );
}
