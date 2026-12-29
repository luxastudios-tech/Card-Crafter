// Ready-made front ends: a layout (which screens, with what on them) and a
// look (colors, buttons, what moves behind). Any layout goes with any look.
import type { Block, FrontEnd, FrontTheme, GameRules, Screen } from "../api/types";
import { FRONT_PRESETS, actionsOf, mainMenu, presetFrontEnd, type FrontPresetId } from "./model";
import type { Transition } from "./motionTypes";

export type LayoutId = FrontPresetId | "adventure" | "showcase";
export const LAYOUTS: { id: LayoutId; name: string; description: string }[] = [
  ...FRONT_PRESETS,
  { id: "adventure", name: "Adventure", description: "A living landscape with one big button to begin, and the rest along the bottom." },
  { id: "showcase", name: "Showcase", description: "Your cards large on one side, the menu on a panel on the other." },
];

export interface Look {
  id: string;
  name: string;
  /** Shown as dots. */
  colors: [string, string, string];
  theme: Pick<FrontTheme, "backgroundColor" | "textColor" | "accentColor" | "panelColor" | "panelBorderColor" | "button" | "backdrop">;
  transition: Transition;
}

/** A color part of the way from one to another; front ends save plain #rrggbb colors only. */
const mix = (a: string, b: string, by: number) => `#${[1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - by) + parseInt(b.slice(i, i + 2), 16) * by).toString(16).padStart(2, "0")).join("")}`;

const look = (id: string, name: string, bg: string, text: string, accent: string, panel: string, button: NonNullable<FrontTheme["button"]>, backdrop: FrontTheme["backdrop"], transition: Transition["kind"] = "fade"): Look => ({
  id,
  name,
  colors: [bg, button.color ?? panel, accent],
  theme: { backgroundColor: bg, textColor: text, accentColor: accent, panelColor: panel, panelBorderColor: mix(panel, accent, 1 / 3), button: { hoverMotion: "grow", pressMotion: "shrink", ...button }, ...(backdrop ? { backdrop } : {}) },
  transition: { kind: transition, ms: 350 },
});

export const LOOKS: Look[] = [
  look("midnight", "Midnight", "#10142a", "#eef1ff", "#f0b429", "#1a2142", { color: "#26305e", textColor: "#ffffff", borderColor: "#f0b429", hoverColor: "#384691", radius: 1.2 }, { seconds: 60, particles: { kind: "stars", count: 70 } }),
  look("ember", "Ember", "#1c0f0c", "#ffeede", "#ff8a3d", "#33190f", { color: "#6b2413", textColor: "#ffeede", borderColor: "#ff8a3d", hoverColor: "#95341a", radius: 0.6 }, { seconds: 40, particles: { kind: "embers", count: 40 } }, "zoom"),
  look("grove", "Grove", "#16291c", "#f2f7e6", "#b6d94c", "#1f3b28", { color: "#2f5c38", textColor: "#f8ffe9", borderColor: "#b6d94c", hoverColor: "#417c4d", radius: 3 }, { seconds: 40, particles: { kind: "leaves", count: 20 } }, "slide"),
  look("frost", "Frost", "#dcebf5", "#17324a", "#1f7fc4", "#ffffff", { color: "#ffffff", textColor: "#17324a", borderColor: "#7fb8de", hoverColor: "#cfe6f6", radius: 4 }, { seconds: 40, particles: { kind: "snow", count: 60 } }, "slideUp"),
  look("parchment", "Parchment", "#efe3c8", "#3b2a17", "#a33b20", "#fbf4e2", { color: "#7a4a24", textColor: "#fff6e2", borderColor: "#4d2c12", hoverColor: "#955d30", radius: 0.4 }, undefined, "wipe"),
  look("tide", "Tide", "#07303c", "#e4fbff", "#35d6c3", "#0c4453", { color: "#0f6675", textColor: "#ffffff", borderColor: "#35d6c3", hoverColor: "#16879a", radius: 5 }, { seconds: 40, particles: { kind: "bubbles", count: 30 } }, "slide"),
  look("arcane", "Arcane", "#1d1033", "#f6ecff", "#d77bff", "#2d1a4d", { color: "#4c2a85", textColor: "#ffffff", borderColor: "#d77bff", hoverColor: "#6a3cb5", radius: 2 }, { seconds: 40, particles: { kind: "fireflies", count: 34 } }, "zoom"),
  look("clean", "Clean", "#f6f7f9", "#1c2430", "#3457d5", "#ffffff", { color: "#3457d5", textColor: "#ffffff", borderColor: "#3457d5", hoverColor: "#4c6ef5", radius: 1.6 }, undefined),
];

/** Put a look on a front end; pictures, fonts and the logo stay as they are. */
export function withLook(front: FrontEnd, l: Look | undefined): FrontEnd {
  if (!l) return front;
  const { backdrop: _gone, ...kept } = front.theme ?? {};
  return { ...front, theme: { ...kept, ...structuredClone(l.theme) }, transition: l.transition };
}

/** A complete front end from a layout. Other screens and options stay. */
export function fromTemplate(id: LayoutId, keep: FrontEnd, rules: GameRules, cards: string[]): FrontEnd {
  if (id !== "adventure" && id !== "showcase") return presetFrontEnd(id, keep, rules, cards);
  const base = presetFrontEnd("arcade", keep, rules, cards);
  const items = mainMenu(rules);
  const isBig = (t: string) => t === "campaign" || t === "screen";
  const big = items.find((i) => i.action.type === "campaign") ?? items[0];
  const second = items.find((i) => i !== big && isBig(i.action.type));
  const rest = items.filter((i) => i !== big && i !== second);
  const title: Block = { id: "title1", name: "Game title", kind: "title", box: { x: 20, y: 6, w: 60, h: 26 } };
  const badge: Block = { id: "profile1", name: "Player badge", kind: "profile", box: { x: 74, y: 3, w: 24, h: 10 } };
  const home: Screen =
    id === "adventure"
      ? {
          id: "home",
          name: "Home",
          blocks: [
            { id: "trees", name: "Trees", kind: "scenery", scene: "trees", box: { x: 0, y: 34, w: 100, h: 58 }, opacity: 0.55 },
            { id: "grass", name: "Swaying grass", kind: "scenery", scene: "grass", box: { x: 0, y: 74, w: 100, h: 26 } },
            title,
            { id: "big", name: big.label, kind: "button", label: big.label, action: big.action, box: { x: 34, y: 42, w: 32, h: 14 }, style: { textSize: 5.5 }, motion: { loop: "pulse", loopSeconds: 3, loopAmount: 40 } },
            ...(second ? [{ id: "second", name: second.label, kind: "button", label: second.label, action: second.action, box: { x: 38, y: 59, w: 24, h: 9 } } as Block] : []),
            { id: "menu1", name: "Main menu", kind: "menu", items: rest, direction: "horizontal", gap: 1, box: { x: 4, y: 87, w: 92, h: 9 }, style: { textSize: 2.6 } },
            badge,
          ],
        }
      : {
          id: "home",
          name: "Home",
          blocks: [
            { id: "cards1", name: "Card showcase", kind: "cards", cardIds: cards.slice(0, 3), fan: true, box: { x: 43, y: 24, w: 52, h: 54 }, motion: { loop: "float", loopSeconds: 6, loopAmount: 40 } },
            { id: "panel", name: "Panel", kind: "shape", shape: "rectangle", fill: "#000000", opacity: 0.35, radius: 0, box: { x: 0, y: 0, w: 38, h: 100 } },
            { ...title, box: { x: 3, y: 5, w: 32, h: 22 } },
            { id: "menu1", name: "Main menu", kind: "menu", items, gap: 1.2, box: { x: 6, y: 31, w: 26, h: 62 }, motion: { enter: "fromLeft", enterMs: 450 } },
            badge,
          ],
        };
  return { ...base, screens: base.screens!.map((s) => (s.id === "home" ? home : s)) };
}

/** Screens a template would replace, so the creator is told. */
export const replaces = (front: FrontEnd) => (front.screens ?? []).filter((s) => s.id === "home" || s.id === "play").map((s) => s.name);

/** Parts of the game no button leads to yet. */
export function unreachable(front: FrontEnd, rules: GameRules): { label: string; action: ReturnType<typeof mainMenu>[number]["action"] }[] {
  // The ready-drawn screens lead everywhere by themselves.
  if (front.hub?.enabled) return [];
  const there = actionsOf(front);
  return mainMenu(rules).filter((i) => ["packs", "campaign", "run", "tournaments", "shop", "limited", "events", "gifts", "tracks", "unlocks"].includes(i.action.type) && !there.some((a) => a.type === i.action.type));
}
