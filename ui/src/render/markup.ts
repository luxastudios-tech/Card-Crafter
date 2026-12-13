// Formatting markup in card text: **bold**, *italic*, __underline__,
// ~~strikethrough~~, [font=serif]…[/font] and [color=#c62828]…[/color].
// ~fire.png~ (or [icon=fire.png]) draws an imported icon in the line, as tall
// as the text around it; [icon=Fire] draws an element's or resource's icon.
// A marker with no partner is kept as typed, so "2 * 3" stays plain, and a
// backslash before a marker character (\* \_ \~ \[) shows that character.

/** How a run of text is drawn. Absent means "as the text box says". */
export interface TextStyle {
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  strike?: boolean;
  /** A built-in family (sans, serif, mono) or an imported font's asset id. */
  font?: string;
  /** A CSS hex color. */
  color?: string;
}

export interface StyledRun extends TextStyle {
  text: string;
  /** An inline icon: what was written in [icon=…]. Its text is "". */
  icon?: string;
}

export const BUILTIN_FONTS = ["sans", "serif", "mono"] as const;

type Toggle = "bold" | "italic" | "underline" | "strike";
const TOGGLES: Record<string, Toggle> = { "**": "bold", "*": "italic", __: "underline", "~~": "strike" };

type Token =
  | { t: "text"; text: string }
  | { t: "toggle"; style: Toggle; raw: string }
  | { t: "open"; tag: "font" | "color"; value: string; raw: string }
  | { t: "close"; tag: "font" | "color"; raw: string }
  | { t: "icon"; value: string; raw: string };

const COLOR = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;
const FONT = /^[A-Za-z0-9-]{1,64}$/;
const TAG = /^\[(font|color|icon)=([^\]\n]{1,64})\]|^\[\/(font|color)\]/i;
/** What [icon=…] may name: an asset id, or an element or resource name. */
const ICON = /^[\p{L}\p{N} _.'()-]{1,64}$/u;
/** `~name.png~`: an icon named by its file name, written as you type. */
const TILDE_ICON = /^~([^~\n[\]]{1,64}?\.(?:png|jpe?g|webp|svg|gif))~/i;

/** The markup for an icon, as `iconMarkup` would write it back. */
export const iconMarkup = (value: string) => (/\.(?:png|jpe?g|webp|svg|gif)$/i.test(value) && !value.includes("~") ? `~${value}~` : `[icon=${value}]`);

function tokenize(text: string): Token[] {
  const out: Token[] = [];
  let buf = "";
  const flush = () => {
    if (buf) out.push({ t: "text", text: buf });
    buf = "";
  };
  let i = 0;
  while (i < text.length) {
    const ch = text[i];
    if (ch === "\\" && i + 1 < text.length && "*_~[\\".includes(text[i + 1])) {
      buf += text[i + 1];
      i += 2;
      continue;
    }
    const two = text.slice(i, i + 2);
    if (two === "**" || two === "__" || two === "~~") {
      flush();
      out.push({ t: "toggle", style: TOGGLES[two], raw: two });
      i += 2;
      continue;
    }
    if (ch === "~") {
      const m = TILDE_ICON.exec(text.slice(i));
      if (m && ICON.test(m[1].trim())) {
        flush();
        out.push({ t: "icon", value: m[1].trim(), raw: m[0] });
        i += m[0].length;
        continue;
      }
    }
    if (ch === "*") {
      flush();
      out.push({ t: "toggle", style: "italic", raw: ch });
      i += 1;
      continue;
    }
    if (ch === "[") {
      const m = TAG.exec(text.slice(i));
      if (m) {
        if (m[3]) {
          flush();
          out.push({ t: "close", tag: m[3].toLowerCase() as "font" | "color", raw: m[0] });
          i += m[0].length;
          continue;
        }
        const tag = m[1].toLowerCase() as "font" | "color" | "icon";
        const value = m[2].trim();
        if (tag === "icon") {
          if (ICON.test(value)) {
            flush();
            out.push({ t: "icon", value, raw: m[0] });
            i += m[0].length;
            continue;
          }
        } else if (tag === "color" ? COLOR.test(value) : FONT.test(value)) {
          flush();
          out.push({ t: "open", tag, value, raw: m[0] });
          i += m[0].length;
          continue;
        }
      }
    }
    buf += ch;
    i += 1;
  }
  flush();
  return out;
}

function lastIndex<T>(list: T[], test: (x: T) => boolean): number {
  for (let i = list.length - 1; i >= 0; i--) if (test(list[i])) return i;
  return -1;
}

/** Which marker tokens have a partner; the rest are shown as typed. */
function pairs(tokens: Token[]): Set<number> {
  const paired = new Set<number>();
  const open: number[] = [];
  tokens.forEach((tok, i) => {
    if (tok.t === "toggle") {
      const at = lastIndex(open, (j) => {
        const o = tokens[j];
        return o.t === "toggle" && o.style === tok.style;
      });
      if (at >= 0) {
        paired.add(open[at]).add(i);
        open.splice(at, 1);
      } else open.push(i);
    } else if (tok.t === "open") open.push(i);
    else if (tok.t === "close") {
      const at = lastIndex(open, (j) => {
        const o = tokens[j];
        return o.t === "open" && o.tag === tok.tag;
      });
      if (at >= 0) {
        paired.add(open[at]).add(i);
        open.splice(at, 1);
      }
    }
  });
  return paired;
}

/** Whether two runs are drawn alike, so their text can be joined. Icons never join. */
export const sameStyle = (a: TextStyle & { icon?: string }, b: TextStyle & { icon?: string }) =>
  !a.icon &&
  !b.icon &&
  !!a.bold === !!b.bold && !!a.italic === !!b.italic && !!a.underline === !!b.underline && !!a.strike === !!b.strike && a.font === b.font && a.color === b.color;

/** Split marked-up text into runs that each have one style. */
export function parseMarkup(text: string): StyledRun[] {
  const tokens = tokenize(text);
  const paired = pairs(tokens);
  const on: Record<Toggle, boolean> = { bold: false, italic: false, underline: false, strike: false };
  const fonts: string[] = [];
  const colors: string[] = [];
  const out: StyledRun[] = [];
  const style = (): TextStyle => {
    const style: TextStyle = {};
    if (on.bold) style.bold = true;
    if (on.italic) style.italic = true;
    if (on.underline) style.underline = true;
    if (on.strike) style.strike = true;
    if (fonts.length) style.font = fonts[fonts.length - 1];
    if (colors.length) style.color = colors[colors.length - 1];
    return style;
  };
  const emit = (t: string) => {
    if (!t) return;
    const s = style();
    const last = out[out.length - 1];
    if (last && sameStyle(last, s)) last.text += t;
    else out.push({ text: t, ...s });
  };
  tokens.forEach((tok, i) => {
    if (tok.t === "text") return emit(tok.text);
    if (tok.t === "icon") return void out.push({ text: "", ...style(), icon: tok.value });
    if (!paired.has(i)) return emit(tok.raw);
    if (tok.t === "toggle") on[tok.style] = !on[tok.style];
    else if (tok.t === "open") (tok.tag === "font" ? fonts : colors).push(tok.value);
    else (tok.tag === "font" ? fonts : colors).pop();
  });
  return out;
}

/** The text without its formatting markup (and without icons), for lists and plain displays. */
export function plainText(text: string, opts: { keepIcons?: boolean } = {}): string {
  return parseMarkup(text)
    .map((r) => (r.icon && opts.keepIcons ? iconMarkup(r.icon) : r.text))
    .join("");
}

/** Imported font asset ids named in [font=…] tags. */
export function markupFonts(text: string): string[] {
  const ids = new Set<string>();
  for (const m of text.matchAll(/\[font=([A-Za-z0-9-]{1,64})\]/gi)) {
    const v = m[1];
    if (!(BUILTIN_FONTS as readonly string[]).includes(v.toLowerCase())) ids.add(v);
  }
  return [...ids];
}

/** What each [icon=…] in a text names, in order of first use. */
export function markupIcons(text: string): string[] {
  const out = new Set<string>();
  for (const r of parseMarkup(text)) if (r.icon) out.add(r.icon);
  return [...out];
}
