import { call } from "../api/client";
import type { ProjectView } from "../api/types";

/** A small working game a new project can begin from. */
export interface StarterKit {
  id: string;
  name: string;
  summary: string;
  /** One rule a paragraph. */
  howToPlay: string[];
  /** A suggestion for making it your own. */
  changeFirst: string;
  cards: number;
  decks: number;
  opponents: number;
}

export const kitsApi = {
  list: () => call<StarterKit[]>("starter_kits"),
  create: (name: string, description: string, kit: string) => call<ProjectView>("create_project_from_kit", { name, description, kit }),
};
