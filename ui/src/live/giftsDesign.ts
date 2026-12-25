// The creator's own daily gifts page (`rules.frontEnd.gifts`): designs to
// start from, and which one players see. No React here, so it is easy to test.
import type { Block, FrontAction, FrontEnd, GameRules, Screen } from "../api/types";
import { SCREEN_PRESETS, presetBackground, type ScreenPreset } from "../campaigns/model";
import { GIFT_LABELS } from "../frontend/model";
import type { GiftPart } from "./types";

/** The page players see instead of Homebrew's own, if the creator designed one. */
export const ownGifts = (rules: GameRules): Screen | undefined => (rules.frontEnd?.enabled ? rules.frontEnd.gifts : undefined);

export type GiftLook = "realms" | ScreenPreset;
export const GIFT_LOOKS: { id: GiftLook; name: string }[] = [{ id: "realms", name: "Realms (morning)" }, ...SCREEN_PRESETS.map((p) => (p.id === "plain" ? { id: p.id, name: "Your theme's colors" } : p))];

type Part = Extract<Block, { kind: "gifts" }>;
const part = (p: GiftPart, y: number, h: number, x: number, more: Partial<Part> = {}): Part => ({ id: p, name: GIFT_LABELS[p], kind: "gifts", part: p, box: { x, y, w: 100 - 2 * x, h }, ...more });

/** A whole page that works as it is, with room for this many days. */
export function giftsDesign(look: GiftLook, front: FrontEnd, rules: GameRules): Screen {
  const login = rules.live?.login;
  const few = (login?.days?.length ?? 7) <= 7;
  const days = few ? { y: 31, h: 34 } : { y: 24, h: 46 };
  const realms = look === "realms";
  const back = realms ? { scene: "morning" } : presetBackground(look);
  const blocks: Block[] = [...((back as Partial<Screen>).blocks ?? [])];
  if (realms) blocks.push({ id: "panel", name: "Panel", kind: "shape", fill: "#0b1722", border: "#c99849", radius: 2, opacity: 0.9, box: { x: 4, y: days.y - 4, w: 92, h: days.h + 8 } });
  else if (look !== "plain") blocks.push({ id: "shade", name: "Shade", kind: "shape", fill: "#0b0f1c", opacity: 0.35, box: { x: 0, y: 0, w: 100, h: 100 } });
  blocks.push(
    part("name", 4, 11, 15, realms ? { color: "#fff8ea" } : {}),
    { id: "text", name: "Text", kind: "text", text: login?.inARow ? "A gift for every day you play. Missing a day starts again from the first." : "A gift for every day you play.", size: 3, ...(realms ? { color: "#fff8ea" } : {}), box: { x: 15, y: 14.5, w: 70, h: 5 } },
    part("days", days.y, days.h, 6, realms ? { color: "#fff3da", days: { fill: "#101f2c", border: "#46596a", readyFill: "#5a3a12", readyBorder: "#ffcf7d" } } : {}),
    part("note", 75.5, 7, 10, realms ? { color: "#fff8ea" } : {}),
    part("take", 84.5, 11, 35, realms ? { style: { color: "#d9531c", hoverColor: "#f06a2a", textColor: "#fffaf0", borderColor: "#ffcf7d" } } : {}),
  );
  return { id: "gifts", name: "Daily gifts", ...back, ...(front.menu?.onBuiltIn && !front.hub?.enabled ? { showMenu: true } : {}), blocks };
}

/** Players could not take a gift on it. */
export const lacksTake = (s: Screen) => !(s.blocks ?? []).some((b) => b.kind === "gifts" && b.part === "take" && !b.hidden);

/** A design without the buttons that do nothing where it is shown, such as over the table. */
export function onlyUseful(s: Screen, works: (a: FrontAction) => boolean): Screen {
  const { showMenu: _m, ...rest } = s;
  return {
    ...rest,
    blocks: (s.blocks ?? []).flatMap((b): Block[] => {
      if (b.kind === "button") return works(b.action) ? [b] : [];
      if (b.kind !== "menu") return b.kind === "profile" || b.kind === "collection" ? [] : [b];
      const items = b.items.filter((i) => works(i.action));
      return items.length ? [{ ...b, items }] : [];
    }),
  };
}
