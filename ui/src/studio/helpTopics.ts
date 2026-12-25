// The user guide split into sections, which section explains which screen,
// and searching it. Pure: the text comes in as a parameter.

export interface HelpSection {
  /** Anchor made from the heading, as links in the guide use it. */
  id: string;
  title: string;
  /** 2 for a chapter, 3 or 4 for a part of one. */
  level: number;
  /** Titles of the chapters this one is in. */
  path: string[];
  /** The section's own text, without its parts. */
  body: string;
}

/** Heading text to link anchor, the way GitHub makes them. */
export const anchor = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .trim()
    .replace(/\s/g, "-");

export function parseGuide(markdown: string): HelpSection[] {
  const out: HelpSection[] = [];
  const stack: string[] = [];
  let code = false;
  let body: string[] = [];
  const flush = () => {
    if (out.length) out[out.length - 1].body = body.join("\n").replace(/^\s*---\s*$/gm, "").trim();
    body = [];
  };
  for (const line of markdown.split(/\r?\n/)) {
    if (line.startsWith("```")) code = !code;
    const m = code ? null : /^(#{2,4})\s+(.*)$/.exec(line);
    if (!m) {
      body.push(line);
      continue;
    }
    flush();
    const level = m[1].length;
    const title = m[2].trim();
    stack.length = level - 2;
    out.push({ id: anchor(title), title: title.replace(/^\d+\.\s*/, ""), level, path: stack.filter(Boolean), body: "" });
    stack[level - 2] = title.replace(/^\d+\.\s*/, "");
  }
  flush();
  return out.filter((s) => s.title !== "Contents");
}

/** A section with all its parts, in order. */
export function chapter(sections: HelpSection[], id: string): HelpSection[] {
  const at = sections.findIndex((s) => s.id === id);
  if (at < 0) return [];
  let end = at + 1;
  while (end < sections.length && sections[end].level > sections[at].level) end++;
  return sections.slice(at, end);
}

/** Screen address (longest match first) to the guide heading that explains it. */
const TOPICS: [string, string][] = [
  ["/setup?tab=element", "Elements"],
  ["/setup?tab=resource", "Resources"],
  ["/setup?tab=cardType", "Card types and their fields"],
  ["/setup?tab=rarity", "Rarities and keywords"],
  ["/setup?tab=keyword", "Rarities and keywords"],
  ["/setup?tab=requirement", "Summoning requirements"],
  ["/setup?tab=visualEffect", "Visual effects"],
  ["/setup?tab=rules", "Game rules"],
  ["/setup?tab=style", "A style for your game"],
  ["/setup", "Game setup: the building blocks"],
  ["/cards/new", "The card editor"],
  ["/set-plan", "The set planner"],
  ["/cards/", "The card editor"],
  ["/cards", "The library"],
  ["/templates", "Templates: how cards look"],
  ["/design-check", "The design checker"],
  ["/effects", "Abilities and effects"],
  ["/packs", "Card packs"],
  ["/decks", "Decks and the Deck Builder"],
  ["/bench", "Testing on the test bench"],
  ["/rewards", "Rewards"],
  ["/campaigns", "Campaigns"],
  ["/shop", "Shop"],
  ["/events", "Events"],
  ["/popups", "Pop-ups"],
  ["/themes", "Themes"],
  ["/pack-test", "Card packs"],
  ["/limited-test", "Sealed and draft"],
  ["/scenarios", "Scenarios"],
  ["/card-tests", "Card tests"],
  ["/reports", "Tester feedback"],
  ["/opponents", "Computer opponents of your own"],
  ["/game", "Playing in Game Studio"],
  ["/table-designer", "The table designer"],
  ["/front-end", "Designing what players see (Front End)"],
  ["/addons", "Addons: sharing parts of a game"],
  ["/rulebook", "A rulebook to print"],
  ["/publish", "Publishing a finished game"],
  ["/settings", "Where your files live"],
  ["/dashboard", "The dashboard"],
  ["/projects", "Projects"],
  ["/project", "Projects"],
  ["/", "How Homebrew thinks about a game"],
];

/** The section that explains a screen. */
export function topicFor(sections: HelpSection[], address: string): string {
  const title = TOPICS.find(([p]) => (p === "/" ? true : address.startsWith(p)))![1];
  return (sections.find((s) => s.title === title) ?? sections[0])?.id ?? "";
}

/** Guide headings the topic list names; a test keeps them real. */
export const TOPIC_TITLES = TOPICS.map(([, t]) => t);

/** Plain text of a piece of the guide, for searching and showing a snippet. */
export const plain = (md: string) =>
  md
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_`|#>]/g, "")
    .replace(/\s-{3,}\s?/g, " ")
    .replace(/\s+/g, " ")
    .trim();

export interface HelpHit {
  section: HelpSection;
  snippet: string;
}

/** Sections that have every word, those with a word in the title first. */
export function searchGuide(sections: HelpSection[], text: string, max = 20): HelpHit[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const hits: { s: HelpSection; score: number; snippet: string }[] = [];
  for (const s of sections) {
    const title = s.title.toLowerCase();
    const body = plain(s.body);
    const low = body.toLowerCase();
    if (!words.every((w) => title.includes(w) || low.includes(w))) continue;
    const inTitle = words.filter((w) => title.includes(w)).length;
    const first = Math.min(...words.map((w) => low.indexOf(w)).filter((i) => i >= 0), low.length);
    const from = Math.max(0, first - 40);
    const snippet = `${from > 0 ? "…" : ""}${body.slice(from, from + 140)}${body.length > from + 140 ? "…" : ""}`;
    const count = words.reduce((n, w) => n + low.split(w).length - 1, 0);
    hits.push({ s, score: inTitle * 100 + Math.min(count, 50), snippet });
  }
  return hits
    .sort((a, b) => b.score - a.score)
    .slice(0, max)
    .map((h) => ({ section: h.s, snippet: h.snippet }));
}
