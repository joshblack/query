import type { Prop, ResolvedProp } from "@joshblack/query";

export type Row = Record<string, unknown>;

const documentedTags = new Set(["deprecated", "default", "defaultValue", "example", "see"]);

/**
 * Flattens a declared prop into the columns the props table shows, so filters
 * match JSDoc fields by their displayed names.
 */
export function propRow({ jsdoc, ...prop }: Prop): Row {
  const tags = jsdoc?.tags
    .filter(({ tag }) => {
      return !documentedTags.has(tag);
    })
    .map(({ tag }) => {
      return `@${tag}`;
    });
  return {
    ...prop,
    docDefault: jsdoc?.default ?? undefined,
    description: jsdoc?.description ?? undefined,
    deprecated: jsdoc?.deprecated ? (jsdoc.deprecated.message ?? "Deprecated") : undefined,
    examples: jsdoc?.examples.length ? jsdoc.examples.join("\n\n") : undefined,
    see: jsdoc?.see.length ? jsdoc.see.join("\n") : undefined,
    tags: tags?.length ? tags.join(" ") : undefined,
  };
}

/** Flattens a checker-backed prop into the columns the resolved props table shows. */
export function resolvedRow({ origin, ...prop }: ResolvedProp): Row {
  if (origin && "module" in origin) {
    return {
      ...prop,
      moduleId: origin.module,
      modulePath: origin.path,
    };
  }
  return {
    ...prop,
    package: origin?.package ?? "TypeScript",
  };
}
