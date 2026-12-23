// A small code editor for Lua: line numbers, colors, tab and line indents.
// A plain text area holds the text (so selection, undo and screen readers
// work as everywhere else); the colored copy is drawn behind it.
import { useImperativeHandle, useLayoutEffect, useMemo, useRef, type KeyboardEvent, type Ref } from "react";

const KEYWORDS = new Set("and break do else elseif end false for function goto if in local nil not or repeat return then true until while".split(" "));
const TOKEN = /(--\[(=*)\[[\s\S]*?(?:\]\2\]|$)|--[^\n]*)|(\[(=*)\[[\s\S]*?(?:\]\4\]|$)|"(?:\\[\s\S]|[^"\\\n])*"?|'(?:\\[\s\S]|[^'\\\n])*'?)|(\b0[xX][\da-fA-F]+|\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)|([A-Za-z_]\w*(?:\.\w+)*)/g;

export type Piece = { text: string; kind?: "comment" | "string" | "number" | "keyword" | "api" };

/** Split Lua into colored pieces. Joined together they are the code again. */
export function luaPieces(code: string): Piece[] {
  const out: Piece[] = [];
  let at = 0;
  for (const m of code.matchAll(TOKEN)) {
    if (m.index > at) out.push({ text: code.slice(at, m.index) });
    const word = m[6];
    const kind = m[1] !== undefined ? "comment" : m[3] !== undefined ? "string" : m[5] !== undefined ? "number" : KEYWORDS.has(word) ? "keyword" : /^(cardforge|ctx|params)\b/.test(word) ? "api" : undefined;
    out.push({ text: m[0], kind });
    at = m.index + m[0].length;
  }
  if (at < code.length) out.push({ text: code.slice(at) });
  return out;
}

const INDENT = "  ";

/** Indent (or take back) every line the selection touches. */
export function shiftLines(text: string, from: number, to: number, back: boolean): { text: string; from: number; to: number } {
  const start = text.lastIndexOf("\n", from - 1) + 1;
  // A selection ending at the start of a line leaves that line alone.
  const last = to > from && text[to - 1] === "\n" ? to - 1 : to;
  const stop = text.indexOf("\n", last);
  const end = stop < 0 ? text.length : stop;
  let first = 0;
  let total = 0;
  const lines = text
    .slice(start, end)
    .split("\n")
    .map((line, i) => {
      const cut = back ? -Math.min(INDENT.length, line.length - line.trimStart().length) : line ? INDENT.length : 0;
      if (i === 0) first = cut;
      total += cut;
      return cut < 0 ? line.slice(-cut) : cut ? INDENT + line : line;
    });
  return { text: text.slice(0, start) + lines.join("\n") + text.slice(end), from: Math.max(start, from + first), to: Math.max(start, to + total) };
}

export interface CodeEditorHandle {
  goTo: (line: number) => void;
  insert: (text: string) => void;
}

export function CodeEditor({ value, onChange, readOnly, label, badLines = [], onRun, ref }: { value: string; onChange: (v: string) => void; readOnly?: boolean; label: string; badLines?: number[]; /** Ctrl+Enter. */ onRun?: () => void; ref?: Ref<CodeEditorHandle> }) {
  const area = useRef<HTMLTextAreaElement>(null);
  const back = useRef<HTMLPreElement>(null);
  const gutter = useRef<HTMLDivElement>(null);
  const pieces = useMemo(() => luaPieces(value), [value]);
  const lines = useMemo(() => value.split("\n").length, [value]);

  const follow = () => {
    const a = area.current;
    if (!a) return;
    if (back.current) back.current.style.transform = `translate(${-a.scrollLeft}px, ${-a.scrollTop}px)`;
    if (gutter.current) gutter.current.style.transform = `translateY(${-a.scrollTop}px)`;
  };
  useLayoutEffect(follow, [value]);

  /** Replace a range the way typing does, so Ctrl+Z takes it back. */
  const type = (from: number, to: number, text: string, select?: [number, number]) => {
    const a = area.current;
    if (!a) return;
    a.focus();
    a.setSelectionRange(from, to);
    let done = false;
    try {
      done = text ? document.execCommand("insertText", false, text) : document.execCommand("delete");
    } catch {
      // Not available (tests): set the text instead.
    }
    if (!done) {
      const next = a.value.slice(0, from) + text + a.value.slice(to);
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(a, next);
      a.dispatchEvent(new Event("input", { bubbles: true }));
    }
    const [s, e] = select ?? [from + text.length, from + text.length];
    a.setSelectionRange(s, e);
  };

  useImperativeHandle(ref, () => ({
    goTo: (line) => {
      const a = area.current;
      if (!a) return;
      const all = a.value.split("\n");
      const n = Math.min(Math.max(line, 1), all.length);
      const start = all.slice(0, n - 1).reduce((s, l) => s + l.length + 1, 0);
      a.focus();
      a.setSelectionRange(start, start + all[n - 1].length);
      a.scrollTop = Math.max(0, (n - 4) * (a.scrollHeight / all.length));
      follow();
    },
    insert: (text) => {
      const a = area.current;
      if (a && !a.readOnly) type(a.selectionStart, a.selectionEnd, text);
    },
  }));

  const keys = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const a = e.currentTarget;
    const { selectionStart: from, selectionEnd: to, value: text } = a;
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      onRun?.();
      return;
    }
    if (readOnly || e.nativeEvent.isComposing || e.ctrlKey || e.metaKey || e.altKey) return;
    // Escape leaves the editor, so Tab can move on for keyboard users.
    if (e.key === "Escape") a.blur();
    else if (e.key === "Tab") {
      e.preventDefault();
      if (from === to && !e.shiftKey) type(from, to, INDENT);
      else {
        const n = shiftLines(text, from, to, e.shiftKey);
        if (n.text === text) return;
        const start = text.lastIndexOf("\n", from - 1) + 1;
        // Only the touched lines are replaced.
        let tail = 0;
        while (tail < text.length - to && text[text.length - 1 - tail] === n.text[n.text.length - 1 - tail]) tail++;
        type(start, text.length - tail, n.text.slice(start, n.text.length - tail), [n.from, n.to]);
      }
    } else if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      const line = text.slice(text.lastIndexOf("\n", from - 1) + 1, from);
      const opens = /(\b(then|do|else|repeat)|\bfunction\b[^()]*\([^()]*\)|[{(])\s*$/.test(line.replace(/--.*$/, ""));
      type(from, to, `\n${/^[ \t]*/.exec(line)![0]}${opens ? INDENT : ""}`);
    }
  };

  return (
    <div className="code-editor">
      <div className="code-gutter" aria-hidden="true">
        <div ref={gutter}>
          {Array.from({ length: lines }, (_, i) => (
            <div key={i} className={badLines.includes(i + 1) ? "bad" : undefined}>
              {i + 1}
            </div>
          ))}
        </div>
      </div>
      <div className="code-body">
        <pre ref={back} aria-hidden="true">
          {pieces.map((p, i) => (p.kind ? <span key={i} className={`lua-${p.kind}`}>{p.text}</span> : p.text))}
          {"\n"}
        </pre>
        <textarea ref={area} value={value} readOnly={readOnly} aria-label={label} spellCheck={false} autoCapitalize="off" autoComplete="off" wrap="off" onChange={(e) => onChange(e.target.value)} onScroll={follow} onKeyDown={keys} />
      </div>
    </div>
  );
}
