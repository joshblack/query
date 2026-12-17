"use client";

import { usePathname, useSearchParams } from "next/navigation";
import {
  packageExportDependents,
  packageExports,
  packageImportDependents,
  packageViews,
  selectView,
  viewLink,
} from "./edges";
import { NodeHeader } from "./node-header";
import { nodePath, pageLink } from "./nodes";
import { describePackage } from "./package-info";
import { RelationshipNav, type RelationshipLink } from "./relationship-nav";

/**
 * The breadcrumbs, title, and views of a package page. They depend on the
 * `subpath` and `imported` search params, which layouts do not receive.
 */
export function PackageHeader({
  base,
  name,
  version,
}: {
  base: string;
  name: string;
  version: string;
}) {
  const search = useSearchParams();
  const subpath = search.get("subpath") ?? undefined;
  const imported = search.get("imported") ?? undefined;
  const pathname = nodePath(base, "packages", name, version);
  const segments = decodeURIComponent(usePathname())
    .slice(decodeURIComponent(pathname).length)
    .split("/")
    .filter(Boolean);
  const views = subpath
    ? [
        ...packageViews,
        packageExports,
        ...(imported ? [packageExportDependents, packageImportDependents] : []),
      ]
    : packageViews;
  const current = selectView(views, segments, subpath ? packageExports : packageViews[0]);
  const links: Array<RelationshipLink> = views.map((item) => {
    const href =
      item === packageExports || item.query === "used-package-exports"
        ? viewLink(pathname, item, { subpath })
        : item === packageExportDependents || item === packageImportDependents
          ? viewLink(pathname, item, { subpath, imported })
          : item === packageViews[0] && !subpath
            ? pathname
            : viewLink(pathname, item);
    return { label: item.label, href, current: item === current };
  });
  const info = describePackage(base, name, version, subpath, imported);
  return (
    <>
      <NodeHeader {...info} href={pageLink(pathname, { subpath, imported })} />
      <RelationshipNav links={links} />
    </>
  );
}
