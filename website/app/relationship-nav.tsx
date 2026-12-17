"use client";

import { UnderlineNav } from "@primer/react";
import Link from "next/link";

export interface RelationshipLink {
  label: string;
  href: string;
  current?: boolean;
}

export function RelationshipNav({ links }: { links: ReadonlyArray<RelationshipLink> }) {
  return (
    <UnderlineNav aria-label="Relationships" variant="flush">
      {links.map(({ label, href, current }) => {
        return (
          <UnderlineNav.Item
            key={href}
            as={Link}
            href={href}
            aria-current={current ? "page" : undefined}
          >
            {label}
          </UnderlineNav.Item>
        );
      })}
    </UnderlineNav>
  );
}
