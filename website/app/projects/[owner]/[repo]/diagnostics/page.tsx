import { Suspense } from "react";
import { ProjectDiagnostics } from "../../../../explore/diagnostics";
import { TableLoading } from "../../../../loading";
import { findProject, type ProjectParams } from "../../../../project-config";

export default function Diagnostics({ params }: { params: Promise<ProjectParams> }) {
  return (
    <>
      <header className="flex flex-col gap-2">
        <h1 className="m-0 text-title-large">Diagnostics</h1>
        <p className="m-0 text-muted">
          Modules that could not be analyzed while scanning the project. Results from these modules
          are missing from other views.
        </p>
      </header>
      <Suspense fallback={<TableLoading title="Diagnostics" columns={["Module", "Message"]} />}>
        <ProjectDiagnostics project={findProject(params)} />
      </Suspense>
    </>
  );
}
