// A few library entries as the core sends them (see effects/library.rs).
import type { LibraryEffect } from "../api/types";

const builtin = (e: Omit<LibraryEffect, "version" | "source" | "kind"> & Partial<LibraryEffect>): LibraryEffect => ({ version: "1.0.0", source: "builtin", kind: "action", ...e });

export const effectLibrary: LibraryEffect[] = [
  builtin({
    id: "cardforge.modify-pool",
    name: "Change an element pool",
    description: "Adds to, subtracts from or sets an element pool of target players.",
    targets: "players",
    modifier: false,
    params: [
      { key: "element", label: "Element", kind: "element", required: true },
      { key: "amount", label: "Amount", kind: "integer", required: true },
      { key: "mode", label: "How", kind: "choice", required: false, default: "add", options: ["add", "subtract", "set"] },
    ],
  }),
  builtin({
    id: "cardforge.damage",
    name: "Deal damage",
    description: "Lowers a number field of target cards, or a resource of target players.",
    targets: "cardsOrPlayers",
    modifier: false,
    params: [
      { key: "amount", label: "Amount", kind: "integer", required: true, min: 0 },
      { key: "field", label: "Card field", kind: "field", required: false },
      { key: "resource", label: "Player resource", kind: "resource", required: false },
    ],
  }),
  builtin({
    id: "cardforge.heal",
    name: "Heal",
    description: "Raises a number field or resource.",
    targets: "cardsOrPlayers",
    modifier: false,
    params: [
      { key: "amount", label: "Amount", kind: "integer", required: true, min: 0 },
      { key: "field", label: "Card field", kind: "field", required: false },
      { key: "resource", label: "Player resource", kind: "resource", required: false },
      { key: "cap", label: "Not above the printed value", kind: "boolean", required: false, default: true },
    ],
  }),
  builtin({
    id: "cardforge.modify-value",
    name: "Modify a value",
    description: "Adds to a number field for a duration.",
    targets: "cards",
    modifier: true,
    params: [
      { key: "field", label: "Field", kind: "field", required: true },
      { key: "amount", label: "Amount", kind: "integer", required: true },
      { key: "duration", label: "Duration", kind: "duration", required: false, default: { type: "permanent" } },
    ],
  }),
  builtin({ id: "cardforge.draw", name: "Draw cards", description: "Target players draw cards.", targets: "players", modifier: false, params: [{ key: "count", label: "Cards", kind: "integer", required: false, default: 1, min: 0 }] }),
  {
    id: "pixxel.even-turn",
    name: "Even turns",
    description: "Only on even turns.",
    version: "1.0.0",
    source: "custom",
    kind: "condition",
    targets: "none",
    modifier: false,
    params: [{ key: "offset", label: "Offset", kind: "integer", required: false, default: 0 }],
  },
  {
    id: "pixxel.exile-payment",
    name: "Exile from discard",
    description: "Pays element costs by exiling cards of that element from the discard pile.",
    version: "1.0.0",
    source: "custom",
    kind: "payment",
    targets: "none",
    modifier: false,
    params: [{ key: "zone", label: "From zone", kind: "zone", required: true }],
  },
];
