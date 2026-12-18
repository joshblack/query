import type { CssDeclaration, CssRule, Span, StyleImpactPage } from "@joshblack/query";
import Link from "next/link";
import type { ReactNode } from "react";
import { sourceFiles } from "../../../../explore/github-source";
import { listStyleImpact } from "../../../../explore/native";
import { ResultPagination } from "../../../../explore/result-table";
import { nodePath, type Search } from "../../../../nodes";
import type { Project } from "../../../../project-config";

interface StyleResultsProps {
  project: Project;
  stylesheet: string;
  selector: string;
  property: string;
  search: Search;
}

export async function StyleResults({
  project,
  stylesheet,
  selector,
  property,
  search,
}: StyleResultsProps) {
  const requestedPage = typeof search.stylePage === "string" ? Number(search.stylePage) : 1;
  const page =
    Number.isInteger(requestedPage) && requestedPage > 0 && requestedPage <= 0xffffffff
      ? requestedPage
      : 1;
  let result: StyleImpactPage;
  try {
    result = await listStyleImpact(project, stylesheet, selector, {
      page,
      pageSize: 10,
      property: property || undefined,
    });
  } catch (error) {
    return (
      <p role="alert">{error instanceof Error ? error.message : "The selector query failed."}</p>
    );
  }
  const paths = new Set(
    result.rules.map(({ path }) => {
      return path;
    }),
  );
  for (const row of result.rows) {
    paths.add(row.path);
    if (row.via) {
      paths.add(row.via.path);
    }
    for (const candidate of row.overrides) {
      paths.add(candidate.rule.path);
      paths.add(candidate.competingRule.path);
      paths.add(candidate.element.path);
    }
  }
  const urls = await sourceFiles(project.root, [...paths]);
  function source(path: string, span: Span, children: ReactNode = `${path}:${span.start.line}`) {
    const url = urls.get(path);
    return url ? (
      <a className="text-accent hover:underline" href={`${url}#L${span.start.line}`}>
        {children}
      </a>
    ) : (
      children
    );
  }
  function ruleText(rule: CssRule, declaration?: CssDeclaration) {
    const description = declaration
      ? `${rule.selector} { ${declaration.property}: ${declaration.value}${declaration.important ? " !important" : ""} }`
      : rule.selector;
    return (
      <>
        {source(rule.path, declaration?.span ?? rule.span, <code>{description}</code>)}
        {" in "}
        {rule.path}
        {rule.conditions.length ? ` (${rule.conditions.join(", ")})` : ""}
      </>
    );
  }

  return (
    <section className="flex min-w-0 flex-col gap-3" aria-labelledby="style-results">
      <h2 id="style-results" className="m-0 text-title-medium">
        CSS selector impact
      </h2>
      {result.rules.length ? (
        <ul className="m-0 pl-5">
          {result.rules.map((rule) => {
            return (
              <li key={`${rule.span.start.line}:${rule.span.start.column}`}>{ruleText(rule)}</li>
            );
          })}
        </ul>
      ) : (
        <p className="m-0 text-muted">No matching rule found.</p>
      )}
      {result.rules.length && !result.totalRows ? (
        <p className="m-0 text-muted">No static JSX class uses found.</p>
      ) : null}
      {result.diagnostics.length ? (
        <details>
          <summary>{result.diagnostics.length} diagnostics</summary>
          <ul className="pl-5">
            {result.diagnostics.map((diagnostic) => {
              return <li key={diagnostic}>{diagnostic}</li>;
            })}
          </ul>
        </details>
      ) : null}
      {result.rows.length ? (
        <>
          <p className="m-0 text-muted">
            Degree 0 means the component uses a local class from the selector. Possible overrides
            show competing declarations, not which declaration wins.
          </p>
          <ul className="m-0 flex list-none flex-col gap-3 p-0">
            {result.rows.map((row) => {
              return (
                <li key={row.id} className="rounded-md border border-solid border-default p-3">
                  <h3 className="m-0 text-title-small">
                    <Link href={nodePath(project.base, "components", row.id)}>{row.binding}</Link>
                  </h3>
                  <p className="m-0 text-muted">
                    {row.path} (degree {row.degree})
                  </p>
                  <ul className="mb-0 mt-2 pl-5">
                    {row.uses.map(({ kind, classes, span }) => {
                      return (
                        <li key={`${span.start.line}:${span.start.column}`}>
                          {kind === "element" ? "Applies" : "Passes"}{" "}
                          <code>{classes.join(", ")}</code>{" "}
                          {kind === "element" ? "to an element" : "to a component"} at{" "}
                          {source(row.path, span)}
                        </li>
                      );
                    })}
                    {row.via ? (
                      <li>Renders an affected component at {source(row.via.path, row.via.span)}</li>
                    ) : null}
                    {row.overrides.map((candidate, index) => {
                      return (
                        <li key={index}>
                          <strong>Possible override:</strong>{" "}
                          {ruleText(candidate.rule, candidate.declaration)}
                          {" competes with "}
                          {ruleText(candidate.competingRule, candidate.competingDeclaration)}
                          {" on the element at "}
                          {source(candidate.element.path, candidate.element.span)}
                          {candidate.forwardedAt ? (
                            <>
                              {" through the className prop at "}
                              {source(candidate.forwardedAt.path, candidate.forwardedAt.span)}
                            </>
                          ) : null}
                        </li>
                      );
                    })}
                  </ul>
                </li>
              );
            })}
          </ul>
        </>
      ) : null}
      <ResultPagination
        label="CSS selector impact"
        page={result.page}
        pageSize={result.pageSize}
        totalRows={result.totalRows}
        pathname={`${project.base}/splash-zone`}
        search={search}
        pageKey="stylePage"
      />
    </section>
  );
}
