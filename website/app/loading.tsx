"use client";

import { SkeletonBox, Spinner } from "@primer/react";
import { Table } from "@primer/react/experimental";

export default function Loading() {
  return (
    <div role="status" className="flex items-center gap-2 text-muted">
      <Spinner size="small" aria-hidden="true" />
      Loading details...
    </div>
  );
}

export function TableLoading({
  title,
  label,
  columns,
}: {
  title?: string;
  label?: string;
  columns?: ReadonlyArray<string>;
}) {
  const status = label ?? `Loading ${title?.toLowerCase() ?? "results"}`;
  if (!columns) {
    return (
      <span role="status">
        <Spinner size="small" aria-label={status} />
      </span>
    );
  }
  return (
    <div className="flex min-w-0 flex-col gap-3">
      {title ? <h2 className="m-0 text-title-medium">{title}</h2> : null}
      <span role="status" className="sr-only">
        {status}
      </span>
      <SkeletonBox aria-hidden="true" height="var(--base-size-32)" width="100%" />
      <Table.Skeleton
        aria-hidden="true"
        rows={3}
        columns={columns.map((header) => {
          return { id: header, header };
        })}
      />
    </div>
  );
}
