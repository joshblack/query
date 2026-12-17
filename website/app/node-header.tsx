"use client";

import { Breadcrumbs } from "@primer/react";
import Link from "next/link";

export interface Crumb {
  label: string;
  href: string;
}

export interface NodeFact {
  label: string;
  value: string;
  href?: string;
  /** Shows the value in a monospace font, such as for IDs and paths. */
  code?: boolean;
}

/** The breadcrumbs, identity, and key facts at the top of a node's page. */
export function NodeHeader({
  crumbs,
  kind,
  title,
  href,
  code = false,
  facts,
}: {
  crumbs: ReadonlyArray<Crumb>;
  kind: string;
  title: string;
  /** Link to the node's default view. */
  href: string;
  code?: boolean;
  facts: ReadonlyArray<NodeFact>;
}) {
  return (
    <header className="flex min-w-0 flex-col gap-2">
      <Breadcrumbs overflow="menu-with-root">
        {crumbs.map((crumb) => {
          return (
            <Breadcrumbs.Item key={crumb.href} as={Link} href={crumb.href}>
              {crumb.label}
            </Breadcrumbs.Item>
          );
        })}
        <Breadcrumbs.Item as={Link} href={href} selected>
          {title}
        </Breadcrumbs.Item>
      </Breadcrumbs>
      <div className="flex min-w-0 flex-col gap-1">
        <p className="m-0 text-body-small text-muted">{kind}</p>
        <h1 className={`m-0 wrap-anywhere text-title-large${code ? " font-mono" : ""}`}>{title}</h1>
      </div>
      {facts.length ? (
        <dl className="m-0 flex flex-wrap gap-x-6 gap-y-1 text-body-small">
          {facts.map((fact) => {
            const value = fact.code ? <code>{fact.value}</code> : fact.value;
            return (
              <div key={fact.label} className="flex min-w-0 gap-2">
                <dt className="text-muted">{fact.label}</dt>
                <dd className="m-0 wrap-anywhere">
                  {fact.href ? <Link href={fact.href}>{value}</Link> : value}
                </dd>
              </div>
            );
          })}
        </dl>
      ) : null}
    </header>
  );
}
