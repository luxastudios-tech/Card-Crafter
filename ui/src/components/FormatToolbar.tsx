// A collapsible formatting toolbar for card text. It writes the markup the
// card renderer understands (render/markup.ts) around the selected text:
// bold, italic, underline, strikethrough, a font and a color. A caret opens
// and closes it; the choice is remembered.
import { useState, type KeyboardEvent } from "react";
import type { Asset } from "../api/types";
import { plainText } from "../render/markup";

const OPEN_KEY = "cardforge.formatToolbar";

type Field = HTMLInputElement | HTMLTextAreaElement;
export interface Edit {
  text: string;
  start: number;
  end: number;
}

/**
 * Put `before`/`after` around text[start, end]. When the selection is already
 * wrapped in exactly those markers, they are taken off instead. With nothing
 * selected, the markers are inserted and the caret goes between them.
 */
export function wrapSelection(text: string, start: number, end: number, before: string, after: string): Edit {
  const sel = text.slice(start, end);
  // "*" (italic) next to "**" (bold) is part of the bold marker unless the run of stars is odd.
  const starsLeft = (i: number) => {
    let n = 0;
    while (i - n - 1 >= 0 && text[i - n - 1] === "*") n++;
    return n;
  };
  const starsRight = (i: number) => {
    let n = 0;
    while (i + n < text.length && text[i + n] === "*") n++;
    return n;
  };
  const single = before === "*" && after === "*";
  const outside = !single || (starsLeft(start) % 2 === 1 && starsRight(end) % 2 === 1);
  const inside = !single || (starsRight(start) % 2 === 1 && starsLeft(end) % 2 === 1);
  if (outside && text.slice(start - before.length, start) === before && text.slice(end, end + after.length) === after) {
    return { text: text.slice(0, start - before.length) + sel + text.slice(end + after.length), start: start - before.length, end: end - before.length };
  }
  if (inside && sel.length >= before.length + after.length && sel.startsWith(before) && sel.endsWith(after)) {
    const inner = sel.slice(before.length, sel.length - after.length);
    return { text: text.slice(0, start) + inner + text.slice(end), start, end: start + inner.length };
  }
  return { text: text.slice(0, start) + before + sel + after + text.slice(end), start: start + before.length, end: end + before.length };
}

/** Take the formatting off the selected text (all of it when nothing is selected). */
export function clearSelection(text: string, start: number, end: number): Edit {
  if (start === end) {
    const out = plainText(text);
    return { text: out, start: out.length, end: out.length };
  }
  const inner = plainText(text.slice(start, end));
  return { text: text.slice(0, start) + inner + text.slice(end), start, end: start + inner.length };
}

function readOpen(): boolean {
  try {
    return localStorage.getItem(OPEN_KEY) === "open";
  } catch {
    return false;
  }
}

export interface FormatToolbarProps {
  /** The text field the toolbar edits. */
  target: { current: Field | null };
  value: string;
  onChange: (v: string) => void;
  /** Project assets; imported fonts are offered in the font list. */
  assets: Asset[];
  disabled?: boolean;
  label: string;
}

export function FormatToolbar({ target, value, onChange, assets, disabled, label }: FormatToolbarProps) {
  const [open, setOpen] = useState(readOpen);
  const [color, setColor] = useState("#c62828");
  const fonts = assets.filter((a) => a.mime.startsWith("font/"));

  const toggle = () => {
    const next = !open;
    setOpen(next);
    try {
      localStorage.setItem(OPEN_KEY, next ? "open" : "closed");
    } catch {
      // Not remembered; fine.
    }
  };

  const apply = (edit: (text: string, start: number, end: number) => Edit) => {
    const el = target.current;
    const start = el?.selectionStart ?? value.length;
    const end = el?.selectionEnd ?? value.length;
    const next = edit(value, start, end);
    onChange(next.text);
    requestAnimationFrame(() => {
      if (!el || el.value !== next.text) return;
      el.focus();
      el.setSelectionRange(next.start, next.end);
    });
  };
  const wrap = (before: string, after: string) => apply((t, s, e) => wrapSelection(t, s, e, before, after));

  // Keep the text field's selection when a toolbar button is pressed.
  const keep = { onMouseDown: (e: { preventDefault: () => void }) => e.preventDefault() };

  return (
    <div className="format-toolbar">
      <button type="button" className="link format-toggle" aria-expanded={open} aria-label={`${open ? "Hide" : "Show"} formatting for ${label}`} onClick={toggle}>
        <span className="format-caret" aria-hidden>
          {open ? "▾" : "▸"}
        </span>
        Formatting
      </button>
      {open && (
        <div className="format-buttons row wrap" role="toolbar" aria-label={`${label} formatting`}>
          <button type="button" {...keep} disabled={disabled} title="Bold (Ctrl+B)" aria-label="Bold" onClick={() => wrap("**", "**")}>
            <b>B</b>
          </button>
          <button type="button" {...keep} disabled={disabled} title="Italic (Ctrl+I)" aria-label="Italic" onClick={() => wrap("*", "*")}>
            <i>I</i>
          </button>
          <button type="button" {...keep} disabled={disabled} title="Underline (Ctrl+U)" aria-label="Underline" onClick={() => wrap("__", "__")}>
            <u>U</u>
          </button>
          <button type="button" {...keep} disabled={disabled} title="Strikethrough" aria-label="Strikethrough" onClick={() => wrap("~~", "~~")}>
            <s>S</s>
          </button>
          <select
            aria-label="Font for selected text"
            value=""
            disabled={disabled}
            onChange={(e) => {
              const v = e.target.value;
              if (v) wrap(`[font=${v}]`, "[/font]");
            }}
          >
            <option value="">Font…</option>
            <option value="sans">Sans serif</option>
            <option value="serif">Serif</option>
            <option value="mono">Monospace</option>
            {fonts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.originalFilename}
              </option>
            ))}
          </select>
          <span className="row" style={{ gap: 4, alignItems: "center" }}>
            <input type="color" aria-label="Text color" value={color} disabled={disabled} onChange={(e) => setColor(e.target.value)} />
            <button type="button" {...keep} disabled={disabled} title="Color the selected text" onClick={() => wrap(`[color=${color}]`, "[/color]")}>
              Color
            </button>
          </span>
          <button type="button" {...keep} disabled={disabled} title="Remove formatting from the selected text, or from all of it when nothing is selected" onClick={() => apply(clearSelection)}>
            Clear formatting
          </button>
        </div>
      )}
    </div>
  );
}

/** Ctrl+B, Ctrl+I and Ctrl+U in a text field with a formatting toolbar. */
export function formatShortcut(e: KeyboardEvent<Field>, value: string, onChange: (v: string) => void) {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return;
  const marks: Record<string, [string, string]> = { b: ["**", "**"], i: ["*", "*"], u: ["__", "__"] };
  const m = marks[e.key.toLowerCase()];
  if (!m) return;
  e.preventDefault();
  const el = e.currentTarget;
  const next = wrapSelection(value, el.selectionStart ?? value.length, el.selectionEnd ?? value.length, m[0], m[1]);
  onChange(next.text);
  requestAnimationFrame(() => {
    if (el.value !== next.text) return;
    el.setSelectionRange(next.start, next.end);
  });
}
