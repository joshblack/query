import type { QueryRequest } from "@query/native";
import type { ReactNode } from "react";
import { codeToHtml } from "shiki";
import {
  componentViews,
  entrypointViews,
  moduleViews,
  packageViews,
  viewLink,
  workspaceViews,
  type View,
} from "../edges";
import { moduleLink, nodeLink, nodePath, splashZoneLink, type Search } from "../nodes";
import { sourceFiles } from "./github-source";
import { nodeParents, projectWorkspaceIds } from "./native";
import { definitionFor } from "./queries";
import type { Project } from "../project-config";
import { ResultPagination, ResultTable } from "./result-table";

type Row = Record<string, unknown>;

interface Page {
  rows: Array<Row>;
  totalRows: number;
  page: number;
  pageSize: number;
}

type Attribute =
  | { name: string; value: boolean | string | { expression: string } }
  | { spread: string };

type RenderNode =
  | { kind: "element"; tag: string; attributes: Array<Attribute>; children: Array<RenderNode> }
  | { kind: "fragment"; children: Array<RenderNode> }
  | { kind: "text" | "expression"; value: string };

type TypeOrigin = { module: string } | { package: string; export: string };

type PropsType =
  | {
      kind: "reference";
      name: string;
      origin: TypeOrigin | null;
      arguments: Array<PropsType>;
      target: PropsType | null;
    }
  | { kind: "intersection" | "union"; types: Array<PropsType> }
  | { kind: "object"; extends: Array<PropsType>; props: Array<string> }
  | { kind: "literal" | "unknown"; text: string };

interface JsDoc {
  description: string | null;
  deprecated: { message: string | null } | null;
  default: string | null;
  examples: Array<string>;
  see: Array<string>;
  tags: Array<{ tag: string; text: string | null }>;
}

interface ResolvedProp {
  name: string;
  type: string;
  optional: boolean;
  origin: { module: string; path: string } | { package: string } | null;
}

interface ComponentProps {
  type: PropsType | null;
  cast: PropsType | null;
  props: Array<Row>;
  resolved: { tsconfig: string; props: Array<ResolvedProp> } | null;
}

// Keep in sync with `resolved_columns` in packages/query-native/src/lib.rs so
// filters match these columns.
function resolvedRow({ origin, ...prop }: ResolvedProp): Row {
  if (origin && "module" in origin) {
    return {
      ...prop,
      moduleId: origin.module,
      modulePath: origin.path,
    };
  }
  return {
    ...prop,
    package: origin?.package ?? "TypeScript",
  };
}

function isPage(data: unknown): data is Page {
  return typeof data === "object" && data !== null && "rows" in data;
}

function attributeText(attribute: Attribute): string {
  if ("spread" in attribute) {
    return ` {...${attribute.spread}}`;
  }
  const { name, value } = attribute;
  if (value === true) {
    return ` ${name}`;
  }
  if (typeof value === "string") {
    return ` ${name}=${JSON.stringify(value)}`;
  }
  return ` ${name}={${typeof value === "object" ? value.expression : value}}`;
}

function Forest({ nodes }: { nodes: ReadonlyArray<RenderNode> }) {
  return (
    <ul className="my-1 border-0 border-l-thin border-solid border-default pl-4">
      {nodes.map((node, index) => {
        if (node.kind === "text" && !node.value.trim()) {
          return null;
        }
        if ("children" in node) {
          const label =
            node.kind === "fragment"
              ? "<>"
              : `<${node.tag}${node.attributes.map(attributeText).join("")}>`;
          return (
            <li key={index}>
              <code className="text-accent">{label}</code>
              {node.children.length > 0 ? <Forest nodes={node.children} /> : null}
            </li>
          );
        }
        return (
          <li key={index}>
            <code>
              {node.kind === "expression"
                ? `{${node.value}}`
                : node.value.trim().replace(/\s+/g, " ")}
            </code>
          </li>
        );
      })}
    </ul>
  );
}

function rowEdges(
  base: string,
  request: QueryRequest,
  row: Row,
  workspaceIds: ReadonlySet<string>,
  href?: string,
): Record<string, string> {
  if (request.query === "component-reuse") {
    const splashZone = splashZoneLink(base, row);
    return splashZone ? { "Splash zone": splashZone } : {};
  }
  if (!href) {
    return {};
  }
  const { id, moduleId, name, version } = row;
  const viewsFor = (views: ReadonlyArray<View>) => {
    return Object.fromEntries(
      views.map((view) => {
        return [view.label, viewLink(href, view)];
      }),
    );
  };
  if (typeof id === "string" && id.startsWith("w_")) {
    return viewsFor(workspaceViews.slice(1));
  }
  if (typeof id === "string" && /^(m|c|e)_/.test(id)) {
    const parents = nodeParents(id);
    const edges = id.startsWith("m_")
      ? viewsFor(moduleViews.slice(1))
      : id.startsWith("c_")
        ? viewsFor(componentViews.slice(1))
        : viewsFor(entrypointViews);
    const module = parents.moduleId ?? moduleId;
    if (
      typeof module === "string" &&
      typeof row.modulePath !== "string" &&
      typeof row.path !== "string"
    ) {
      edges.Module = moduleLink(base, module);
    }
    if (parents.workspaceId && workspaceIds.has(parents.workspaceId)) {
      edges.Workspace = nodePath(base, "workspaces", parents.workspaceId);
    }
    return edges;
  }
  if (typeof name === "string" && typeof version === "string") {
    return viewsFor(packageViews);
  }
  if (request.query === "package-entrypoints") {
    return { "Installed exports": href };
  }
  if (request.query === "used-package-entrypoints") {
    return { "Used exports": href };
  }
  if (request.query === "used-package-exports") {
    return { "Export dependents": href };
  }
  if (request.query === "package-entrypoint-exports") {
    return { "Import dependents": href };
  }
  return {};
}

type Span = {
  start: { line: number; column: number };
  end: { line: number; column: number };
};

async function Table({
  project,
  rows,
  request,
  labelledBy,
  footer,
}: {
  project: Project;
  rows: ReadonlyArray<Row>;
  request: QueryRequest;
  labelledBy: string;
  footer?: ReactNode;
}) {
  const analysisColumns: Readonly<Record<string, string>> | undefined =
    request.query === "component-reuse"
      ? {
          id: "ID",
          binding: "Component",
          package: "Package",
          module: "Module",
          consumers: "Reusing components",
          renderSites: "JSX sites",
        }
      : request.query === "component-impact"
        ? {
            id: "ID",
            binding: "Component",
            module: "Module",
            degree: "Degree",
            evidence: "Evidence",
            span: "Used at",
          }
        : undefined;
  const paths = new Set(
    rows.flatMap(({ spanPath }) => {
      return typeof spanPath === "string" ? [spanPath] : [];
    }),
  );
  const [sources, workspaceIds] = await Promise.all([
    sourceFiles(project.root, Array.from(paths)),
    rows.some(({ id }) => {
      return typeof id === "string" && /^(m|c|e)_/.test(id);
    })
      ? projectWorkspaceIds(project.root)
      : new Set<string>(),
  ]);
  const tableRows = rows.map((row, index) => {
    const { id, moduleId, modulePath, source, spanPath, path, span, ...fields } = row;
    const node = nodeLink(project.base, request, row);
    const links: Record<string, string> = {};
    if (node) {
      links[node.field] = node.href;
    }
    const cells = Object.fromEntries(
      Object.entries({ id, ...fields })
        .filter(([, value]) => {
          return value !== undefined;
        })
        .map(([field, value]) => {
          if (
            request.query === "component-impact" &&
            field === "evidence" &&
            typeof value === "string"
          ) {
            return [field, impactEvidence[value] ?? value];
          }
          return [field, typeof value === "string" ? value : JSON.stringify(value)];
        }),
    );
    const ownModule = typeof id === "string" && id.startsWith("m_");
    const definingModule =
      typeof id === "string" && id.startsWith("c_") ? nodeParents(id).moduleId : undefined;
    const relatedModule = moduleId ?? source ?? definingModule;
    const file = modulePath ?? path;
    if (typeof file === "string" && typeof relatedModule === "string") {
      cells.module = file;
      links.module = moduleLink(project.base, relatedModule, file);
    } else if (typeof file === "string") {
      cells.path = file;
      if (ownModule && node) {
        links.path = node.href;
      }
    }
    if (span && typeof span === "object") {
      const { start, end } = span as Span;
      cells.span = `${start.line}:${start.column}-${end.line}:${end.column}`;
      const url = typeof spanPath === "string" ? sources.get(spanPath) : undefined;
      if (url) {
        const lastLine = end.column === 1 ? end.line - 1 : end.line;
        links.span = `${url}#L${start.line}${lastLine > start.line ? `-L${lastLine}` : ""}`;
      }
    }
    return {
      id: typeof id === "string" ? id : index,
      cells,
      links,
      edges: rowEdges(project.base, request, row, workspaceIds, node?.href),
    };
  });
  const headings = analysisColumns
    ? Object.keys(analysisColumns)
    : Array.from(
        new Set([
          ...tableRows.flatMap(({ cells }) => {
            return Object.keys(cells);
          }),
        ]),
      );
  return (
    <ResultTable
      headings={headings}
      labelledBy={labelledBy}
      rows={tableRows}
      footer={footer}
      columnLabels={analysisColumns}
    />
  );
}

function TypeTree({ base, type }: { base: string; type: PropsType }): ReactNode {
  switch (type.kind) {
    case "reference": {
      const { origin } = type;
      return (
        <>
          <code>{type.name}</code>
          {type.arguments.length ? (
            <span className="text-muted">
              {" <"}
              {type.arguments.map((argument, index) => {
                return (
                  <span key={index}>
                    {index ? ", " : null}
                    <code>{typeText(argument)}</code>
                  </span>
                );
              })}
              {">"}
            </span>
          ) : null}{" "}
          {origin === null ? (
            <span className="text-muted">(unresolved)</span>
          ) : "package" in origin ? (
            <span className="text-muted">
              from <code>{origin.package}</code>
            </span>
          ) : (
            <a href={moduleLink(base, origin.module)}>module</a>
          )}
          {type.target ? <TypeList base={base} types={[type.target]} /> : null}
        </>
      );
    }
    case "intersection":
    case "union":
      return (
        <>
          <span className="text-muted">{type.kind}</span>
          <TypeList base={base} types={type.types} />
        </>
      );
    case "object":
      return (
        <>
          <span className="text-muted">object</span>{" "}
          {type.props.length ? <code>{`{ ${type.props.join(", ")} }`}</code> : null}
          {type.extends.length ? (
            <>
              {" "}
              <span className="text-muted">extends</span>
              <TypeList base={base} types={type.extends} />
            </>
          ) : null}
        </>
      );
    case "literal":
    case "unknown":
      return <code>{type.text}</code>;
  }
}

function TypeList({ base, types }: { base: string; types: ReadonlyArray<PropsType> }) {
  return (
    <ul className="my-1 border-0 border-l-thin border-solid border-default pl-4">
      {types.map((type, index) => {
        return (
          <li key={index}>
            <TypeTree base={base} type={type} />
          </li>
        );
      })}
    </ul>
  );
}

function typeText(type: PropsType): string {
  switch (type.kind) {
    case "reference":
      return type.arguments.length
        ? `${type.name}<${type.arguments.map(typeText).join(", ")}>`
        : type.name;
    case "intersection":
      return type.types.map(typeText).join(" & ");
    case "union":
      return type.types.map(typeText).join(" | ");
    case "object":
      return `{ ${type.props.join(", ")} }`;
    case "literal":
    case "unknown":
      return type.text;
  }
}

// Keep in sync with `prop_columns` in packages/query-native/src/lib.rs so filters
// match these columns.
function propRow({ jsdoc, ...row }: Row): Row {
  const doc = jsdoc as JsDoc | null;
  const tags = doc?.tags
    .filter(({ tag }) => {
      return !["deprecated", "default", "defaultValue", "example", "see"].includes(tag);
    })
    .map(({ tag }) => {
      return `@${tag}`;
    });
  return {
    ...row,
    docDefault: doc?.default ?? undefined,
    description: doc?.description ?? undefined,
    deprecated: doc?.deprecated ? (doc.deprecated.message ?? "Deprecated") : undefined,
    examples: doc?.examples.length ? doc.examples.join("\n\n") : undefined,
    see: doc?.see.length ? doc.see.join("\n") : undefined,
    tags: tags?.length ? tags.join(" ") : undefined,
  };
}

function PropsSummary({ base, data }: { base: string; data: ComponentProps }) {
  if (!data.type && !data.cast) {
    return null;
  }
  return (
    <dl className="m-0 flex flex-col gap-2">
      {data.type ? (
        <div>
          <dt className="font-semibold">Props type</dt>
          <dd className="m-0">
            <TypeTree base={base} type={data.type} />
          </dd>
        </div>
      ) : null}
      {data.cast ? (
        <div>
          <dt className="font-semibold">Cast</dt>
          <dd className="m-0">
            <TypeTree base={base} type={data.cast} />
          </dd>
        </div>
      ) : null}
    </dl>
  );
}

function ResolvedProps({
  project,
  request,
  resolved,
}: {
  project: Project;
  request: QueryRequest;
  resolved: NonNullable<ComponentProps["resolved"]>;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <h3 id="results-resolved-props" className="m-0 text-title-small">
        Resolved props
      </h3>
      <p className="m-0 text-muted">
        {resolved.props.length} props from the TypeScript checker using{" "}
        <code>{resolved.tsconfig}</code>
      </p>
      <Table
        project={project}
        request={request}
        rows={resolved.props.map(resolvedRow)}
        labelledBy="results-resolved-props"
      />
    </div>
  );
}

const impactEvidence: Readonly<Record<string, string>> = {
  "direct-render": "Direct JSX render",
  "explicit-prop": "Passes prop",
  "possible-spread": "May pass prop in a spread",
  downstream: "Renders an affected component",
  "possible-downstream": "Renders a possibly affected component",
};

async function highlight(source: string, lang: "tsx" | "jsx" | "typescript" | "javascript") {
  "use cache";
  return codeToHtml(source, {
    lang,
    themes: {
      light: "github-light",
      dark: "github-dark",
    },
  });
}

async function Source({ data }: { data: { path: string; source: string } }) {
  const ext = data.path.split(".").at(-1);
  const lang =
    ext === "tsx" || ext === "jsx" ? ext : ext?.endsWith("ts") ? "typescript" : "javascript";
  const html = await highlight(data.source, lang);
  return (
    <>
      <p className="font-mono text-muted">{data.path}</p>
      <div
        className="source overflow-hidden rounded-default border-thin border-solid border-default"
        dangerouslySetInnerHTML={{ __html: html }}
      />
    </>
  );
}

export async function Results({
  project,
  data,
  request,
  diagnostics,
  pathname,
  search,
  pageKey,
  title,
  filterControl,
}: {
  project: Project;
  data: unknown;
  request: QueryRequest;
  diagnostics: ReadonlyArray<string>;
  pathname: string;
  search: Search;
  pageKey: string;
  title?: string;
  filterControl?: ReactNode;
}) {
  const label = title ?? definitionFor(request.query)?.label ?? "Results";
  const headingId = `results-${request.query}`;
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <h2 id={headingId} className="m-0 text-title-medium">
        {label}
      </h2>
      {filterControl}
      {diagnostics.length ? (
        <details className="text-muted">
          <summary>
            {diagnostics.length} diagnostic{diagnostics.length === 1 ? "" : "s"}
          </summary>
          <ul>
            {diagnostics.map((text, index) => {
              return <li key={index}>{text}</li>;
            })}
          </ul>
        </details>
      ) : null}
      {isPage(data) ? (
        <Table
          project={project}
          request={request}
          rows={data.rows}
          labelledBy={headingId}
          footer={
            <ResultPagination
              label={label}
              page={data.page}
              pageSize={data.pageSize}
              totalRows={data.totalRows}
              pathname={pathname}
              search={search}
              pageKey={pageKey}
            />
          }
        />
      ) : request.query === "module-source" ? (
        <Source data={data as { path: string; source: string }} />
      ) : request.query === "component-props" ? (
        <>
          <PropsSummary base={project.base} data={data as ComponentProps} />
          <Table
            project={project}
            request={request}
            rows={(data as ComponentProps).props.map(propRow)}
            labelledBy={headingId}
          />
          {(data as ComponentProps).resolved ? (
            <ResolvedProps
              project={project}
              request={request}
              resolved={(data as ComponentProps).resolved!}
            />
          ) : null}
        </>
      ) : request.query === "component-render" ? (
        (data as Array<RenderNode>).length ? (
          <Forest nodes={data as Array<RenderNode>} />
        ) : (
          <p className="m-0">No JSX trees.</p>
        )
      ) : (
        <Table
          project={project}
          request={request}
          rows={Array.isArray(data) ? data : [data as Row]}
          labelledBy={headingId}
        />
      )}
    </div>
  );
}
