import { Suspense } from "react";
import { TableLoading } from "../../../../loading";
import { NodeDetails, type Search } from "../../../../node-details";
import { findProject, type ProjectParams } from "../../../../project-config";

export default function Insights({
  params,
  searchParams,
}: {
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}) {
  return (
    <>
      <header className="flex flex-col gap-2">
        <h1 className="m-0 text-title-large">Insights</h1>
        <p className="m-0 text-muted">
          Components ranked by how many other project components render them. The JSX site count
          includes repeated renders in the same caller.
        </p>
      </header>
      <Suspense
        fallback={
          <TableLoading
            title="Component reuse"
            columns={["ID", "Component", "Package", "Module", "Reusing components", "JSX sites"]}
          />
        }
      >
        <NodeDetails
          project={findProject(params)}
          path="/insights"
          resultsTitle="Component reuse"
          selection={{ query: "component-reuse" }}
          search={searchParams}
        />
      </Suspense>
    </>
  );
}
