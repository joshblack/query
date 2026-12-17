"use client";

import { UnderlineNav } from "@primer/react";
import Link from "next/link";
import { usePathname, useSearchParams } from "next/navigation";

export interface RelationshipLink {
  label: string;
  href: string;
  /** Defaults to whether `href` has the current path. */
  current?: boolean;
}

const noParams: ReadonlyArray<string> = [];

function samePath(a: string, b: string) {
  return decodeURIComponent(a) === decodeURIComponent(b);
}

/**
 * Links to the views of a node. `keep` lists search params, like a module's
 * `path`, that every view should carry over from the current URL.
 */
export function RelationshipNav({
  links,
  keep = noParams,
}: {
  links: ReadonlyArray<RelationshipLink>;
  keep?: ReadonlyArray<string>;
}) {
  const pathname = usePathname();
  const search = useSearchParams();
  return (
    <UnderlineNav aria-label="Relationships" variant="flush">
      {links.map(({ label, href, current }) => {
        const url = new URL(href, "http://localhost");
        for (const key of keep) {
          const value = search.get(key);
          if (value !== null && !url.searchParams.has(key)) {
            url.searchParams.set(key, value);
          }
        }
        const target = url.pathname + url.search;
        const selected = current ?? samePath(url.pathname, pathname);
        return (
          <UnderlineNav.Item
            key={label}
            as={Link}
            href={target}
            // Resolve each view's cached data before the click so switching
            // views does not show the loading fallback.
            prefetch={true}
            aria-current={selected ? "page" : undefined}
          >
            {label}
          </UnderlineNav.Item>
        );
      })}
    </UnderlineNav>
  );
}
