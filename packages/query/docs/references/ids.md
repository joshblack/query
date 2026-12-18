# IDs

**Use when:** passing IDs between queries, or finding the workspace or module
that owns an ID with `nodeParents`.

## ID kinds

Results identify items with opaque string IDs. The prefix tells you the kind:

| Prefix | Kind       | Example                               | Accepted by                                       |
| :----- | :--------- | :------------------------------------ | :------------------------------------------------ |
| `w_`   | Workspace  | `w_OxtEyuHeqVA`                       | Workspace selectors                               |
| `m_`   | Module     | `m_OxtEyuHeqVAMyqKJ2NU3h0`            | Module selectors, and the module part of a selector |
| `c_`   | Component  | `c_OxtEyuHeqVAMyqKJ2NU3h0iWyU_0Hoh_A` | Component selectors, including `listComponentImpact` |
| `e_`   | Entrypoint | `e_q4qBWj1zWtMoSfZyf6vklg`            | `listWorkspaceEntrypointExports`                    |

IDs are hashes of project-relative paths, subpaths, and bindings:

- The same file, workspace, or binding gets the same ID across calls and
  processes, as long as it does not move or get renamed.
- IDs are relative to the root you pass. Use them with the same root.
- Do not build or parse IDs yourself. Use the `path`, `modulePath`, `subpath`,
  and `binding` fields for display, and pass IDs back as they are.

## Finding parents with `nodeParents`

Pass `{ id }` to `nodeParents` to get the owning workspace and module without
opening the project. It runs synchronously and does not take `root`.

```ts
function nodeParents(options: { id: string }): {
  workspaceId?: string;
  moduleId?: string;
};
```

```ts
import { nodeParents } from "@joshblack/query";

nodeParents({
  id: "c_OxtEyuHeqVAMyqKJ2NU3h0iWyU_0Hoh_A",
});
// { workspaceId: "w_OxtEyuHeqVA", moduleId: "m_OxtEyuHeqVAMyqKJ2NU3h0" }

nodeParents({
  id: "m_OxtEyuHeqVAMyqKJ2NU3h0",
});
// { workspaceId: "w_OxtEyuHeqVA" }

nodeParents({
  id: "w_OxtEyuHeqVA",
});
// {}
```

| Input      | `workspaceId`                                   | `moduleId`              |
| :--------- | :---------------------------------------------- | :---------------------- |
| Component  | The workspace that owns its module, if any      | The defining module     |
| Module     | The workspace that owns it, if any (see below)  | Not set                 |
| Entrypoint | The workspace that declares it                  | Not set                 |
| Workspace  | Not set                                         | Not set                 |
| Other text | Not set                                         | Not set                 |

A module outside every workspace has no `workspaceId`. A module in an
installed package (under `node_modules`) gets a `workspaceId` for its package
directory instead. That ID is not a project workspace, so workspace queries
reject it. A string that is not a valid ID returns `{}`. Missing or non-string
`id` fields throw an error.

Pass the returned IDs to `lookupWorkspace`, `listWorkspaceModules`,
`moduleSource`, and other queries to walk up from a result.
