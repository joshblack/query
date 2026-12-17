import { notFound, redirect } from "next/navigation";
import { Suspense } from "react";
import {
  packageExportDependents,
  packageExports,
  packageImportDependents,
  packageViews,
  selectView,
} from "../../../../../../../edges";
import Loading from "../../../../../../../loading";
import { NodeDetails, type Search } from "../../../../../../../node-details";
import { nodePath, pageLink } from "../../../../../../../nodes";
import { findProject, type ProjectParams } from "../../../../../../../project-config";

interface PackageProps {
  params: Promise<ProjectParams & { name: string; version: string; view?: Array<string> }>;
  searchParams: Promise<Search>;
}

export default function Package(props: PackageProps) {
  return (
    <Suspense fallback={<Loading />}>
      <PackageView {...props} />
    </Suspense>
  );
}

async function PackageView({ params, searchParams }: PackageProps) {
  const [{ name: encodedName, version: encodedVersion, view: segments, ...projectParams }, search] =
    await Promise.all([params, searchParams]);
  const project = await findProject(projectParams);
  let name: string;
  let version: string;
  try {
    name = decodeURIComponent(encodedName);
    version = decodeURIComponent(encodedVersion);
  } catch {
    notFound();
  }
  const pathname = nodePath(project.base, "packages", name, version);
  // Views used to be a `view` search param.
  if (!segments?.length && typeof search.view === "string") {
    const { view: legacy, ...rest } = search;
    redirect(pageLink(`${pathname}/${encodeURIComponent(legacy)}`, rest));
  }
  const subpath = typeof search.subpath === "string" ? search.subpath : undefined;
  const imported = typeof search.imported === "string" ? search.imported : undefined;
  const views = subpath
    ? [
        ...packageViews,
        packageExports,
        ...(imported ? [packageExportDependents, packageImportDependents] : []),
      ]
    : packageViews;
  const view = selectView(views, segments, subpath ? packageExports : packageViews[0]);
  if (!view) {
    notFound();
  }
  const viewPath = segments?.length ? `${pathname}/${encodeURIComponent(view.key)}` : pathname;
  return (
    <NodeDetails
      project={project}
      resultsTitle={view.label}
      path={viewPath.slice(project.base.length)}
      selection={{
        query: view.query,
        package: name,
        version,
        subpath,
        imported,
      }}
      search={search}
    />
  );
}
