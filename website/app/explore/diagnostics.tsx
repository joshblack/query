import { sourceFiles } from "./github-source";
import { queryLocalProject } from "./native";
import type { Project } from "../project-config";
import { ResultTable } from "./result-table";

interface Diagnostic {
  path?: string;
  message: string;
}

const invalidModule = /^Invalid module (.+?): (.*)$/s;

function parseDiagnostic(text: string): Diagnostic {
  const match = invalidModule.exec(text);
  if (!match) {
    return { message: text };
  }
  return {
    path: match[1],
    message: match[2],
  };
}

export async function ProjectDiagnostics({ project }: { project: Promise<Project> }) {
  const resolved = await project;
  const { diagnostics } = await queryLocalProject(resolved, {
    query: "components",
    page: 1,
    pageSize: 1,
  });
  const rows = diagnostics.map(parseDiagnostic);
  const sources = await sourceFiles(
    resolved.root,
    rows.flatMap(({ path }) => {
      return path ? [path] : [];
    }),
  );
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <h2 id="results-diagnostics" className="m-0 text-title-medium">
        {rows.length} diagnostic{rows.length === 1 ? "" : "s"}
      </h2>
      <ResultTable
        headings={["module", "message"]}
        columnLabels={{
          module: "Module",
          message: "Message",
        }}
        labelledBy="results-diagnostics"
        rows={rows.map(({ path, message }, index) => {
          const url = path ? sources.get(path) : undefined;
          const links: Record<string, string> = {};
          if (url) {
            links.module = url;
          }
          return {
            id: index,
            cells: {
              module: path,
              message,
            },
            links,
            edges: {},
          };
        })}
      />
    </div>
  );
}
