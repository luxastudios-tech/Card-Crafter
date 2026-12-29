// Navigation registry. The sidebar shows these items under their group's
// heading, in this order; adding a section means one entry here and a route
// in App.tsx.

import type { IconName } from "./components/icons";

export type NavGroup = "start" | "front" | "design" | "play" | "share" | "end";

export interface NavItem {
  id: string;
  label: string;
  path: string;
  /** Needs an open project to be useful. */
  requiresProject?: boolean;
  /** False for sections planned in later phases (shown disabled, never as empty screens). */
  available: boolean;
  phase?: number;
  /** The item it belongs to; it stands under it, set in. */
  under?: string;
  /** Which sidebar section the item sits in. */
  group: NavGroup;
  /** Icon shown before the label (components/icons.tsx). */
  icon: IconName;
}

/** Sidebar sections, in order. "start" and "end" have no heading. */
export const NAV_GROUPS: { id: NavGroup; label: string | null }[] = [
  { id: "start", label: null },
  { id: "front", label: "Front end" },
  { id: "design", label: "Design" },
  { id: "play", label: "Play and test" },
  { id: "share", label: "Share" },
  { id: "end", label: null },
];

export const NAV_ITEMS: NavItem[] = [
  { id: "home", label: "Home", path: "/", available: true, group: "start", icon: "home" },
  { id: "dashboard", label: "Dashboard", path: "/dashboard", available: true, requiresProject: true, group: "start", icon: "gauge" },
  { id: "projects", label: "Projects", path: "/projects", available: true, group: "start", icon: "folder" },
  { id: "project", label: "Current project", path: "/project", available: true, requiresProject: true, group: "start", icon: "overview" },
  { id: "frontend", label: "Front End", path: "/front-end", available: true, requiresProject: true, group: "front", icon: "monitor" },
  { id: "events", label: "Events", path: "/events", available: true, requiresProject: true, group: "front", icon: "calendar" },
  { id: "popups", label: "Pop-ups", path: "/popups", available: true, requiresProject: true, group: "front", under: "events", icon: "message" },
  { id: "shop", label: "Shop", path: "/shop", available: true, requiresProject: true, group: "front", icon: "shop" },
  { id: "rewards", label: "Rewards", path: "/rewards", available: true, requiresProject: true, group: "front", icon: "gift" },
  { id: "campaigns", label: "Campaigns", path: "/campaigns", available: true, requiresProject: true, group: "front", icon: "map" },
  { id: "themes", label: "Themes", path: "/themes", available: true, requiresProject: true, group: "front", icon: "palette" },
  { id: "setup", label: "Game setup", path: "/setup", available: true, requiresProject: true, group: "design", icon: "sliders" },
  { id: "cards", label: "Cards", path: "/cards", available: true, requiresProject: true, group: "design", icon: "cards" },
  { id: "set-plan", label: "Set planner", path: "/set-plan", available: true, requiresProject: true, group: "design", icon: "checklist" },
  { id: "templates", label: "Templates", path: "/templates", available: true, requiresProject: true, group: "design", icon: "layout" },
  { id: "design-check", label: "Design checker", path: "/design-check", available: true, requiresProject: true, group: "design", under: "templates", icon: "checklist" },
  { id: "effects", label: "Effects", path: "/effects", available: true, requiresProject: true, group: "design", icon: "sparkle" },
  { id: "packs", label: "Card packs", path: "/packs", available: true, requiresProject: true, group: "design", icon: "package" },
  { id: "decks", label: "Deck Builder", path: "/decks", available: true, requiresProject: true, group: "play", icon: "layers" },
  { id: "bench", label: "Test bench", path: "/bench", available: true, requiresProject: true, group: "play", icon: "flask" },
  { id: "scenarios", label: "Scenarios", path: "/scenarios", available: true, requiresProject: true, group: "play", icon: "board" },
  { id: "card-tests", label: "Card tests", path: "/card-tests", available: true, requiresProject: true, group: "play", icon: "checklist" },
  { id: "pack-test", label: "Pack test", path: "/pack-test", available: true, requiresProject: true, group: "play", icon: "gift" },
  { id: "limited-test", label: "Sealed & draft test", path: "/limited-test", available: true, requiresProject: true, group: "play", icon: "shuffle" },
  { id: "opponents", label: "AI Opponents", path: "/opponents", available: true, requiresProject: true, group: "play", icon: "cpu" },
  { id: "reports", label: "Tester reports", path: "/reports", available: true, requiresProject: true, group: "play", icon: "message" },
  { id: "game", label: "Game Studio", path: "/game", available: true, requiresProject: true, group: "play", icon: "play" },
  { id: "rulebook", label: "Rulebook", path: "/rulebook", available: true, requiresProject: true, group: "share", icon: "book" },
  { id: "addons", label: "Addons", path: "/addons", available: true, requiresProject: true, group: "share", icon: "puzzle" },
  { id: "publish", label: "Publish", path: "/publish", available: true, requiresProject: true, group: "share", icon: "send" },
  { id: "player-terms", label: "Player terms", path: "/player-terms", available: true, requiresProject: true, group: "share", under: "publish", icon: "checklist" },
  { id: "sales", label: "Sales", path: "/sales", available: true, requiresProject: true, group: "share", under: "publish", icon: "shop" },
  { id: "live-updates", label: "Live updates", path: "/live-updates", available: true, requiresProject: true, group: "share", under: "publish", icon: "signal" },
  { id: "settings", label: "Settings", path: "/settings", available: true, group: "end", icon: "settings" },
];
