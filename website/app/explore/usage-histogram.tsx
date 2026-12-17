import { componentUsage } from "./native";
import type { Project } from "../project-config";
import { InsightCard, InsightValue } from "./insight-card";
import { usageBuckets } from "./usage";

function percent(part: number, total: number) {
  return total === 0 ? 0 : Math.round((part / total) * 100);
}

const numberFormat = new Intl.NumberFormat("en");

/** Cards about how many project components render each component. */
export async function UsageInsights({ project }: { project: Project }) {
  const counts = await componentUsage(project);
  const rows = usageBuckets(counts);
  const shared = counts.filter((count) => {
    return count >= 2;
  }).length;
  const unused = counts.filter((count) => {
    return count === 0;
  }).length;
  const largest = Math.max(
    1,
    ...rows.map(({ components }) => {
      return components;
    }),
  );
  return (
    <>
      <InsightCard
        title="Shared components"
        description="Components that 2 or more other project components render."
      >
        <InsightValue
          value={`${percent(shared, counts.length)}%`}
          note={`${numberFormat.format(shared)} of ${numberFormat.format(counts.length)} components`}
        />
      </InsightCard>
      <InsightCard
        title="Not rendered by other components"
        description="No other component in this project renders these. They may still be used outside it, like exported library components, or be top-level, like pages and stories."
      >
        <InsightValue
          value={numberFormat.format(unused)}
          note={`${percent(unused, counts.length)}% of components`}
        />
      </InsightCard>
      <InsightCard
        title="Used by"
        description="Components grouped by how many other components in this project render them."
      >
        <dl className="m-0 flex flex-col gap-1.5 text-body-small">
          {rows.map(({ label, components }) => {
            return (
              <div key={label} className="flex items-center gap-3">
                <dt className="w-20 shrink-0 text-muted">
                  {label}
                  <span className="sr-only"> other components</span>
                </dt>
                <dd className="m-0 flex min-w-0 flex-1 items-center gap-2">
                  <div
                    aria-hidden="true"
                    className="h-2.5 rounded-sm"
                    style={{
                      width: `${(components / largest) * 100}%`,
                      minWidth: components ? "var(--base-size-4)" : 0,
                      backgroundColor: "var(--bgColor-accent-emphasis)",
                    }}
                  />
                  <span className="whitespace-nowrap tabular-nums">
                    {numberFormat.format(components)}
                  </span>
                </dd>
              </div>
            );
          })}
        </dl>
      </InsightCard>
    </>
  );
}
