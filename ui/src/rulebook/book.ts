// The rulebook as shown: the creator's changes (`rules.rulebook`) laid over
// the sections written from the rules.
import type { Rulebook, RulebookSection } from "../api/types";
import type { DescribeContext } from "../effects/describe";
import { generatePart, PART_TITLES, RULEBOOK_PARTS, type RulebookPart } from "./generate";

export interface BookSection {
  id: string;
  part?: RulebookPart;
  title: string;
  /** What is shown: the creator's text, or the written one. */
  text: string;
  /** What the app writes for this part now. */
  written: string;
  edited: boolean;
  /** The rules have changed since the creator edited this text. */
  outdated: boolean;
  hidden: boolean;
}

const isPart = (p: string | undefined): p is RulebookPart => (RULEBOOK_PARTS as readonly string[]).includes(p ?? "");

/** A short mark of a text (FNV-1a), to notice that it changed. */
export function markOf(text: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
  return `${(h >>> 0).toString(36)}-${text.length.toString(36)}`;
}

/** The saved sections, with every written part that is missing among them. */
export function allSections(book: Rulebook | undefined): RulebookSection[] {
  const saved = book?.sections ?? [];
  const have = new Set(saved.map((s) => s.part));
  const ids = new Set(saved.map((s) => s.id));
  const free = (id: string) => {
    let out = id;
    for (let n = 2; ids.has(out); n++) out = `${id}_${n}`;
    ids.add(out);
    return out;
  };
  return [...saved, ...RULEBOOK_PARTS.filter((p) => !have.has(p)).map((part) => ({ id: free(part), part }))];
}

export function resolveBook(book: Rulebook | undefined, d: DescribeContext): BookSection[] {
  return allSections(book).flatMap((s): BookSection[] => {
    // A part written by a newer version of the app, with nothing of the creator's in it.
    if (s.part && !isPart(s.part) && s.text === undefined) return [];
    const part = isPart(s.part) ? s.part : undefined;
    const written = part ? generatePart(part, d) : "";
    return [
      {
        id: s.id,
        part,
        title: s.title?.trim() || (part ? PART_TITLES[part] : "Section"),
        text: s.text ?? written,
        written,
        edited: part !== undefined && s.text !== undefined,
        outdated: part !== undefined && s.text !== undefined && s.basis !== undefined && s.basis !== markOf(written),
        hidden: !!s.hidden,
      },
    ];
  });
}

/** `book` without empty settings, or undefined when nothing is changed. */
export function cleanBook(book: Rulebook): Rulebook | undefined {
  const drop = <T extends object>(o: T) => Object.fromEntries(Object.entries(o).filter(([, v]) => v !== undefined && v !== "" && v !== false)) as T;
  const look = drop(book.look ?? {});
  // An emptied text is the creator's choice; only settings are dropped.
  const sections = (book.sections ?? []).map((s) => ({ ...drop(s), ...(s.text !== undefined ? { text: s.text } : {}) }));
  const plain = sections.length <= RULEBOOK_PARTS.length && sections.every((s, i) => s.part === RULEBOOK_PARTS[i] && s.id === s.part && Object.keys(s).length === 2);
  const out: Rulebook = {
    ...(book.title?.trim() ? { title: book.title.trim() } : {}),
    ...(book.intro?.trim() ? { intro: book.intro } : {}),
    ...(sections.length && !plain ? { sections } : {}),
    ...(Object.keys(look).length ? { look } : {}),
  };
  return Object.keys(out).length ? out : undefined;
}

/* --------------------------------------------------------------- text */

export type TextBlock = { kind: "h2" | "h3" | "p"; text: string } | { kind: "ul" | "ol"; items: string[] };

/** The blocks of a section's text: headings, lists and paragraphs. */
export function textBlocks(text: string): TextBlock[] {
  const out: TextBlock[] = [];
  let open = false;
  for (const raw of text.replace(/\r\n?/g, "\n").split("\n")) {
    const line = raw.trim();
    const last = out[out.length - 1];
    if (!line) {
      open = false;
      continue;
    }
    const head = /^(#{1,3})\s+(.*)$/.exec(line);
    const item = /^(?:([-•])|(\d{1,3})[.)])\s+(.*)$/.exec(line) ?? /^(\*)()\s+(.*)$/.exec(line);
    if (head) {
      out.push({ kind: head[1].length > 2 ? "h3" : "h2", text: head[2] });
      open = false;
    } else if (item) {
      const kind = item[2] ? "ol" : "ul";
      // A blank line between items does not end the list.
      if (last && last.kind === kind && "items" in last) last.items.push(item[3]);
      else out.push({ kind, items: [item[3]] });
      open = true;
    } else if (open && last) {
      if ("items" in last) last.items[last.items.length - 1] += `\n${line}`;
      else last.text += `\n${line}`;
    } else {
      out.push({ kind: "p", text: line });
      open = true;
    }
  }
  return out;
}

/** The whole book as a Markdown file. */
export function bookMarkdown(title: string, intro: string, sections: BookSection[]): string {
  const shown = sections.filter((s) => !s.hidden && s.text.trim());
  return `${[`# ${title}`, intro.trim(), ...shown.map((s) => `## ${s.title}\n\n${s.text.trim()}`)].filter(Boolean).join("\n\n")}\n`;
}
