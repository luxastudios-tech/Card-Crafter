import { describe, expect, it } from "vitest";
import type { SetupSnapshot } from "./api/types";
import { allSections, bookMarkdown, cleanBook, markOf, resolveBook, textBlocks } from "./rulebook/book";
import { cardParts } from "./rulebook/build";
import { generatePart, RULEBOOK_PARTS } from "./rulebook/generate";
import { bookHtml, type BookPage } from "./rulebook/page";
import { templateForCard } from "./render/resolve";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const d = (change?: (s: SetupSnapshot) => void) => {
  const snap = demoSnapshot();
  change?.(snap);
  return { snap, library: [] };
};

describe("what the rulebook says by itself", () => {
  it("follows the game's settings", () => {
    const x = d((s) => {
      s.rules.setup = { startingHand: 5, firstPlayer: "random", firstTurnDraw: true, mulligan: { max: 2, fewerEachTime: 1, freeFirst: true }, laterPlayerCards: 1 };
      s.rules.turn.maxHandSize = null;
      s.rules.players = 4;
    });
    const setup = generatePart("setup", x);
    expect(setup).toContain("Draw 5 cards.");
    expect(setup).toContain("up to 2 times. Draw 1 card fewer each time, except the first time.");
    expect(setup).toContain("Every player who does not go first gets 1 more card.");
    expect(setup.split("\n").map((l) => /^(\d+)\. /.exec(l)?.[1])).toEqual(setup.split("\n").map((_, i) => String(i + 1)));
    expect(generatePart("turn", x)).not.toContain("hold");
    expect(generatePart("goal", x)).toContain("A player with 0 Health loses.");
    expect(generatePart("need", x)).toContain("4 players");
    expect(generatePart("combat", x)).toContain("another player");
  });

  it("leaves out what the game does not have", () => {
    const x = d((s) => {
      s.elements = [];
      s.resources = [];
      s.keywords = [];
      s.requirements = [];
      s.cardTypes = [];
      s.rules = { ...s.rules, winConditions: [], stateChecks: [], deck: { minSize: 0, maxSize: null, maxCopies: null, maxCopiesByRarity: {} } };
    });
    for (const p of ["goal", "combat", "types", "resources", "elements", "keywords"] as const) expect(generatePart(p, x)).toBe("");
    expect(generatePart("need", x)).toContain("any number of cards");
  });

  it("writes every section of the demo game without a gap in its words", () => {
    for (const p of RULEBOOK_PARTS.filter((x) => !["markets", "states", "board", "teams"].includes(x))) {
      const t = generatePart(p, d());
      expect(t.trim(), p).not.toBe("");
      expect(t, p).not.toMatch(/undefined|null|\(missing\)|NaN|\[object|Example/);
    }
  });
});

it("explains markets and match states", () => {
  const x = d((s) => {
    const health = s.resources.find((r) => r.name === "Health")!.id;
    s.rules.markets = [{ id: "shop", name: "Bazaar", row: "field", deck: "deck", size: 5, refill: "turnStarts", sweep: true, resource: health, price: { kind: "fixed", amount: 2 }, place: "top", to: "deck", perTurn: 1, phases: ["main"], cards: [] }];
    s.rules.states = [
      { id: "weather", name: "Weather", values: [{ id: "sun", name: "Sun" }, { id: "rain", name: "Rain", description: "Everyone is wet" }], start: 1, advance: { every: "round" } },
      { id: "threat", name: "Threat", start: 2, min: 0, max: 9, advance: { every: "turn", by: 3 } },
    ];
  });
  expect(generatePart("markets", x)).toBe("### Bazaar\n\n5 cards from the Deck lie face up in the Field, for sale to everyone.\n\n- On your turn, in the Main phase, you may buy one of them. A card costs 2 Health.\n- Put a card you buy on top of your Deck.\n- At the start of each turn, replace the whole row.");
  const states = generatePart("states", x);
  expect(states).toContain("It starts at Rain. It moves on to the next one every round.");
  expect(states).toContain("- **Rain.** Everyone is wet.");
  expect(states).toContain("It starts at 2, and is never below 0 or above 9. It goes up by 3 every turn.");
});

describe("the creator's changes", () => {
  it("keep their place, and say when the rules moved on", () => {
    const written = generatePart("goal", d());
    const book = { sections: [{ id: "own_1", title: "Story", text: "Long ago" }, { id: "goal", part: "goal", text: "Win!", basis: markOf(written) }] };
    const now = resolveBook(book, d());
    expect(now.map((s) => s.id).slice(0, 3)).toEqual(["own_1", "goal", "need"]);
    expect(now).toHaveLength(RULEBOOK_PARTS.length + 1);
    expect(now[1]).toMatchObject({ text: "Win!", edited: true, outdated: false });
    const later = resolveBook(book, d((s) => (s.rules.winConditions = [])));
    expect(later[1]).toMatchObject({ text: "Win!", outdated: true });
    expect(later[2].edited).toBe(false);
  });

  it("save nothing when nothing is changed", () => {
    expect(cleanBook({ title: " ", sections: allSections(undefined), look: { paper: undefined } })).toBeUndefined();
    const hidden = allSections(undefined).map((s) => (s.part === "zones" ? { ...s, hidden: true } : s));
    expect(cleanBook({ sections: hidden })?.sections).toHaveLength(RULEBOOK_PARTS.length);
    // Emptying a section is a change too.
    expect(cleanBook({ sections: [{ id: "goal", part: "goal", text: "" }] })).toEqual({ sections: [{ id: "goal", part: "goal", text: "" }] });
  });
});

const page = (p: Partial<BookPage>): BookPage => ({ title: "T", intro: "", sections: [], look: {}, accent: "#112233", font: "serif", headingFont: "serif", fontCss: "", icon: () => null, ...p });
const own = (text: string, id = "a") => ({ id, title: "A", text, written: "", edited: false, outdated: false, hidden: false });

describe("the printed page", () => {
  it("turns lists, headings and paragraphs into blocks", () => {
    expect(textBlocks("One\ntwo\n\n### H\n- a\n  more\n\n- b\n1. x\n2) y\n\n*not a list*")).toEqual([
      { kind: "p", text: "One\ntwo" },
      { kind: "h3", text: "H" },
      { kind: "ul", items: ["a\nmore", "b"] },
      { kind: "ol", items: ["x", "y"] },
      { kind: "p", text: "*not a list*" },
    ]);
  });

  it("shows text as text and leaves hidden and empty sections out", () => {
    const html = bookHtml(page({ title: "<b>", sections: [own("**Bold** <script>alert(1)</script>"), { ...own("secret", "b"), hidden: true }, own(" ", "c")] }));
    const doc = new DOMParser().parseFromString(html, "text/html");
    expect(doc.querySelector("h1")?.textContent).toBe("<b>");
    expect(doc.querySelectorAll("section")).toHaveLength(1);
    expect(doc.querySelector("section strong")?.textContent).toBe("Bold");
    expect(doc.querySelector("script")).toBeNull();
    expect(html).not.toContain("secret");
  });

  it("is also saved as text", () => {
    expect(bookMarkdown("T", "Hi", [own("x"), own("", "b")])).toBe("# T\n\nHi\n\n## A\n\nx\n");
  });

  it("numbers the parts of a card in reading order", () => {
    const { snap } = d();
    const card = demoCards().find((c) => c.name === "Ember Scout")!;
    const parts = cardParts(templateForCard(card, snap)!.data, card, snap);
    const labels = parts.map((p) => p.label);
    expect(labels.indexOf("Name")).toBeLessThan(labels.indexOf("Rules text"));
    expect(labels).toContain("Attack");
    expect(labels).not.toContain("Inner panel");
    expect(parts.every((p) => p.x > 0 && p.x < 1 && p.y > 0 && p.y < 1)).toBe(true);
  });
});

it("explains the board and the combat system", () => {
  const x = d((s) => {
    const health = s.resources.find((r) => r.name === "Health")!.id;
    s.rules.board = { layout: "lanes", zone: "field", columns: 3, rows: 1, names: ["Forest"], placement: { kind: "nextToOwn" } };
    s.rules.combat = { ...s.rules.combat!, system: { phase: "main", attack: "attack", health: "health", resource: health, taps: true, fightBack: true, maxBlockers: 2, reach: { kind: "lane" } } };
  });
  const board = generatePart("board", x);
  expect(board).toContain("stand in 3 lanes. Each player has 1 space of their own in every lane");
  expect(board).toContain("The lanes are Forest, lane 2 and lane 3.");
  const combat = generatePart("combat", x);
  expect(combat).toContain("1. Pick any number of your cards and what each of them attacks: your opponent or an enemy card. An attacking card becomes tapped.");
  expect(combat).toContain("at most 2 cards can block the same attacker");
  expect(combat).toContain("A card can only attack in its own lane.");
  expect(combat).not.toMatch(/undefined|\(missing\)/);
  x.snap.rules.board = { layout: "grid", zone: "field", columns: 4, rows: 5, placement: { kind: "ownRows", rows: 1 } };
  expect(generatePart("board", x)).toContain("a grid of 4 columns and 5 rows");
});

it("explains teams and secret phases", () => {
  const x = d((s) => {
    const health = s.resources.find((r) => r.name === "Health")!.id;
    s.rules.players = 4;
    s.rules.teams = { seats: [0, 1, 0, 1], names: ["Red"], shared: [health], turns: "together" };
    s.rules.phases[1] = { ...s.rules.phases[1], secret: { cards: 2 } };
  });
  const teams = generatePart("teams", x);
  expect(teams).toContain("**Red:** players 1 and 3");
  expect(teams).toContain("**Team 2:** players 2 and 4");
  expect(teams).toContain("one amount of Health");
  expect(generatePart("turn", x)).toContain("Everyone secretly places up to 2 cards from their hand face down.");
});
