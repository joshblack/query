import type { QueryRequest } from "@joshblack/query";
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
  try {
    const request = requestFrom({
      page: filters[pageKey],
      pageSize: filters.pageSize,
      filter: filters[filterKey],
      ...selection,
    });
    const { data, diagnostics } = await queryLocalProject(project, request);
    const name = data && typeof data === "object" && "name" in data ? data.name : undefined;
    const path = data && typeof data === "object" && "path" in data ? data.path : undefined;
    const heading = typeof name === "string" ? name : typeof path === "string" ? path : title;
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
  } catch (problem) {
    return (
      <div className="flex min-w-0 flex-col gap-4">
        {title ? <h1 className="m-0 wrap-anywhere text-title-large">{title}</h1> : null}
        {navigation}
        {filterControl}
        <p role="alert" className="m-0 text-danger">
          {problem instanceof Error ? problem.message : "Query failed."}
        </p>
      </div>
    );
  }
}
