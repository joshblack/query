import { notFound } from "next/navigation";
import { Suspense, type ReactNode } from "react";
import { nodeCollection, viewLink } from "../../../../../edges";
import { NodeHeaderLoading } from "../../../../../loading";
import { NodeHeader } from "../../../../../node-header";
import { describeNode } from "../../../../../node-info";
import { nodePath } from "../../../../../nodes";
import { findProject, type ProjectParams } from "../../../../../project-config";
import { RelationshipNav } from "../../../../../relationship-nav";

type NodeParams = Promise<ProjectParams & { collection: string; id: string }>;

/** Keeps a node's header and views in place while its views load. */
export default function NodeLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: NodeParams;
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

async function Header({ params }: { params: NodeParams }) {
  const { collection, id, ...projectParams } = await params;
  const project = await findProject(projectParams);
  const entity = nodeCollection(collection, id);
  if (!entity) {
    notFound();
  }
  const pathname = nodePath(project.base, collection, id);
  const info = await describeNode(project, collection, id);
  return (
    <>
      <NodeHeader {...info} href={pathname} />
      <RelationshipNav
        keep={["path"]}
        links={entity.views.map((view, index) => {
          return {
            label: view.label,
            href: index === 0 ? pathname : viewLink(pathname, view),
          };
        })}
      />
    </>
  );
}
