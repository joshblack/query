import { Suspense } from "react";
import { TableLoading } from "./loading";
import { NodeDetails, type Search } from "./node-details";
import { findProject, type ProjectParams } from "./project-config";

export function BrowsePage({
  title,
  query,
  params,
  searchParams,
}: {
  title: string;
  query: "workspaces" | "components" | "packages";
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}) {
  const columns =
    query === "workspaces"
      ? ["id", "path", "name"]
      : query === "components"
        ? ["binding", "path"]
        : ["name", "version"];
  return (
    <>
      <h1 className="m-0 text-title-large">{title}</h1>
      <Suspense
        fallback={<TableLoading label={`Loading ${title.toLowerCase()}`} columns={columns} />}
      >
        <NodeDetails
          project={findProject(params)}
          path={`/${query}`}
          selection={{ query }}
          search={searchParams}
        />
      </Suspense>
    </>
  );
}
