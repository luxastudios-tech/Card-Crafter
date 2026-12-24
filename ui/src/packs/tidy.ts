// Card pack rules as they are saved. The Card packs and Shop pages edit them.
import type { PackRules } from "../api/types";
import { tidyCrafting } from "../progression/model";
import { tidyLimited } from "./LimitedSettings";
import { tidyEarning, tidyShop } from "./ShopSettings";

/** Drop empty optional parts so untouched settings save exactly as before. */
export function tidyPacks(p: PackRules): PackRules {
  const out: PackRules = { enabled: p.enabled };
  if (p.collection && p.collection !== "unlock") out.collection = p.collection;
  if (p.lockedCards?.length) out.lockedCards = p.lockedCards;
  if (p.packs?.length) out.packs = p.packs;
  const e = tidyEarning(p.earning);
  if (e) out.earning = e;
  const limited = tidyLimited(p.limited);
  if (limited) out.limited = limited;
  if (p.foils?.length) out.foils = p.foils;
  const shop = tidyShop(p.shop);
  if (shop) out.shop = shop;
  const crafting = tidyCrafting(p.crafting);
  if (crafting) out.crafting = crafting;
  return out;
}
