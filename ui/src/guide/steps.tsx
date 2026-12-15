// The getting started guide's steps: a tiny two-player game, built in the
// order the rest of CardForge expects (setup, then cards, then decks, then
// a test match).
//
// The guide is deliberately loosely coupled to the screens it points at. A
// step only knows a route to open and how to tell, from data the core already
// returns, whether the user has done it. It never reaches into a screen's
// state, so screens can change without breaking it; at worst a step's wording
// goes stale.

import type { ReactNode } from "react";
import type { Card, Deck, SetupSnapshot } from "../api/types";

/** What the guide knows about the open project, for ticking steps off. */
export interface GuideFacts {
  projectOpen: boolean;
  /** Null until loaded, or when no project is open. */
  setup: SetupSnapshot | null;
  cards: Card[] | null;
  decks: Deck[] | null;
}

export interface StepCheck {
  done: boolean;
  /** A short progress note, such as "3 of 5 cards". */
  note?: string;
}

export interface GuideStep {
  id: string;
  title: string;
  body: ReactNode;
  /** Where "Take me there" goes. */
  path: string;
  pathLabel: string;
  /** Null for steps the guide cannot check (the user just moves on). */
  check: ((facts: GuideFacts) => StepCheck) | null;
}

/** How many cards the "make a few cards" step asks for. */
export const GUIDE_CARD_GOAL = 5;
/** How many decks the "build two decks" step asks for. */
export const GUIDE_DECK_GOAL = 2;

const own = <T extends { isDemo: boolean }>(items: T[] | undefined | null) => (items ?? []).filter((i) => !i.isDemo);

export const GUIDE_STEPS: GuideStep[] = [
  {
    id: "project",
    title: "Make a project",
    body: (
      <>
        <p>
          Each game lives in its own project. Click <strong>New project</strong>, give it a name such as <em>Tiny Duel</em>, and leave{" "}
          <strong>Include demo content</strong> unticked so you start from nothing.
        </p>
        <p className="muted small">Already have a project open? That works too.</p>
      </>
    ),
    path: "/projects?new=1",
    pathLabel: "Open Projects",
    check: (f) => ({ done: f.projectOpen }),
  },
  {
    id: "resource",
    title: "Add a resource",
    body: (
      <>
        <p>
          Resources are the numbers each player has. In <strong>Game setup</strong>, open the <strong>Resources</strong> tab, click{" "}
          <strong>New</strong> and make <em>Health</em> starting at 20. Your game will be won by bringing the other player to 0.
        </p>
        <p className="muted small">Want cards to cost something? Add a second resource such as Energy that grows by 1 each turn.</p>
      </>
    ),
    path: "/setup",
    pathLabel: "Open Game setup",
    check: (f) => ({ done: own(f.setup?.resources).length > 0 }),
  },
  {
    id: "card-type",
    title: "Make a card type",
    body: (
      <>
        <p>
          A card type decides which fields its cards have. On the <strong>Card types</strong> tab, click <strong>New</strong> and make a{" "}
          <em>Unit</em>. Use <strong>Add field</strong> for <em>Attack</em> and <em>Health</em> (numbers) and <em>Rules text</em> (long text).
        </p>
        <p className="muted small">Keep field keys short, such as attack and health. Templates and abilities find values by key.</p>
      </>
    ),
    path: "/setup",
    pathLabel: "Open Game setup",
    check: (f) => ({ done: own(f.setup?.cardTypes).length > 0 }),
  },
  {
    id: "rules",
    title: "Set the rules",
    body: (
      <>
        <p>
          On the <strong>Rules</strong> tab, click a section to open it and look through zones, turn phases and drawing. The defaults are a fine start. Open{" "}
          <strong>How the game is won</strong>, add "Health at or below 0 loses", then click <strong>Save rules</strong>.
        </p>
      </>
    ),
    path: "/setup",
    pathLabel: "Open Game setup",
    check: (f) => ({ done: !!f.setup?.rulesConfigured }),
  },
  {
    id: "template",
    title: "Give your cards a look",
    body: (
      <>
        <p>
          In <strong>Templates</strong>, click <strong>New template</strong> and choose a layout for your Unit from a frame style. Then, back on the
          card type in Game setup, set it as the <strong>Default template</strong>.
        </p>
        <p className="muted small">You can skip this for now. Cards still show their values without a template.</p>
      </>
    ),
    path: "/templates",
    pathLabel: "Open Templates",
    check: (f) => ({ done: own(f.setup?.templates).length > 0 }),
  },
  {
    id: "cards",
    title: "Make a few cards",
    body: (
      <>
        <p>
          In <strong>Cards</strong>, click <strong>New card</strong> and fill in a name, Attack and Health. Make {GUIDE_CARD_GOAL} or so; small
          differences are enough to test with. <strong>Duplicate</strong> in the library is a quick way to make variations.
        </p>
        <p className="muted small">Abilities can wait. Plain cards are enough to try your rules.</p>
      </>
    ),
    path: "/cards",
    pathLabel: "Open Cards",
    check: (f) => {
      const n = own(f.cards?.filter((c) => !c.deletedAt)).length;
      return { done: n >= GUIDE_CARD_GOAL, note: f.cards ? `${Math.min(n, GUIDE_CARD_GOAL)} of ${GUIDE_CARD_GOAL} cards` : undefined };
    },
  },
  {
    id: "decks",
    title: "Build two decks",
    body: (
      <>
        <p>
          In the <strong>Deck Builder</strong>, click <strong>New deck</strong>, add cards with <strong>+</strong> and click <strong>Save deck</strong>.
          Make a second one so each player has a deck.
        </p>
        <p className="muted small">A tiny deck may break the deck size rule. That is fine for testing.</p>
      </>
    ),
    path: "/decks",
    pathLabel: "Open Deck Builder",
    check: (f) => {
      const n = own(f.decks).length;
      return { done: n >= GUIDE_DECK_GOAL, note: f.decks ? `${Math.min(n, GUIDE_DECK_GOAL)} of ${GUIDE_DECK_GOAL} decks` : undefined };
    },
  },
  {
    id: "play",
    title: "Play both sides",
    body: (
      <>
        <p>
          On the <strong>Test bench</strong>, pick a deck for each player, tick <strong>Allow decks that break the rules (testing)</strong> if a deck
          is small, and click <strong>Start match</strong>. Play a card, use <strong>Switch side</strong> to act for the other player, and watch the
          log.
        </p>
        <p className="muted small">
          That is a whole game loop. From here, add elements, keywords and abilities in Game setup and Cards, and test again.
        </p>
      </>
    ),
    path: "/bench",
    pathLabel: "Open Test bench",
    check: null,
  },
];
