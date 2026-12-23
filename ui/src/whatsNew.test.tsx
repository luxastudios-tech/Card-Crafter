import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Ability } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { WhatsNewDialog, WhatsNewView, abilityChanges } from "./progression/WhatsNew";
import type { VersionChanges } from "./progression/types";

const snap = demoSnapshot();
const cards = demoCards();
const map = new Map(cards.map((c) => [c.id, c]));
const [a, b, c] = cards;
const ability = (id: string, text: string) => ({ id, text }) as unknown as Ability;
const version = (more: Partial<VersionChanges> = {}): VersionChanges => ({
  version: "1.1.0",
  from: "1.0.0",
  at: "2026-12-22T10:00:00Z",
  notes: [{ version: "1.1.0", at: "", text: "Foxes everywhere." }],
  cards: {
    added: [a.id],
    changed: [
      {
        card: b.id,
        changes: [
          { label: "Attack", before: "2", after: "5" },
          { label: "Mana", before: "", after: "1" },
          { label: "Artwork", before: "", after: "" },
          { label: "Abilities", before: "", after: "", abilitiesBefore: [ability("x", "Draw a card."), ability("y", "Same.")], abilitiesAfter: [ability("x", "Draw two cards."), ability("y", "Same.")] },
        ],
      },
    ],
    removed: ["Old Oak", "Bog"],
  },
  ...more,
});

describe("what's new", () => {
  it("shows new, changed and removed cards with what changed", () => {
    render(<WhatsNewView versions={[version(), version({ version: "1.0.1", at: "2026-12-01T10:00:00Z", notes: [], cards: { added: [c.id] } })]} snap={snap} cards={map} />);
    expect(screen.getByText("Foxes everywhere.")).toBeInTheDocument();
    const added = screen.getAllByRole("region", { name: "New cards" })[0];
    expect(within(added).getByRole("listitem", { name: a.name })).toBeInTheDocument();
    const lines = within(screen.getByRole("listitem", { name: b.name })).getAllByRole("listitem").map((x) => x.textContent!.replace(/\s+/g, " "));
    expect(lines).toEqual(["Attack: 2 → is now 5", "Mana: nothing → is now 1", "Artwork: changed", "Abilities: Draw a card. → is now Draw two cards."]);
    expect(screen.getByRole("region", { name: "Removed cards" })).toHaveTextContent("Old Oak, Bog");
    expect([...document.querySelectorAll("details")].map((d) => d.open)).toEqual([true, false]);
  });

  it("puts gained, lost and changed abilities into words", () => {
    const f = { label: "Abilities", before: "", after: "" };
    expect(abilityChanges({ ...f, abilitiesAfter: [ability("x", "New.")] }, snap)).toEqual([{ before: "", after: "New." }]);
    expect(abilityChanges({ ...f, abilitiesBefore: [ability("x", "Gone.")] }, snap)).toEqual([{ before: "Gone.", after: "" }]);
  });

  it("names the versions when a player skipped some, and shows long lists on request", async () => {
    const user = userEvent.setup();
    const close = vi.fn();
    const many = cards.slice(0, 30).map((x) => x.id);
    render(<WhatsNewDialog gameName="Five Realms" v={version({ notes: [{ version: "1.1.0", at: "", text: "B" }, { version: "1.0.5", at: "", text: "A" }], cards: { added: many } })} snap={snap} cards={map} onClose={close} />);
    const d = screen.getByRole("dialog", { name: "What's new in Five Realms 1.1.0" });
    expect(d).toHaveTextContent("Version 1.0.5");
    if (many.length > 24) {
      expect(within(d).getAllByRole("listitem")).toHaveLength(24);
      await user.click(within(d).getByRole("button", { name: `Show all ${many.length}` }));
    }
    expect(within(d).getAllByRole("listitem")).toHaveLength(many.length);
    await user.click(within(d).getByRole("button", { name: "Continue" }));
    expect(close).toHaveBeenCalled();
  });
});
