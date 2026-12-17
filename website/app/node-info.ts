import "server-only";
import type { Workspace } from "@joshblack/query";
import {
  lookupComponent,
  lookupEntrypoint,
  lookupModulePath,
  lookupWorkspace,
  nodeParents,
  projectWorkspaces,
} from "./explore/native";
import type { Crumb, NodeFact } from "./node-header";
import { moduleLink, nodePath } from "./nodes";
import { specifier } from "./package-info";
import type { Project } from "./project-config";

export interface NodeInfo {
  kind: string;
  title: string;
  code?: boolean;
  crumbs: ReadonlyArray<Crumb>;
  facts: ReadonlyArray<NodeFact>;
}

function optional<T>(promise: Promise<T>) {
  return promise.catch(() => {
    return undefined;
  });
}

function workspaceTitle(workspace: Workspace) {
  return workspace.name ?? workspace.path;
}

function contains(parent: string, child: string) {
  return parent === "." ? child !== "." : child.startsWith(`${parent}/`);
}

/**
 * Links to the project workspaces that enclose a workspace, outermost first,
 * ending with the workspace itself unless `self` is false.
 */
async function workspaceCrumbs(
  project: Project,
  workspaceId: string | undefined,
  self = true,
): Promise<Array<Crumb>> {
  const workspaces = await projectWorkspaces(project.root);
  const workspace = workspaces.find(({ id }) => {
    return id === workspaceId;
  });
  if (!workspace) {
    return [];
  }
  const trail = workspaces
    .filter((ancestor) => {
      return (self && ancestor === workspace) || contains(ancestor.path, workspace.path);
    })
    .toSorted((a, b) => {
      return (a.path === "." ? 0 : a.path.length) - (b.path === "." ? 0 : b.path.length);
    });
  return [
    {
      label: "Workspaces",
      href: `${project.base}/workspaces`,
    },
    ...trail.map((entry) => {
      return {
        label: workspaceTitle(entry),
        href: nodePath(project.base, "workspaces", entry.id),
      };
    }),
  ];
}

function idFact(id: string): NodeFact {
  return {
    label: "ID",
    value: id,
    code: true,
  };
}

/** Describes a workspace, module, component, or entrypoint for the top of its page. */
export async function describeNode(
  project: Project,
  collection: string,
  id: string,
): Promise<NodeInfo> {
  const parents = nodeParents(id);
  switch (collection) {
    case "workspaces": {
      const [workspace, crumbs] = await Promise.all([
        optional(lookupWorkspace(project, id)),
        workspaceCrumbs(project, id, false),
      ]);
      return {
        kind: "Workspace",
        title: workspace ? workspaceTitle(workspace) : id,
        crumbs: crumbs.length
          ? crumbs
          : [
              {
                label: "Workspaces",
                href: `${project.base}/workspaces`,
              },
            ],
        facts: [
          ...(workspace?.name
            ? [
                {
                  label: "Path",
                  value: workspace.path,
                  code: true,
                },
              ]
            : []),
          idFact(id),
        ],
      };
    }
    case "modules": {
      const [modulePath, crumbs] = await Promise.all([
        optional(lookupModulePath(project, id)),
        workspaceCrumbs(project, parents.workspaceId),
      ]);
      return {
        kind: "Module",
        title: modulePath ?? id,
        code: true,
        crumbs,
        facts: [idFact(id)],
      };
    }
    case "components": {
      const moduleId = parents.moduleId;
      const [component, crumbs] = await Promise.all([
        moduleId ? optional(lookupComponent(project, moduleId, id)) : undefined,
        workspaceCrumbs(project, parents.workspaceId),
      ]);
      const moduleCrumb =
        moduleId && component
          ? {
              label: component.modulePath,
              href: moduleLink(project.base, moduleId, component.modulePath),
            }
          : undefined;
      return {
        kind: "Component",
        title: component?.binding ?? id,
        code: true,
        crumbs: moduleCrumb ? [...crumbs, moduleCrumb] : crumbs,
        facts: [
          ...(moduleCrumb && component
            ? [
                {
                  label: "Defined at",
                  value: `${component.modulePath}:${component.span.start.line}`,
                  href: moduleCrumb.href,
                  code: true,
                },
              ]
            : []),
          idFact(id),
        ],
      };
    }
    case "entrypoints": {
      const workspaceId = parents.workspaceId;
      const [entrypoint, workspaceName, crumbs] = await Promise.all([
        workspaceId ? optional(lookupEntrypoint(project, workspaceId, id)) : undefined,
        workspaceId
          ? optional(lookupWorkspace(project, workspaceId)).then((workspace) => {
              return workspace?.name;
            })
          : undefined,
        workspaceCrumbs(project, workspaceId),
      ]);
      const workspace = crumbs.at(-1);
      const title = entrypoint
        ? workspaceName
          ? specifier(workspaceName, entrypoint.subpath)
          : entrypoint.subpath
        : id;
      return {
        kind: "Workspace entrypoint",
        title,
        code: true,
        crumbs: workspace
          ? [
              ...crumbs,
              {
                label: "Entrypoints",
                href: `${workspace.href}/entrypoints`,
              },
            ]
          : crumbs,
        facts: [
          ...(entrypoint
            ? [
                {
                  label: "Subpath",
                  value: entrypoint.subpath,
                  code: true,
                },
                {
                  label: "Module",
                  value: entrypoint.modulePath,
                  href: moduleLink(project.base, entrypoint.moduleId, entrypoint.modulePath),
                  code: true,
                },
              ]
            : []),
          idFact(id),
        ],
      };
    }
    default:
      throw new Error(`Unknown node collection: ${collection}`);
  }
}
