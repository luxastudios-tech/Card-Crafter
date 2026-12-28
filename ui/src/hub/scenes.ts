// The pictures the ready-drawn front end brings: backgrounds a creator can
// pick by name (`Backing.scene`) and small icons. They are part of the app,
// so they are there offline and in every published game.
import { assetUrl } from "../api/client";
import home from "../../../art/scenes/home.webp";
import play from "../../../art/scenes/play.webp";
import dawn from "../../../art/scenes/dawn.webp";
import morning from "../../../art/scenes/morning.webp";
import ember from "../../../art/scenes/ember.webp";
import forest from "../../../art/scenes/forest.webp";
import frost from "../../../art/scenes/frost.webp";
import gloom from "../../../art/scenes/gloom.webp";
import peak from "../../../art/scenes/peak.webp";
import arcane from "../../../art/scenes/arcane.webp";
import riftlands from "../../../art/scenes/riftlands.webp";
import chest from "../../../art/icons/chest.webp";
import star from "../../../art/icons/xp.webp";
import arcaneBarrage from "../../../art/demo/cards/arcane-barrage.webp";
import darkPact from "../../../art/demo/cards/dark-pact.webp";
import flameWave from "../../../art/demo/cards/flame-wave.webp";
import frostBolt from "../../../art/demo/cards/frost-bolt.webp";
import gust from "../../../art/demo/cards/gust.webp";
import searingBolt from "../../../art/demo/cards/searing-bolt.webp";
import sunlance from "../../../art/demo/cards/sunlance.webp";
import type { Backing, HubTab } from "./types";

export const SCENES: { id: string; name: string; url: string }[] = [
  { id: "dawn", name: "Dawn", url: dawn },
  { id: "morning", name: "Morning", url: morning },
  { id: "ember", name: "Lava fields", url: ember },
  { id: "forest", name: "Old forest", url: forest },
  { id: "frost", name: "Frost", url: frost },
  { id: "gloom", name: "Gloom", url: gloom },
  { id: "peak", name: "High peaks", url: peak },
  { id: "arcane", name: "Arcane night", url: arcane },
  { id: "riftlands", name: "Riftlands", url: riftlands },
  { id: "home", name: "Evening lake", url: home },
  { id: "play", name: "Riverside", url: play },
];

/** Magic in the light of a scene, beside the scene itself: for cards without a picture. */
export const ART: Record<string, string[]> = { ember: [flameWave, searingBolt], dawn: [sunlance], frost: [frostBolt], home: [frostBolt], arcane: [arcaneBarrage, darkPact], peak: [gust], morning: [gust] };

export const CHEST = chest;
export const STAR = star;

/** What lies behind each screen when the creator picked nothing. */
export const USUAL: Record<HubTab, string> = { home: "home", play: "play", shop: "arcane", decks: "forest", packs: "ember", events: "frost", profile: "forest" };

/** One of these pictures by name; undefined where this version has none of that name. */
export const sceneUrl = (id: string | undefined) => SCENES.find((s) => s.id === id)?.url;

/** The picture's address; a name this version does not know falls back. */
export function backingUrl(b: Backing | undefined, usual: string): string {
  if (b?.imageAssetId) return assetUrl(b.imageAssetId);
  return (SCENES.find((s) => s.id === b?.scene) ?? SCENES.find((s) => s.id === usual) ?? SCENES[0]).url;
}
