import type { QueryRequest } from "./explore/run-query";
import { queryLocalProject } from "./explore/native";
import { definitionFor, isFilterable, requestFrom } from "./explore/queries";
import { Results } from "./explore/results";
import { TableFilter } from "./explore/table-filter";
import type { Search } from "./nodes";
import type { Project } from "./project-config";
import { RelationshipNav, type RelationshipLink } from "./relationship-nav";
export type { Search } from "./nodes";

interface DetailProps {
  project: Project | Promise<Project>;
  title?: string;
  resultsTitle?: string;
  /** Path within the project, such as `/workspaces`; empty for the overview. */
  path: string;
  selection: Pick<
    QueryRequest,
    "query" | "target" | "package" | "version" | "subpath" | "imported" | "prop"
  >;
  search?: Search | Promise<Search>;
  pageKey?: string;
  links?: ReadonlyArray<RelationshipLink>;
}

export async function NodeDetails({
  project: projectInput,
  title,
  resultsTitle,
  path,
  selection,
  search,
  pageKey = "page",
  links,
}: DetailProps) {
  const [project, filters = {}] = await Promise.all([projectInput, search]);
  const pathname = project.base + path;
  const filterKey = pageKey === "page" ? "filter" : pageKey.replace(/Page$/, "Filter");
  const filterControl = isFilterable(selection.query) ? (
    <TableFilter
      label={resultsTitle ?? definitionFor(selection.query)?.label ?? "results"}
      pathname={pathname}
      search={filters}
      filterKey={filterKey}
      pageKey={pageKey}
    />
  ) : null;
  const navigation = links?.length ? <RelationshipNav links={links} /> : null;
  const result = await loadDetails(project, () => {
    return requestFrom({
      page: filters[pageKey],
      pageSize: filters.pageSize,
      filter: filters[filterKey],
      ...selection,
    });
  });
  if ("problem" in result) {
    return (
      <div className="flex min-w-0 flex-col gap-4">
        {title ? <h1 className="m-0 wrap-anywhere text-title-large">{title}</h1> : null}
        {navigation}
        {filterControl}
        <p role="alert" className="m-0 text-danger">
          {result.problem}
        </p>
      </div>
    );
  }
  const { request, data, diagnostics } = result;
  const name = data && typeof data === "object" && "name" in data ? data.name : undefined;
  const dataPath = data && typeof data === "object" && "path" in data ? data.path : undefined;
  const heading = typeof name === "string" ? name : typeof dataPath === "string" ? dataPath : title;
  return (
    <div className="flex min-w-0 flex-col gap-4">
      {heading ? <h1 className="m-0 wrap-anywhere text-title-large">{heading}</h1> : null}
      {navigation}
      <Results
        project={project}
        request={request}
        data={data}
        diagnostics={diagnostics}
        pathname={pathname}
        search={filters}
        pageKey={pageKey}
        title={resultsTitle}
        filterControl={filterControl}
      />
    </div>
  );
}

// Builds the request and runs the query, returning a problem message instead of
// throwing so we never render JSX inside a try/catch.
async function loadDetails(project: Project, buildRequest: () => QueryRequest) {
  try {
    const request = buildRequest();
    const { data, diagnostics } = await queryLocalProject(project, request);
    return {
      request,
      data,
      diagnostics,
    };
  } catch (problem) {
    return {
      problem: problem instanceof Error ? problem.message : "Query failed.",
    };
  }
}
