// Settings that belong to the program around a game, such as looking for
// updates in Homebrew Player. The game's own settings screen shows them.
import { createContext, type ReactNode } from "react";

export const ExtraSettings = createContext<ReactNode>(null);
