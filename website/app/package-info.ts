import type { Crumb } from "./node-header";
import type { NodeInfo } from "./node-info";
import { nodePath, pageLink } from "./nodes";

/** The import specifier for a package entrypoint, such as `@primer/react/experimental`. */
export function specifier(name: string, subpath: string) {
  return subpath === "." ? name : `${name}${subpath.replace(/^\./, "")}`;
}

/** Describes a package, or one of its entrypoints or exports, for the top of its page. */
export function describePackage(
  base: string,
  name: string,
  version: string,
  subpath: string | undefined,
  imported: string | undefined,
): NodeInfo {
  const packageHref = nodePath(base, "packages", name, version);
  const crumbs: Array<Crumb> = [
    {
      label: "Packages",
      href: `${base}/packages`,
    },
  ];
  const versionFact = {
    label: "Version",
    value: version,
    code: true,
  };
  if (subpath === undefined) {
    return {
      kind: "Package",
      title: `${name}@${version}`,
      code: true,
      crumbs,
      facts: [],
    };
  }
  crumbs.push({
    label: `${name}@${version}`,
    href: packageHref,
  });
  if (imported === undefined) {
    return {
      kind: "Package entrypoint",
      title: specifier(name, subpath),
      code: true,
      crumbs,
      facts: [versionFact],
    };
  }
  crumbs.push({
    label: specifier(name, subpath),
    href: pageLink(`${packageHref}/exports`, {
      subpath,
    }),
  });
  return {
    kind: "Package export",
    title: imported,
    code: true,
    crumbs,
    facts: [
      {
        label: "Entrypoint",
        value: specifier(name, subpath),
        code: true,
      },
      versionFact,
    ],
  };
}
