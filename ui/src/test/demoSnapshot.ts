// Builds a SetupSnapshot from the real demo content shipped with the core,
// so UI tests break if the Rust and TypeScript models drift apart.
import demo from "../../../crates/cardforge-core/demo/demo.json";
import type { Card, GameRules, SetupItem, SetupKind, SetupSnapshot } from "../api/types";

export function demoSnapshot(): SetupSnapshot {
  const of = (kind: SetupKind) =>
    demo.items
      .filter((i) => i.kind === kind)
      .map((i, n): SetupItem => ({ ...i, kind, sortOrder: n, isDemo: true, createdAt: "2026-12-06T00:00:00Z", updatedAt: "2026-12-06T00:00:00Z" }));
  return JSON.parse(
    JSON.stringify({
      cardTypes: of("cardType"),
      elements: of("element"),
      resources: of("resource"),
      keywords: of("keyword"),
      requirements: of("requirement"),
      rarities: of("rarity"),
      rules: demo.rules as GameRules,
      rulesConfigured: true,
      cardCount: demo.cards.length,
      trashCount: 0,
      problems: [],
    }),
  );
}

export function demoCards(): Card[] {
  return demo.cards.map((c) => ({ ...c, isDemo: true, parked: {}, deletedAt: null, createdAt: "2026-12-06T00:00:00Z", updatedAt: "2026-12-06T00:00:00Z" }));
}
