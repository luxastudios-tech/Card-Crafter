// Builds a SetupSnapshot from the real demo content shipped with the core,
// so UI tests break if the Rust and TypeScript models drift apart.
import demo from "../../../crates/cardforge-core/demo/demo.json";
import type { Card, GameRules, SetupItem, SetupKind, SetupSnapshot, TemplateData } from "../api/types";
import { normalizeTemplate } from "../templates/model";

export function demoSnapshot(): SetupSnapshot {
  const of = (kind: SetupKind) =>
    demo.items
      .filter((i) => i.kind === kind)
      .map((i, n): SetupItem => ({
        ...i,
        data: kind === "template" ? normalizeTemplate(i.data as Partial<TemplateData>) : i.data,
        kind,
        sortOrder: n,
        isDemo: true,
        createdAt: "2026-12-06T00:00:00Z",
        updatedAt: "2026-12-06T00:00:00Z",
      }));
  return JSON.parse(
    JSON.stringify({
      cardTypes: of("cardType"),
      elements: of("element"),
      resources: of("resource"),
      keywords: of("keyword"),
      requirements: of("requirement"),
      rarities: of("rarity"),
      templates: of("template"),
      visualEffects: of("visualEffect"),
      aiOpponents: of("aiOpponent"),
      cardSets: of("cardSet"),
      scenarios: of("scenario"),
      templateInfo: of("template").map((t) => ({ id: t.id, latestVersion: 1, hasDraftChanges: false, cardCount: 0, outdatedCount: 0 })),
      templateVersions: of("template").map((t) => ({ templateId: t.id, version: 1, data: t.data, note: "", createdAt: "2026-12-06T00:00:00Z" })),
      rules: demo.rules as GameRules,
      rulesConfigured: true,
      cardCount: demo.cards.length,
      trashCount: 0,
      icons: [],
      problems: [],
      demoResources: of("resource").map((r) => ({ id: r.id, name: r.name, data: r.data })),
    }),
  );
}

export function demoCards(): Card[] {
  return demo.cards.map((c) => ({ ...c, isDemo: true, parked: {}, deletedAt: null, templateId: null, templateVersion: 1, layout: {}, createdAt: "2026-12-06T00:00:00Z", updatedAt: "2026-12-06T00:00:00Z" }));
}
