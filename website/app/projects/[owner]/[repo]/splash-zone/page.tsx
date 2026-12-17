import { Suspense } from "react";
import Loading, { TableLoading } from "../../../../loading";
import { NodeDetails, type Search } from "../../../../node-details";
import { findProject, type ProjectParams } from "../../../../project-config";
import { SplashForm, StyleSplashForm } from "./splash-form";
import { StyleResults } from "./style-results";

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
          Trace JSX usage of a component through its callers, or find class uses and possible
          overrides for a CSS Modules selector.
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
  const stylesheet = selection(search.stylesheet);
  const selector =
    typeof search.selector === "string"
      ? search.selector.replace(/^[ \t\n\r\f]+|[ \t\n\r\f]+$/g, "")
      : "";
  const property = selection(search.property);
  const action = `${project.base}/splash-zone`;

  return (
    <>
      <section className="flex flex-col gap-3" aria-labelledby="component-search">
        <h2 id="component-search" className="m-0 text-title-medium">
          Search by component
        </h2>
        <SplashForm action={action} target={target} packageName={packageName} prop={prop} />
      </section>
      <section className="flex flex-col gap-3" aria-labelledby="style-search">
        <h2 id="style-search" className="m-0 text-title-medium">
          Search by CSS selector
        </h2>
        <StyleSplashForm
          action={action}
          stylesheet={stylesheet}
          selector={selector}
          property={property}
        />
      </section>
      {stylesheet && selector ? (
        <Suspense fallback={<Loading />}>
          <StyleResults
            project={project}
            stylesheet={stylesheet}
            selector={selector}
            property={property}
            search={search}
          />
        </Suspense>
      ) : target ? (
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
