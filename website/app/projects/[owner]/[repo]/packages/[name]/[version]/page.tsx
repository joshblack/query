import { notFound } from "next/navigation";
import { Suspense } from "react";
import {
  packageExportDependents,
  packageExports,
  packageImportDependents,
  packageViews,
  viewLink,
} from "../../../../../../edges";
import Loading from "../../../../../../loading";
import { NodeDetails, type Search } from "../../../../../../node-details";
import { nodePath, pageLink } from "../../../../../../nodes";
import { findProject, type ProjectParams } from "../../../../../../project-config";
import type { RelationshipLink } from "../../../../../../relationship-nav";

interface PackageProps {
  params: Promise<ProjectParams & { name: string; version: string }>;
  searchParams: Promise<Search>;
}

export default function Package(props: PackageProps) {
  return (
    <Suspense fallback={<Loading />}>
      <PackageDetails {...props} />
    </Suspense>
  );
}

async function PackageDetails({ params, searchParams }: PackageProps) {
  const [{ name: encodedName, version: encodedVersion, ...projectParams }, search] =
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
  const subpath = typeof search.subpath === "string" ? search.subpath : undefined;
  const imported = typeof search.imported === "string" ? search.imported : undefined;
  const pathname = nodePath(project.base, "packages", name, version);
  const views = subpath
    ? [
        ...packageViews,
        packageExports,
        ...(imported ? [packageExportDependents, packageImportDependents] : []),
      ]
    : packageViews;
  const view =
    views.find(({ key }) => {
      return key === search.view;
    }) ?? (subpath ? packageExports : packageViews[0]);
  const links: Array<RelationshipLink> = views.map((item) => {
    const href =
      item === packageViews[0]
        ? pageLink(pathname, {})
        : item === packageExports || item.query === "used-package-exports"
          ? viewLink(pathname, item, { subpath })
          : item === packageExportDependents || item === packageImportDependents
            ? viewLink(pathname, item, { subpath, imported })
            : viewLink(pathname, item);
    return { label: item.label, href, current: item === view };
  });
  return (
    <NodeDetails
      project={project}
      title={`${name}@${version}${subpath ? ` ${subpath}` : ""}${imported ? ` · ${imported}` : ""}`}
      resultsTitle={view.label}
      path={pathname.slice(project.base.length)}
      selection={{
        query: view.query,
        package: name,
        version,
        subpath,
        imported,
      }}
      search={search}
      links={links}
    />
  );
}
