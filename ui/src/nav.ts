// Navigation registry. Later phases add their sections here by flipping
// `available` and adding a route in App.tsx; the shell needs no other change.

export interface NavItem {
  id: string;
  label: string;
  path: string;
  /** Needs an open project to be useful. */
  requiresProject?: boolean;
  /** False for sections planned in later phases (shown disabled, never as empty screens). */
  available: boolean;
  phase?: number;
}

export const NAV_ITEMS: NavItem[] = [
  { id: "home", label: "Home", path: "/", available: true },
  { id: "projects", label: "Projects", path: "/projects", available: true },
  { id: "project", label: "Current project", path: "/project", available: true, requiresProject: true },
  { id: "setup", label: "Game setup", path: "/setup", available: true, requiresProject: true },
  { id: "cards", label: "Cards", path: "/cards", available: true, requiresProject: true },
  { id: "templates", label: "Templates", path: "/templates", available: true, requiresProject: true },
  { id: "effects", label: "Effects", path: "/effects", available: true, requiresProject: true },
  { id: "packs", label: "Card packs", path: "/packs", available: true, requiresProject: true },
  { id: "decks", label: "Deck Builder", path: "/decks", available: true, requiresProject: true },
  { id: "opponents", label: "AI Opponents", path: "/opponents", available: true, requiresProject: true },
  { id: "addons", label: "Addons", path: "/addons", available: true, requiresProject: true },
  { id: "bench", label: "Test bench", path: "/bench", available: true, requiresProject: true },
  { id: "pack-test", label: "Pack test", path: "/pack-test", available: true, requiresProject: true },
  { id: "limited-test", label: "Sealed & draft test", path: "/limited-test", available: true, requiresProject: true },
  { id: "game", label: "Game Studio", path: "/game", available: true, requiresProject: true },
  { id: "frontend", label: "Front End", path: "/front-end", available: true, requiresProject: true },
  { id: "publish", label: "Publish", path: "/publish", available: true, requiresProject: true },
  { id: "settings", label: "Settings", path: "/settings", available: true },
];
