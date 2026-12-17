import { expect, test } from "vitest";
import { usageBuckets } from "./usage";

test("counts components into used-by buckets at their edges", () => {
  const buckets = usageBuckets([0, 0, 1, 2, 5, 6, 20, 21, 300]);
  expect(
    buckets.map(({ label, components }) => {
      return [label, components];
    }),
  ).toEqual([
    ["0", 2],
    ["1", 1],
    ["2 to 5", 2],
    ["6 to 20", 2],
    ["21 or more", 2],
  ]);
});
