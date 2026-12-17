import { useId, type ReactNode } from "react";

/** A titled card on the Insights page. Its body holds a chart, a number, or both. */
export function InsightCard({
  title,
  description,
  children,
}: {
  title: string;
  description: string;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section
      aria-labelledby={id}
      className="flex min-w-0 flex-col gap-3 rounded-md border-thin border-solid border-default p-4 text-body-medium"
    >
      <div className="flex flex-col gap-1">
        <h2 id={id} className="m-0 text-title-small">
          {title}
        </h2>
        <p className="m-0 text-body-medium text-muted">{description}</p>
      </div>
      {children}
    </section>
  );
}

/** A large number with a short note, for cards that show a single value. */
export function InsightValue({ value, note }: { value: string; note?: string }) {
  return (
    <p className="m-0 flex flex-wrap items-baseline gap-x-2">
      <span className="text-title-medium tabular-nums">{value}</span>
      {note ? <span className="text-body-small text-muted">{note}</span> : null}
    </p>
  );
}

/** Lays out insight cards in as many columns as fit. */
export function InsightGrid({ children }: { children: ReactNode }) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,20rem),1fr))] gap-4">
      {children}
    </div>
  );
}
