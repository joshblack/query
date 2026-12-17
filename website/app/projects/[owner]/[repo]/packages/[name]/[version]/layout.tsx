import { notFound } from "next/navigation";
import { Suspense, type ReactNode } from "react";
import { NodeHeaderLoading } from "../../../../../../loading";
import { PackageHeader } from "../../../../../../package-header";
import { findProject, type ProjectParams } from "../../../../../../project-config";

type PackageParams = Promise<ProjectParams & { name: string; version: string }>;

/** Keeps a package's header and views in place while its views load. */
export default function PackageLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: PackageParams;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-4">
      <Suspense fallback={<NodeHeaderLoading />}>
        <Header params={params} />
      </Suspense>
      {children}
    </div>
  );
}

async function Header({ params }: { params: PackageParams }) {
  const { name, version, ...projectParams } = await params;
  const project = await findProject(projectParams);
  let decoded: { name: string; version: string };
  try {
    decoded = {
      name: decodeURIComponent(name),
      version: decodeURIComponent(version),
    };
  } catch {
    notFound();
  }
  return <PackageHeader base={project.base} {...decoded} />;
}
