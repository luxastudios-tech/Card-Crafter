// Ready-made styles a new opponent can start from. They only use settings
// that work in every game, so nothing here depends on one game's rules.
import type { OpponentData } from "./model";

export interface Starter {
  id: string;
  name: string;
  description: string;
  data: Partial<OpponentData>;
}

export const STARTERS: Starter[] = [
  { id: "rusher", name: "Rusher", description: "Attacks early and races to win, whatever it costs.", data: { base: "normal", style: { aggression: 1.8, caution: 0.1, cardHoarding: 0.4, lifeValue: 0.6, pressure: 0.9 } } },
  { id: "defender", name: "Defender", description: "Protects itself, builds a strong board and wins late.", data: { base: "normal", style: { aggression: 0.4, caution: 0.8, lifeValue: 1.8, boardValue: 1.6 } } },
  { id: "collector", name: "Card collector", description: "Keeps a full hand and waits for the right moment.", data: { base: "normal", style: { aggression: 0.7, caution: 0.9, cardHoarding: 1.8 }, responses: { uses: "whenGood", holdBack: 0.8 } } },
  { id: "gambler", name: "Gambler", description: "Loves coin flips and random draws, and does not mind the odds.", data: { base: "normal", style: { aggression: 1.3, caution: 0, risk: 1 } } },
  { id: "beginner", name: "Beginner", description: "Makes many small mistakes, for players who are still learning.", data: { base: "easy", mistakes: { on: true, rate: 0.7, size: 0.5, neverBlunderTheGame: false } } },
  { id: "sparring", name: "Sparring partner", description: "Plays along but never goes for the win. Good for trying things out.", data: { base: "easy", win: "avoidWin", style: { aggression: 0.5 } } },
];
