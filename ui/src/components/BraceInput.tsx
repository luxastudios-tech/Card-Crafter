// A text input (or text area) that suggests completions after "{": card
// fields and placeholders in template text, keywords in card text. Typing
// filters the list; arrow keys pick, Enter or Tab inserts, Escape closes.
import { useMemo, useRef, useState, type InputHTMLAttributes, type KeyboardEvent, type ReactElement, type TextareaHTMLAttributes } from "react";

export interface BraceSuggestion {
  /** Inserted between the braces. */
  key: string;
  /** Shown beside the key, e.g. the field's label. */
  hint?: string;
}

/** The "{" being typed before the caret, if any: its position and the text after it. */
export function openBrace(text: string, caret: number): { start: number; query: string } | null {
  const before = text.slice(0, caret);
  const start = before.lastIndexOf("{");
  if (start < 0) return null;
  const query = before.slice(start + 1);
  if (/[{}\n]/.test(query) || query.length > 40) return null;
  return { start, query };
}

/** Suggestions matching a query: names starting with it first, then containing it. */
export function matchSuggestions(all: BraceSuggestion[], query: string, max = 8): BraceSuggestion[] {
  const q = query.trim().toLowerCase();
  if (!q) return all.slice(0, max);
  const starts = all.filter((s) => s.key.toLowerCase().startsWith(q) || (s.hint ?? "").toLowerCase().startsWith(q));
  const contains = all.filter((s) => !starts.includes(s) && (s.key.toLowerCase().includes(q) || (s.hint ?? "").toLowerCase().includes(q)));
  return [...starts, ...contains].slice(0, max);
}

/** Replace the open brace and its query with `{key}`; returns the new text and caret. */
export function insertSuggestion(text: string, caret: number, start: number, key: string): { text: string; caret: number } {
  const after = text.slice(caret);
  // A closing brace right after the caret is reused rather than doubled.
  const rest = after.startsWith("}") ? after.slice(1) : after;
  const inserted = `{${key}}`;
  return { text: text.slice(0, start) + inserted + rest, caret: start + inserted.length };
}

type Common = {
  value: string;
  onValueChange: (v: string) => void;
  suggestions: BraceSuggestion[];
  /** Receives the input element (the formatting toolbar edits its selection). */
  inputRef?: { current: HTMLInputElement | HTMLTextAreaElement | null };
};

export function BraceInput(props: Common & { multiline?: false } & Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange">): ReactElement;
export function BraceInput(props: Common & { multiline: true } & Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "value" | "onChange">): ReactElement;
export function BraceInput({ value, onValueChange, suggestions, multiline, inputRef, onKeyDown: ownKeyDown, ...rest }: Common & { multiline?: boolean } & Record<string, unknown>) {
  const ref = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  const setRef = (el: (HTMLInputElement & HTMLTextAreaElement) | null) => {
    ref.current = el;
    if (inputRef) inputRef.current = el;
  };
  const [open, setOpen] = useState<{ start: number; query: string } | null>(null);
  const [active, setActive] = useState(0);
  const list = useMemo(() => (open ? matchSuggestions(suggestions, open.query) : []), [open, suggestions]);
  const listId = useMemo(() => `brace-${Math.random().toString(36).slice(2, 9)}`, []);

  const refresh = (text: string, caret: number | null) => {
    const o = caret === null ? null : openBrace(text, caret);
    setOpen(o);
    setActive(0);
  };

  const pick = (s: BraceSuggestion) => {
    const el = ref.current;
    if (!el || !open) return;
    const caret = el.selectionStart ?? value.length;
    const next = insertSuggestion(value, caret, open.start, s.key);
    onValueChange(next.text);
    setOpen(null);
    requestAnimationFrame(() => {
      // Typing may already have gone on since the pick (a slow frame): then
      // leave the caret where that typing put it.
      if (el.value !== next.text) return;
      el.focus();
      el.setSelectionRange(next.caret, next.caret);
    });
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    if (!open || list.length === 0) return (ownKeyDown as ((e: KeyboardEvent<HTMLInputElement | HTMLTextAreaElement>) => void) | undefined)?.(e);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => (a + 1) % list.length);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => (a - 1 + list.length) % list.length);
    } else if (e.key === "Enter" || e.key === "Tab") {
      e.preventDefault();
      pick(list[Math.min(active, list.length - 1)]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      setOpen(null);
    }
  };

  const shared = {
    ...rest,
    ref: setRef,
    value,
    role: "combobox",
    "aria-autocomplete": "list" as const,
    "aria-expanded": !!open && list.length > 0,
    "aria-controls": listId,
    onChange: (e: { target: { value: string; selectionStart: number | null } }) => {
      onValueChange(e.target.value);
      refresh(e.target.value, e.target.selectionStart);
    },
    onKeyDown,
    onClick: (e: { currentTarget: { value: string; selectionStart: number | null } }) => refresh(e.currentTarget.value, e.currentTarget.selectionStart),
    onBlur: () => setOpen(null),
  };

  return (
    <span className="brace-input">
      {multiline ? <textarea {...(shared as TextareaHTMLAttributes<HTMLTextAreaElement>)} /> : <input {...(shared as InputHTMLAttributes<HTMLInputElement>)} />}
      {open && list.length > 0 && (
        <ul className="brace-list" id={listId} role="listbox" aria-label="Insert a value">
          {list.map((s, i) => (
            <li
              key={s.key}
              role="option"
              aria-selected={i === active}
              className={i === active ? "active" : undefined}
              onMouseDown={(e) => {
                // Keep the focus in the input.
                e.preventDefault();
                pick(s);
              }}
              onMouseEnter={() => setActive(i)}
            >
              <span className="mono">{`{${s.key}}`}</span>
              {s.hint && <span className="muted small">{s.hint}</span>}
            </li>
          ))}
        </ul>
      )}
    </span>
  );
}
