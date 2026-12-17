import { notFound } from "next/navigation";
import { Suspense } from "react";
import {
  componentViews,
  entrypointViews,
  moduleViews,
  viewLink,
  workspaceViews,
} from "../../../../../edges";
import { nodeParents, projectWorkspaceIds, queryLocalProject } from "../../../../../explore/native";
import Loading from "../../../../../loading";
import { NodeDetails, type Search } from "../../../../../node-details";
import { moduleLink, nodePath, pageLink } from "../../../../../nodes";
import { findProject, type Project, type ProjectParams } from "../../../../../project-config";
import type { RelationshipLink } from "../../../../../relationship-nav";

interface EntityProps {
  params: Promise<ProjectParams & { collection: string; id: string }>;
  searchParams: Promise<Search>;
}

export default function Entity(props: EntityProps) {
  return (
    <Suspense fallback={<Loading />}>
      <EntityDetails {...props} />
    </Suspense>
  );
}

async function EntityDetails({ params, searchParams }: EntityProps) {
  const [{ collection, id, ...projectParams }, search] = await Promise.all([params, searchParams]);
  const project = await findProject(projectParams);
  const entity = entities.find((entry) => {
    return entry.collection === collection && id.startsWith(entry.prefix);
  });
  if (!entity) {
    notFound();
  }
  const view =
    entity.views.find(({ key }) => {
      return key === search.view;
    }) ?? entity.views[0];
  const pathname = nodePath(project.base, collection, id);
  const modulePath =
    collection === "modules" && typeof search.path === "string" ? search.path : undefined;
  const baseSearch = { path: modulePath };
  const links: Array<RelationshipLink> = entity.views.map((item, index) => {
    return {
      label: item.label,
      href: index === 0 ? pageLink(pathname, baseSearch) : viewLink(pathname, item, baseSearch),
      current: item === view,
    };
  });
  const parents = nodeParents(id);
  if (parents.workspaceId && (await projectWorkspaceIds(project.root)).has(parents.workspaceId)) {
    links.push({
      label: "Workspace",
      href: nodePath(project.base, "workspaces", parents.workspaceId),
    });
  }
  if (parents.moduleId) {
    links.push({
      label: "Module",
      href: moduleLink(
        project.base,
        parents.moduleId,
        typeof search.path === "string" ? search.path : undefined,
      ),
    });
  }
  const title = await entityTitle(project, entity.title, collection, id, view.query);
  return (
    <NodeDetails
      project={project}
      title={title}
      resultsTitle={view.label}
      path={pathname.slice(project.base.length)}
      selection={{ query: view.query, target: modulePath ?? id }}
      search={search}
      links={links}
    />
  );
}

const entities = [
  { collection: "workspaces", prefix: "w_", title: "Workspace", views: workspaceViews },
  { collection: "modules", prefix: "m_", title: "Module", views: moduleViews },
  { collection: "components", prefix: "c_", title: "Component", views: componentViews },
  {
    collection: "entrypoints",
    prefix: "e_",
    title: "Workspace entrypoint",
    views: entrypointViews,
  },
];

async function entityTitle(
  project: Project,
  title: string,
  collection: string,
  id: string,
  query: string,
) {
  if (collection === "workspaces" && query !== "workspace") {
    const workspace = await queryLocalProject(project, { query: "workspace", target: id }).catch(
      () => {
        return undefined;
      },
    );
    const data = workspace?.data;
    if (typeof data === "object" && data !== null) {
      if ("name" in data && typeof data.name === "string") {
        return data.name;
      }
      if ("path" in data && typeof data.path === "string") {
        return data.path;
      }
    }
  }
  return title;
}
