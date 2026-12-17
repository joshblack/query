"use client";

import { PageLayout } from "@primer/react";
import type { ReactNode } from "react";

/** Caps page content at Primer's xlarge container width and centers it. */
export function PageShell({ children }: { children: ReactNode }) {
  return (
    <PageLayout containerWidth="xlarge" padding="normal">
      <PageLayout.Content>
        <div className="flex min-w-0 flex-col gap-4">{children}</div>
      </PageLayout.Content>
    </PageLayout>
  );
}
