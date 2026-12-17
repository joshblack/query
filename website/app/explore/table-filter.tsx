"use client";

import { SearchIcon, XCircleFillIcon } from "@primer/octicons-react";
import { IconButton, TextInput } from "@primer/react";
import Form from "next/form";
import { useRouter } from "next/navigation";
import { useLayoutEffect, useRef, useState } from "react";
import { pageLink, type Search } from "../nodes";
import styles from "./table-filter.module.css";

export function TableFilter({
  label,
  pathname,
  search,
  filterKey,
  pageKey,
}: {
  label: string;
  pathname: string;
  search: Search;
  filterKey: string;
  pageKey: string;
}) {
  const { [filterKey]: filter, [pageKey]: _page, ...rest } = search;
  const value = typeof filter === "string" ? filter : "";
  return (
    <Form action={pathname} scroll={false} aria-label={`Filter ${label}`}>
      {Object.entries(rest).map(([field, fieldValue]) => {
        return typeof fieldValue === "string" ? (
          <input key={field} type="hidden" name={field} value={fieldValue} />
        ) : null;
      })}
      <FilterInput
        key={value}
        label={label}
        name={filterKey}
        initialValue={value}
        clearHref={pageLink(pathname, rest)}
      />
    </Form>
  );
}

function FilterInput({
  label,
  name,
  initialValue,
  clearHref,
}: {
  label: string;
  name: string;
  initialValue: string;
  clearHref: string;
}) {
  const [value, setValue] = useState(initialValue);
  const input = useRef<HTMLInputElement>(null);
  const mirror = useRef<HTMLDivElement>(null);
  const router = useRouter();

  useLayoutEffect(() => {
    const field = input.current;
    const layer = mirror.current;
    if (!field || !layer || !CSS.highlights || typeof Highlight === "undefined") {
      return;
    }

    const position = () => {
      const bounds = field.getBoundingClientRect();
      const parent = layer.offsetParent?.getBoundingClientRect();
      if (!parent) {
        return;
      }

      const style = getComputedStyle(field);
      const left = parseFloat(style.paddingLeft);
      const right = parseFloat(style.paddingRight);
      layer.style.left = `${bounds.left - parent.left + left}px`;
      layer.style.top = `${bounds.top - parent.top}px`;
      layer.style.width = `${Math.max(0, bounds.width - left - right)}px`;
      layer.style.height = `${bounds.height}px`;
      layer.style.font = style.font;
      layer.style.letterSpacing = style.letterSpacing;
      layer.scrollLeft = field.scrollLeft;
    };

    const observer = new ResizeObserver(position);
    observer.observe(field);
    position();
    return () => {
      observer.disconnect();
    };
  }, []);

  useLayoutEffect(() => {
    const text = mirror.current?.firstChild;
    if (!text || !CSS.highlights || typeof Highlight === "undefined") {
      return;
    }

    const ranges: Array<Range> = [];
    for (const group of value.matchAll(/(?:[^\s"]|"(?:\\.|[^"\\])*"?)+/g)) {
      const qualifier = /^[a-z][a-z0-9_-]*:/i.exec(group[0]);
      if (!qualifier) {
        continue;
      }

      const rawValue = group[0].slice(qualifier[0].length);
      const offset = group.index + qualifier[0].length;
      for (const part of rawValue.matchAll(/(?:\\["\\]|[^"\\]|\\(?!["\\]))+/g)) {
        const range = new Range();
        range.setStart(text, offset + part.index);
        range.setEnd(text, offset + part.index + part[0].length);
        ranges.push(range);
      }
    }
    if (!ranges.length) {
      return;
    }

    const highlightName = "query-filter-group";
    const highlight = CSS.highlights.get(highlightName) ?? new Highlight();
    for (const range of ranges) {
      highlight.add(range);
    }
    CSS.highlights.set(highlightName, highlight);

    return () => {
      for (const range of ranges) {
        highlight.delete(range);
      }
      if (!highlight.size) {
        CSS.highlights.delete(highlightName);
      }
    };
  }, [value]);

  return (
    <div className={styles.bar}>
      <TextInput
        ref={input}
        block
        className={styles.input}
        aria-label={`Filter ${label} rows`}
        name={name}
        value={value}
        onChange={(event) => {
          setValue(event.target.value);
        }}
        onScroll={(event) => {
          if (mirror.current) {
            mirror.current.scrollLeft = event.currentTarget.scrollLeft;
          }
        }}
        placeholder="Search or use column:value"
        trailingAction={
          value || initialValue ? (
            <TextInput.Action
              type="button"
              icon={XCircleFillIcon}
              aria-label={`Clear ${label} filter`}
              onClick={() => {
                setValue("");
                input.current?.focus();
                if (initialValue) {
                  router.push(clearHref, { scroll: false });
                }
              }}
            />
          ) : undefined
        }
      />
      <div aria-hidden="true" className={styles.mirror} ref={mirror}>
        {value}
      </div>
      <IconButton
        aria-label={`Search ${label}`}
        className={styles.submit}
        icon={SearchIcon}
        type="submit"
      />
    </div>
  );
}
