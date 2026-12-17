"use client";

import { SearchIcon, XCircleFillIcon } from "@primer/octicons-react";
import { IconButton, TextInput } from "@primer/react";
import Form from "next/form";
import { useRouter } from "next/navigation";
import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { flushSync } from "react-dom";
import { pageLink, type Search } from "../nodes";
import { insertField, suggestFields } from "./filter";
import type { FilterField } from "./filter-fields";
import styles from "./table-filter.module.css";

export function TableFilter({
  label,
  pathname,
  search,
  filterKey,
  pageKey,
  fields,
}: {
  label: string;
  pathname: string;
  search: Search;
  filterKey: string;
  pageKey: string;
  fields: ReadonlyArray<FilterField>;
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
        fields={fields}
      />
    </Form>
  );
}

function FilterInput({
  label,
  name,
  initialValue,
  clearHref,
  fields,
}: {
  label: string;
  name: string;
  initialValue: string;
  clearHref: string;
  fields: ReadonlyArray<FilterField>;
}) {
  const [value, setValue] = useState(initialValue);
  const [caret, setCaret] = useState<number | undefined>(undefined);
  const [dismissed, setDismissed] = useState(false);
  const [active, setActive] = useState(-1);
  const input = useRef<HTMLInputElement>(null);
  const mirror = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const router = useRouter();
  const id = useId();
  const listId = `${id}-fields`;
  const suggestions =
    caret === undefined || dismissed ? undefined : suggestFields(value, caret, fields);
  const open = suggestions !== undefined;
  const activeIndex = active < (suggestions?.fields.length ?? 0) ? active : -1;
  const anchor = {
    "--filter-anchor": `--filter-${id.replace(/[^\w-]/g, "")}`,
  } as CSSProperties;

  useEffect(() => {
    const popover = list.current;
    if (!popover) {
      return;
    }
    if (open !== popover.matches(":popover-open")) {
      popover.togglePopover(open);
    }
  }, [open]);

  const track = (field: HTMLInputElement) => {
    setCaret(field.selectionStart ?? field.value.length);
  };

  const choose = (field: FilterField) => {
    if (!suggestions) {
      return;
    }
    const next = insertField(value, suggestions, field);
    flushSync(() => {
      setValue(next.value);
      setActive(-1);
      setCaret(next.caret);
    });
    input.current?.setSelectionRange(next.caret, next.caret);
  };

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
    <div className={styles.bar} style={anchor}>
      <TextInput
        ref={input}
        block
        className={styles.input}
        aria-label={`Filter ${label} rows`}
        // TextInput renders an input. A datalist cannot show labels or anchor to the input.
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={listId}
        aria-activedescendant={activeIndex >= 0 ? `${listId}-${activeIndex}` : undefined}
        autoComplete="off"
        name={name}
        value={value}
        onChange={(event) => {
          setValue(event.target.value);
          setDismissed(false);
          setActive(-1);
          track(event.target);
        }}
        onFocus={(event) => {
          track(event.currentTarget);
        }}
        onSelect={(event) => {
          track(event.currentTarget);
        }}
        onBlur={() => {
          setCaret(undefined);
          setDismissed(false);
          setActive(-1);
        }}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            if (dismissed) {
              event.preventDefault();
              setDismissed(false);
              return;
            }
            if (!suggestions) {
              return;
            }
            event.preventDefault();
            const count = suggestions.fields.length;
            const step = event.key === "ArrowDown" ? 1 : -1;
            setActive(
              activeIndex < 0 && step < 0 ? count - 1 : (activeIndex + step + count) % count,
            );
          } else if (event.key === "Enter" && suggestions && activeIndex >= 0) {
            event.preventDefault();
            choose(suggestions.fields[activeIndex]);
          } else if (event.key === "Escape" && open) {
            event.preventDefault();
            setDismissed(true);
            setActive(-1);
          }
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
      <div
        ref={list}
        id={listId}
        // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role
        role="listbox"
        aria-label={`${label} fields`}
        popover="manual"
        className={styles.fields}
      >
        {suggestions?.fields.map((field, index) => {
          return (
            // The combobox input handles the keyboard through aria-activedescendant.
            // oxlint-disable-next-line jsx-a11y/click-events-have-key-events
            <div
              key={field.qualifier}
              id={`${listId}-${index}`}
              // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role
              role="option"
              tabIndex={-1}
              aria-selected={index === activeIndex}
              className={styles.field}
              onMouseDown={(event) => {
                // Keep focus in the input so the caret stays where the field goes.
                event.preventDefault();
              }}
              onClick={() => {
                choose(field);
              }}
            >
              <span>{field.label}</span>
              <span className={styles.qualifier}>{field.qualifier}:</span>
            </div>
          );
        })}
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
