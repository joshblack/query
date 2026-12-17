"use client";

import { DataTable, Table, type Column } from "@primer/react/experimental";
import Link from "next/link";
import { useRouter } from "next/navigation";
import type { ReactNode } from "react";
import { pageLink, type Search } from "../nodes";

export interface TableRow {
  id: string | number;
  cells: Record<string, string | undefined>;
  links: Record<string, string>;
  edges: Record<string, string>;
}

export function ResultTable({
  headings,
  rows,
  labelledBy,
  footer,
  columnLabels,
}: {
  headings: ReadonlyArray<string>;
  rows: Array<TableRow>;
  labelledBy: string;
  footer?: ReactNode;
  columnLabels?: Readonly<Record<string, string>>;
}) {
  if (rows.length === 0) {
    return (
      <>
        <p className="text-muted">No results.</p>
        {footer}
      </>
    );
  }
  const columns = headings.map<Column<TableRow>>((heading) => {
    return {
      id: `result:${heading}`,
      header: columnLabels?.[heading] ?? (heading === "module" ? "Module" : heading),
      renderCell: (row) => {
        const value = row.cells[heading];
        const text =
          heading === "id" || heading === "commit" || heading.endsWith("Id") ? (
            <span className="font-mono">{value}</span>
          ) : (
            value
          );
        const href = row.links[heading];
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
      <DataTable aria-labelledby={labelledBy} columns={columns} data={rows} />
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
  return pageCount > 0 ? (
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
