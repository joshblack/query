export type SortDirection = "asc" | "desc";

/** A column to sort a table by, parsed from a `column:direction` search param. */
export interface Sort {
  column: string;
  direction: SortDirection;
}

const sortPattern = /^([A-Za-z][A-Za-z0-9_-]*):(asc|desc)$/;

export function parseSort(input: string): Sort {
  const match = sortPattern.exec(input);
  if (!match) {
    throw new Error("Sort by column:asc or column:desc.");
  }
  return {
    column: match[1],
    direction: match[2] as SortDirection,
  };
}

export function formatSort({ column, direction }: Sort) {
  return `${column}:${direction}`;
}

type Span = {
  start: { line: number; column: number };
};

/**
 * Reads the value a table column shows for a row. The table combines some
 * fields into one column, such as `module` for `modulePath` or `path`.
 */
function sortValue(row: Record<string, unknown>, column: string): ReadonlyArray<unknown> {
  switch (column) {
    case "module":
      return [row.modulePath ?? row.path];
    case "span": {
      const span = row.span as Span | undefined;
      return [row.spanPath, span?.start.line, span?.start.column];
    }
    default:
      return [row[column]];
  }
}

const collator = new Intl.Collator("en", {
  numeric: true,
  sensitivity: "base",
});

function compareValue(a: unknown, b: unknown) {
  if (typeof a === "number" && typeof b === "number") {
    return a - b;
  }
  return collator.compare(
    typeof a === "string" ? a : JSON.stringify(a),
    typeof b === "string" ? b : JSON.stringify(b),
  );
}

function isEmpty(value: unknown) {
  return value === undefined || value === null || value === "";
}

/** Sorts rows by a column, keeping rows without a value last in both directions. */
export function sortRows<T extends object>(rows: ReadonlyArray<T>, { column, direction }: Sort) {
  const sign = direction === "asc" ? 1 : -1;
  return rows.toSorted((a, b) => {
    const left = sortValue(a as Record<string, unknown>, column);
    const right = sortValue(b as Record<string, unknown>, column);
    for (let index = 0; index < left.length; index++) {
      const x = left[index];
      const y = right[index];
      if (isEmpty(x) || isEmpty(y)) {
        if (isEmpty(x) !== isEmpty(y)) {
          return isEmpty(x) ? 1 : -1;
        }
        continue;
      }
      const order = compareValue(x, y);
      if (order !== 0) {
        return order * sign;
      }
    }
    return 0;
  });
}
