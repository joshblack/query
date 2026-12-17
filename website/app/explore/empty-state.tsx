"use client";

import { FilterIcon, TableIcon } from "@primer/octicons-react";
import { Blankslate } from "@primer/react/experimental";
import Link from "next/link";

/**
 * Explains an empty result. With `clearHref`, the result is empty because of
 * a filter, so it offers to clear it.
 */
export function EmptyState({
  title,
  description,
  clearHref,
}: {
  title: string;
  description?: string;
  clearHref?: string;
}) {
  const Icon = clearHref ? FilterIcon : TableIcon;
  return (
    <Blankslate border narrow>
      <Blankslate.Visual>
        <Icon size="medium" />
      </Blankslate.Visual>
      <Blankslate.Heading as="h3">{title}</Blankslate.Heading>
      {description ? <Blankslate.Description>{description}</Blankslate.Description> : null}
      {clearHref ? (
        <Link href={clearHref} scroll={false} className="mt-2">
          Clear filter
        </Link>
      ) : null}
    </Blankslate>
  );
}
