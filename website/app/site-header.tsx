"use client";

import {
  AlertIcon,
  GraphIcon,
  HomeIcon,
  PackageIcon,
  RepoIcon,
  SearchIcon,
  StackIcon,
} from "@primer/octicons-react";
import { UnderlineNav } from "@primer/react";
import Link from "next/link";
import { usePathname } from "next/navigation";
import { Suspense } from "react";
import styles from "./site-header.module.css";

const projectSections = [
  { label: "Overview", path: "", Icon: HomeIcon },
  { label: "Workspaces", path: "/workspaces", Icon: RepoIcon },
  { label: "Components", path: "/components", Icon: StackIcon },
  { label: "Packages", path: "/packages", Icon: PackageIcon },
  { label: "Insights", path: "/insights", Icon: GraphIcon },
  { label: "Splash zone", path: "/splash-zone", Icon: SearchIcon },
  { label: "Diagnostics", path: "/diagnostics", Icon: AlertIcon },
];

const siteSections = [{ label: "Projects", path: "/", Icon: RepoIcon }];

export function SiteHeader() {
  return (
    <header className="border-0 border-b-thin border-solid border-default bg-muted">
      <Suspense fallback={<HeaderContent />}>
        <ActiveHeaderContent />
      </Suspense>
    </header>
  );
}

function ActiveHeaderContent() {
  return <HeaderContent pathname={usePathname()} />;
}

/** Reads `/projects/[owner]/[repo]/...` without validating the project. */
function projectFrom(pathname: string | undefined) {
  const match = pathname && /^\/projects\/([^/]+)\/([^/]+)(?:\/([^/]+))?/.exec(pathname);
  if (!match) {
    return;
  }
  const [, owner, repo, segment] = match;
  return {
    name: `${decodeURIComponent(owner)}/${decodeURIComponent(repo)}`,
    base: `/projects/${owner}/${repo}`,
    segment,
  };
}

function HeaderContent({ pathname }: { pathname?: string }) {
  const project = projectFrom(pathname);
  return (
    <>
      <div className="page-gutter flex min-w-0 items-center gap-2 py-3 text-body-medium">
        <Link href="/" className={`${styles.brand} inline-flex min-h-7 items-center gap-2`}>
          <span>primer</span>
          <span className="text-muted">/</span>
          <span className={project ? undefined : "font-semibold"}>query</span>
        </Link>
        {project ? (
          <>
            <span className="text-muted">/</span>
            <Link href={project.base} className={`${styles.brand} truncate font-semibold`}>
              {project.name}
            </Link>
          </>
        ) : null}
      </div>
      <div className="page-gutter">
        {project ? (
          <Navigation
            pathname={pathname}
            sections={projectSections.map((section) => {
              return { ...section, path: project.base + section.path };
            })}
            current={
              project.segment === "modules" || project.segment === "entrypoints"
                ? `${project.base}/workspaces`
                : project.segment
                  ? `${project.base}/${project.segment}`
                  : project.base
            }
          />
        ) : (
          <Navigation
            pathname={pathname}
            sections={siteSections}
            current={pathname === "/" ? "/" : ""}
          />
        )}
      </div>
    </>
  );
}

function Navigation({
  pathname,
  sections,
  current,
}: {
  pathname?: string;
  sections: ReadonlyArray<(typeof projectSections)[number]>;
  current: string;
}) {
  return (
    <UnderlineNav aria-label="Primary" variant="flush" hideIconsBreakpoint="xsmall">
      {sections.map(({ label, path, Icon }) => {
        return (
          <UnderlineNav.Item
            key={path}
            as={Link}
            href={path}
            leadingVisual={<Icon aria-hidden="true" />}
            aria-current={
              pathname && path === current ? (pathname === path ? "page" : "location") : undefined
            }
          >
            {label}
          </UnderlineNav.Item>
        );
      })}
    </UnderlineNav>
  );
}
