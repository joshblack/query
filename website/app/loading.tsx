"use client";

import { SkeletonBox } from "@primer/react";
import { SkeletonText, Table } from "@primer/react/experimental";

const placeholderColumns: ReadonlyArray<string> = ["", "", ""];

export default function Loading() {
  return <TableLoading label="Loading details" />;
}

/**
 * Stands in for a results table while it loads. Without `title`, it also
 * stands in for the heading, and without `columns`, for the column headers.
 */
export function TableLoading({
  title,
  label,
  columns = placeholderColumns,
}: {
  title?: string;
  label?: string;
  columns?: ReadonlyArray<string>;
}) {
  const status = label ?? `Loading ${title?.toLowerCase() ?? "results"}`;
  return (
    <div className="flex min-w-0 flex-col gap-3">
      {title ? (
        <h2 className="m-0 text-title-medium">{title}</h2>
      ) : (
        <SkeletonText aria-hidden="true" size="titleMedium" maxWidth="12rem" />
      )}
      <output className="sr-only">{status}</output>
      <SkeletonBox aria-hidden="true" height="var(--base-size-32)" width="100%" />
      <Table.Skeleton
        aria-hidden="true"
        rows={3}
        columns={columns.map((header, index) => {
          return { id: `${index}`, header };
        })}
      />
    </div>
  );
}

/** Stands in for insight cards while they load. */
export function InsightCardsLoading({ label, cards }: { label: string; cards: number }) {
  return (
    <>
      <output className="sr-only">{label}</output>
      {Array.from({ length: cards }, (_, index) => {
        return (
          <div
            key={index}
            aria-hidden="true"
            className="flex min-w-0 flex-col gap-3 rounded-md border-thin border-solid border-default p-4"
          >
            <div className="flex flex-col gap-1">
              <SkeletonText size="titleSmall" maxWidth="10rem" />
              <SkeletonText size="bodyMedium" maxWidth="18rem" />
            </div>
            <SkeletonBox height="var(--base-size-24)" width="40%" />
          </div>
        );
      })}
    </>
  );
}

/** Stands in for a node's breadcrumbs, title, and views while they load. */
export function NodeHeaderLoading() {
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <output className="sr-only">Loading details</output>
      <SkeletonBox aria-hidden="true" height="var(--base-size-20)" width="16rem" />
      <SkeletonBox aria-hidden="true" height="var(--base-size-12)" width="5rem" />
      <SkeletonBox aria-hidden="true" height="var(--base-size-32)" width="20rem" />
      <SkeletonBox aria-hidden="true" height="var(--base-size-40)" width="100%" />
    </div>
  );
}
