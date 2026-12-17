import { Suspense } from "react";
import Loading, { TableLoading } from "../../../../loading";
import { NodeDetails, type Search } from "../../../../node-details";
import { findProject, type ProjectParams } from "../../../../project-config";
import { SplashForm } from "./splash-form";

interface SplashZoneProps {
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}

export default function SplashZone(props: SplashZoneProps) {
  return (
    <>
      <header className="flex flex-col gap-2">
        <h1 className="m-0 text-title-large">Splash zone</h1>
        <p className="m-0 text-muted">
          Trace JSX usage of a component through its direct and downstream callers. Degree 1 means a
          direct render. A prop limits direct matches to explicit attributes and possible spreads.
        </p>
      </header>
      <Suspense fallback={<Loading />}>
        <SplashQuery {...props} />
      </Suspense>
    </>
  );
}

async function SplashQuery({ params, searchParams }: SplashZoneProps) {
  const [project, search] = await Promise.all([findProject(params), searchParams]);
  const target = selection(search.target);
  const packageName = selection(search.package);
  const prop = selection(search.prop);

  return (
    <>
      <SplashForm
        action={`${project.base}/splash-zone`}
        target={target}
        packageName={packageName}
        prop={prop}
      />
      {target ? (
        <Suspense
          fallback={
            <TableLoading
              title="Affected components"
              columns={["ID", "Component", "Module", "Degree", "Evidence", "Used at"]}
            />
          }
        >
          <NodeDetails
            project={project}
            path="/splash-zone"
            resultsTitle="Affected components"
            selection={{ query: "component-impact", target, package: packageName, prop }}
            search={search}
          />
        </Suspense>
      ) : null}
    </>
  );
}

function selection(value: Search[string]) {
  return typeof value === "string" ? value.trim() : "";
}
