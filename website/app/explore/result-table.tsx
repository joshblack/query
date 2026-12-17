"use client";

import { DataTable, Table, type Column } from "@primer/react/experimental";
import Link from "next/link";
import { useRouter } from "next/navigation";
import type { ReactNode } from "react";
import { pageLink, type Search } from "../nodes";
import { EmptyState } from "./empty-state";
import { formatSort, type Sort } from "./sort";

export interface TableRow {
  id: string | number;
  cells: Record<string, string | undefined>;
  links: Record<string, string>;
  edges: Record<string, string>;
}

/** Sorts a paged table on the server through a search param, across every page. */
export interface TableSorting {
  pathname: string;
  search: Search;
  pageKey: string;
  sortKey: string;
  current: Sort | undefined;
}

const collator = new Intl.Collator("en", {
  numeric: true,
  sensitivity: "base",
});

const defaultEmpty = <EmptyState title="No results" />;

export function ResultTable({
  headings,
  rows,
  labelledBy,
  footer,
  columnLabels,
  sorting,
  empty = defaultEmpty,
  rowHeader,
}: {
  headings: ReadonlyArray<string>;
  rows: Array<TableRow>;
  labelledBy: string;
  footer?: ReactNode;
  columnLabels?: Readonly<Record<string, string>>;
  /** Sorts on the server. Without it, the table sorts the rows it has. */
  sorting?: TableSorting;
  /** Shown instead of the table when there are no rows. */
  empty?: ReactNode;
  /** The column whose cells name their row, announced as row headers. */
  rowHeader?: string;
}) {
  const router = useRouter();
  if (rows.length === 0) {
    return (
      <>
        {empty}
        {footer}
      </>
    );
  }
  const columns = headings.map<Column<TableRow>>((heading) => {
    return {
      id: `result:${heading}`,
      header: columnLabels?.[heading] ?? (heading === "module" ? "Module" : heading),
      rowHeader: heading === rowHeader,
      sortBy: (a, b) => {
        return collator.compare(a.cells[heading] ?? "", b.cells[heading] ?? "");
      },
      renderCell: (row) => {
        const value = row.cells[heading];
        const text =
          heading === "id" || heading === "commit" || heading.endsWith("Id") ? (
            <span className="font-mono">{value}</span>
          ) : (
            value
          );
        const href = row.links[heading];
        if (href && heading === "span") {
          // The span stays readable in the link's accessible name and in sorting.
          return (
            <a href={href} aria-label={`Source at ${value}`}>
              Source
            </a>
          );
        }
        if (href) {
          if (/^https?:/.test(href)) {
            return <a href={href}>{text}</a>;
          }
          return <Link href={href}>{text}</Link>;
        }
        return text;
      },
    };
  });
  const edgeLabels = new Set(
    rows.flatMap(({ edges }) => {
      return Object.keys(edges);
    }),
  );
  for (const label of edgeLabels) {
    columns.push({
      id: `edge:${label}`,
      header: label,
      renderCell: (row) => {
        const href = row.edges[label];
        return href ? (
          <Link href={href} aria-label={`${label} link`}>
            Link
          </Link>
        ) : null;
      },
    });
  }
  return (
    <Table.Container className="min-w-0">
      <DataTable
        aria-labelledby={labelledBy}
        columns={columns}
        data={rows}
        externalSorting={sorting !== undefined}
        initialSortColumn={sorting?.current ? `result:${sorting.current.column}` : undefined}
        initialSortDirection={
          sorting?.current ? (sorting.current.direction === "asc" ? "ASC" : "DESC") : undefined
        }
        onToggleSort={(columnId, direction) => {
          if (!sorting) {
            return;
          }
          const { pathname, search, pageKey, sortKey } = sorting;
          const sort = formatSort({
            column: String(columnId).replace(/^result:/, ""),
            direction: direction === "ASC" ? "asc" : "desc",
          });
          router.push(
            pageLink(pathname, {
              ...search,
              [pageKey]: undefined,
              [sortKey]: sort,
            }),
            {
              scroll: false,
            },
          );
        }}
      />
      {footer}
    </Table.Container>
  );
}

export function ResultPagination({
  label,
  page,
  pageSize,
  totalRows,
  pathname,
  search,
  pageKey,
}: {
  label: string;
  page: number;
  pageSize: number;
  totalRows: number;
  pathname: string;
  search: Search;
  pageKey: string;
}) {
  const router = useRouter();
  const pageCount = Math.ceil(totalRows / pageSize);
  const hrefBuilder = (pageNumber: number) => {
    return pageLink(pathname, {
      ...search,
      [pageKey]: String(pageNumber),
    });
  };
  if (page > Math.max(1, pageCount)) {
    return (
      <Link prefetch={false} href={hrefBuilder(1)} className="mt-2 inline-block">
        Back to first page
      </Link>
    );
  }
  // A single page needs no pagination.
  return pageCount > 1 ? (
    <Table.Pagination
      aria-label={`${label} pagination`}
      defaultPageIndex={page - 1}
      pageSize={pageSize}
      totalCount={totalRows}
      onChange={({ pageIndex }) => {
        if (pageIndex + 1 !== page) {
          router.push(hrefBuilder(pageIndex + 1), { scroll: false });
        }
      }}
    />
  ) : null;
}
