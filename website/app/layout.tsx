import type { Metadata } from "next";
import type { ReactNode } from "react";
import { Providers } from "./providers";
import { SiteHeader } from "./site-header";
import "./globals.css";

export const metadata: Metadata = {
  title: "Query Explorer",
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
          <main className="page-gutter flex min-w-0 flex-col gap-4 py-6 md:py-8">{children}</main>
        </Providers>
      </body>
    </html>
  );
}
