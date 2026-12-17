import { notFound, redirect } from "next/navigation";
import { Suspense } from "react";
import { nodeCollection, selectView } from "../../../../../../edges";
import Loading from "../../../../../../loading";
import { NodeDetails, type Search } from "../../../../../../node-details";
import { nodePath, pageLink } from "../../../../../../nodes";
import { findProject, type ProjectParams } from "../../../../../../project-config";

interface EntityProps {
  params: Promise<ProjectParams & { collection: string; id: string; view?: Array<string> }>;
  searchParams: Promise<Search>;
}

export default function Entity(props: EntityProps) {
  return (
    <Suspense fallback={<Loading />}>
      <EntityView {...props} />
    </Suspense>
  );
}

async function EntityView({ params, searchParams }: EntityProps) {
  const [{ collection, id, view: segments, ...projectParams }, search] = await Promise.all([
    params,
    searchParams,
  ]);
  const project = await findProject(projectParams);
  const entity = nodeCollection(collection, id);
  if (!entity) {
    notFound();
  }
  const pathname = nodePath(project.base, collection, id);
  // Views used to be a `view` search param.
  if (!segments?.length && typeof search.view === "string") {
    const { view: legacy, ...rest } = search;
    redirect(pageLink(`${pathname}/${encodeURIComponent(legacy)}`, rest));
  }
  const view = selectView(entity.views, segments, entity.views[0]);
  if (!view) {
    notFound();
  }
  // Modules in `node_modules` keep their path so queries can find them.
  const path = typeof search.path === "string" ? search.path : undefined;
  const viewPath =
    view === entity.views[0] ? pathname : `${pathname}/${encodeURIComponent(view.key)}`;
  return (
    <NodeDetails
      project={project}
      resultsTitle={view.label}
      path={viewPath.slice(project.base.length)}
      selection={{ query: view.query, target: collection === "modules" ? (path ?? id) : id }}
      search={search}
    />
  );
}
