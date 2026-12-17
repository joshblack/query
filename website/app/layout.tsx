import type { Metadata } from "next";
import type { ReactNode } from "react";
import { PageShell } from "./page-shell";
import { Providers } from "./providers";
import { SiteHeader } from "./site-header";
import "./globals.css";

export const metadata: Metadata = {
  title: "query",
  description: "Inspect the structure of a local JavaScript or TypeScript project.",
};

export default function Layout({ children }: { children: ReactNode }) {
  return (
    <html
      lang="en"
      className="js-focus-visible"
      data-js-focus-visible=""
      data-light-theme="light"
      data-dark-theme="dark"
      data-color-mode="auto"
    >
      <body>
        <Providers>
          <SiteHeader />
          <PageShell>{children}</PageShell>
        </Providers>
      </body>
    </html>
  );
}
