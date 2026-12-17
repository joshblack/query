import { Suspense } from "react";
import { InsightGrid } from "../../../../explore/insight-card";
import { UsageInsights } from "../../../../explore/usage-histogram";
import { InsightCardsLoading, TableLoading } from "../../../../loading";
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
          How much components in this project build on each other. Used by counts the other
          components in this project that render a component, so it leaves out use from outside the
          project. JSX sites include repeated renders in the same caller.
        </p>
      </header>
      <InsightGrid>
        <Suspense fallback={<InsightCardsLoading label="Loading component usage" cards={3} />}>
          <Usage params={params} />
        </Suspense>
      </InsightGrid>
      <Suspense
        fallback={
          <TableLoading
            title="Component reuse"
            columns={["ID", "Component", "Package", "Module", "Used by", "JSX sites"]}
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

async function Usage({ params }: { params: Promise<ProjectParams> }) {
  return <UsageInsights project={await findProject(params)} />;
}
