interface Bucket {
  label: string;
  min: number;
  max: number;
}

const buckets: ReadonlyArray<Bucket> = [
  { label: "0", min: 0, max: 0 },
  { label: "1", min: 1, max: 1 },
  { label: "2 to 5", min: 2, max: 5 },
  { label: "6 to 20", min: 6, max: 20 },
  { label: "21 or more", min: 21, max: Infinity },
];

/** Groups project components by how many other project components render them. */
export function usageBuckets(counts: ReadonlyArray<number>) {
  return buckets.map((bucket) => {
    return {
      ...bucket,
      components: counts.filter((count) => {
        return count >= bucket.min && count <= bucket.max;
      }).length,
    };
  });
}
