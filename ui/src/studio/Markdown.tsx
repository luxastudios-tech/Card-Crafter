// Draws the subset of Markdown the user guide is written in: paragraphs,
// headings, lists (also inside lists), tables, code, bold, italic and links.
// It builds React elements, never HTML from text.
import type { ReactNode } from "react";

const INLINE = /(`[^`]+`)|(\*\*(?:[^*]|\*(?!\*))+\*\*)|(\[[^\]]+\]\([^)\s]+\))|(\*[^*\s][^*]*\*)/g;

export function inline(text: string, onLink: (href: string) => (() => void) | null): ReactNode[] {
  const out: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(INLINE)) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const t = m[0];
    const key = m.index;
    if (m[1]) out.push(<code key={key}>{t.slice(1, -1)}</code>);
    else if (m[2]) out.push(<strong key={key}>{inline(t.slice(2, -2), onLink)}</strong>);
    else if (m[3]) {
      const [, label, href] = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(t)!;
      const go = onLink(href);
      out.push(
        go ? (
          <button key={key} type="button" className="link" onClick={go}>
            {inline(label, () => null)}
          </button>
        ) : (
          <span key={key}>{inline(label, () => null)}</span>
        ),
      );
    } else out.push(<em key={key}>{inline(t.slice(1, -1), onLink)}</em>);
    last = m.index + t.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

const ITEM = /^(\s*)([-*]|\d+\.)\s+(.*)$/;
const cells = (row: string) =>
  row
    .trim()
    .replace(/^\||\|$/g, "")
    .split(/(?<!\\)\|/)
    .map((c) => c.trim().replace(/\\\|/g, "|"));

export function Markdown({ text, onLink = () => null }: { text: string; onLink?: (href: string) => (() => void) | null }) {
  return <>{blocks(text.split(/\r?\n/), onLink)}</>;
}

function blocks(lines: string[], onLink: (href: string) => (() => void) | null): ReactNode[] {
  const out: ReactNode[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    if (line.trimStart().startsWith("```")) {
      const code: string[] = [];
      for (i++; i < lines.length && !lines[i].trimStart().startsWith("```"); i++) code.push(lines[i]);
      i++;
      out.push(<pre key={i}>{code.join("\n")}</pre>);
      continue;
    }
    if (line.trimStart().startsWith("|") && /^\s*\|[\s:|-]+\|\s*$/.test(lines[i + 1] ?? "")) {
      const head = cells(line);
      const rows: string[][] = [];
      for (i += 2; i < lines.length && lines[i].trimStart().startsWith("|"); i++) rows.push(cells(lines[i]));
      out.push(
        <table key={i} className="table compact">
          <thead>
            <tr>
              {head.map((c, k) => (
                <th key={k}>{inline(c, onLink)}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r, j) => (
              <tr key={j}>
                {r.map((c, k) => (
                  <td key={k}>{inline(c, onLink)}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>,
      );
      continue;
    }
    const item = ITEM.exec(line);
    if (item) {
      const indent = item[1].length;
      const ordered = /\d/.test(item[2]);
      const first = ordered ? parseInt(item[2]) : 1;
      const items: string[][] = [];
      while (i < lines.length) {
        const m = ITEM.exec(lines[i]);
        if (m && m[1].length === indent && /\d/.test(m[2]) === ordered) items.push([m[3]]);
        else if (items.length && lines[i].trim() && /^\s+/.exec(lines[i]) && /^\s+/.exec(lines[i])![0].length > indent) items[items.length - 1].push(lines[i].slice(Math.min(/^\s+/.exec(lines[i])![0].length, indent + (ordered ? 3 : 2))));
        else break;
        i++;
      }
      const List = ordered ? "ol" : "ul";
      out.push(
        <List key={i} {...(first > 1 ? { start: first } : {})}>
          {items.map((own, j) => {
            // Lines straight after the first belong to the same sentence.
            let n = 1;
            while (n < own.length && !ITEM.test(own[n]) && !/^\s*(\||```)/.test(own[n])) n++;
            return (
              <li key={j}>
                {inline(own.slice(0, n).map((l) => l.trim()).join(" "), onLink)}
                {n < own.length && blocks(own.slice(n), onLink)}
              </li>
            );
          })}
        </List>,
      );
      continue;
    }
    if (line.startsWith("#")) {
      out.push(<h4 key={i}>{inline(line.replace(/^#+\s*/, ""), onLink)}</h4>);
      i++;
      continue;
    }
    const para: string[] = [];
    while (i < lines.length && lines[i].trim() && !ITEM.test(lines[i]) && !/^\s*(\||```|#)/.test(lines[i])) para.push(lines[i++].replace(/^>\s?/, ""));
    if (!para.length) para.push(lines[i++]);
    out.push(<p key={i}>{inline(para.join(" "), onLink)}</p>);
  }
  return out;
}
