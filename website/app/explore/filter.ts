import type { FilterField } from "./filter-fields";

interface Term {
  column: string | undefined;
  value: string;
}

export type Filter = ReadonlyArray<Term>;

// A column name, like `import-kind` in `import-kind:value`. Other colons, such
// as the one in `https://`, belong to the value.
const columnPattern = /^[A-Za-z][A-Za-z0-9_-]*$/;

/**
 * Parses a table filter, such as `name:"Button" disabled`, into terms that a
 * row must all match. A term is either `column:value` or free text that may
 * match any column. Quotes keep whitespace in a value.
 */
export function parseFilter(input: string): Filter {
  const terms: Array<Term> = [];
  let text = "";
  let separator: number | undefined;
  let quoted = false;
  for (let index = 0; index < input.length; index++) {
    const char = input[index];
    if (char === '"') {
      quoted = !quoted;
    } else if (char === "\\" && quoted && (input[index + 1] === '"' || input[index + 1] === "\\")) {
      index++;
      text += input[index];
    } else if (char === ":" && !quoted && separator === undefined && columnPattern.test(text)) {
      separator = text.length;
      text += char;
    } else if (!quoted && /\s/.test(char)) {
      pushTerm(terms, text, separator);
      text = "";
      separator = undefined;
    } else {
      text += char;
    }
  }
  if (quoted) {
    throw new Error("Close the quote in the filter.");
  }
  pushTerm(terms, text, separator);
  return terms;
}

function pushTerm(terms: Array<Term>, text: string, separator: number | undefined) {
  if (separator !== undefined) {
    const value = text.slice(separator + 1);
    if (value === "") {
      throw new Error(`Enter a value after ${text.slice(0, separator)}:.`);
    }
    terms.push({
      column: normalizeColumn(text.slice(0, separator)),
      value: value.toLowerCase(),
    });
  } else if (text !== "") {
    terms.push({
      column: undefined,
      value: text.toLowerCase(),
    });
  }
}

function normalizeColumn(column: string) {
  return column.replace(/[^A-Za-z0-9]/g, "").toLowerCase();
}

function selects(column: string | undefined, key: string) {
  if (column === undefined) {
    return true;
  }
  switch (key) {
    case "modulePath":
      return column === "module" || column === "modulepath" || column === "path";
    case "path":
      return column === "module" || column === "path";
    default:
      return normalizeColumn(key) === column;
  }
}

function matchesValue(value: unknown, term: string) {
  if (value === null || value === undefined) {
    return false;
  }
  if (typeof value === "string") {
    return value.toLowerCase().includes(term);
  }
  return JSON.stringify(value).toLowerCase().includes(term);
}

/** Checks whether a row matches every term of a filter. */
export function matchesFilter(filter: Filter, row: object) {
  const fields = Object.entries(row);
  return filter.every(({ column, value }) => {
    return fields.some(([key, field]) => {
      if (key === "spanPath") {
        return false;
      }
      return selects(column, key) && matchesValue(field, value);
    });
  });
}

export interface FieldSuggestions {
  /** Where the term at the caret starts, so a choice can replace it. */
  start: number;
  /** Where the term at the caret ends. */
  end: number;
  fields: ReadonlyArray<FilterField>;
}

/**
 * Lists the fields that can complete the term at the caret. Returns nothing
 * once the term has a column or the caret is inside quotes.
 */
export function suggestFields(
  input: string,
  caret: number,
  fields: ReadonlyArray<FilterField>,
): FieldSuggestions | undefined {
  const before = input.slice(0, caret);
  const quotes = before.replace(/\\["\\]/g, "").split('"').length - 1;
  if (quotes % 2 === 1) {
    return undefined;
  }
  const start = before.search(/\S*$/);
  const end = caret + /^\S*/.exec(input.slice(caret))![0].length;
  if (/[:"]/.test(input.slice(start, end))) {
    return undefined;
  }
  const prefix = normalizeColumn(before.slice(start));
  const matches = fields.filter(({ qualifier, label }) => {
    return (
      normalizeColumn(qualifier).startsWith(prefix) || normalizeColumn(label).startsWith(prefix)
    );
  });
  if (matches.length === 0) {
    return undefined;
  }
  return {
    start,
    end,
    fields: matches,
  };
}

/** Replaces the term at the caret with `qualifier:` and returns the caret after it. */
export function insertField(input: string, { start, end }: FieldSuggestions, field: FilterField) {
  const text = `${field.qualifier}:`;
  return {
    value: input.slice(0, start) + text + input.slice(end),
    caret: start + text.length,
  };
}
