// The ready-drawn front end with a real player behind it.
import { api } from "../api/client";
import type { DeckReport, SetupSnapshot } from "../api/types";
import { cardsCanBeLocked } from "../campaigns/model";
import type { ShopView } from "../campaigns/types";
import type { HubData, HubDriver } from "../hub/driver";
import { openShops } from "../shop/model";
import { playerApi } from "./api";
import { liveChanged } from "./LiveUpdates";

const none = () => null;

export async function loadHub(snap: SetupSnapshot): Promise<HubData> {
  const r = snap.rules;
  const shops = openShops(r.campaigns);
  const [decks, rivals, progress, packs, campaigns, runs, tournaments, stats, open, saved, ...views] = await Promise.all([
    playerApi.decks(),
    playerApi.rivalDecks().catch(() => []),
    playerApi.progress().catch(none),
    r.packs?.enabled || cardsCanBeLocked(r) ? playerApi.packStatus().catch(none) : null,
    r.campaigns?.list?.length ? playerApi.campaigns().catch(() => []) : [],
    r.campaigns?.runs?.length ? playerApi.runs().catch(none) : null,
    r.progression?.tournaments?.length ? playerApi.tournaments().catch(none) : null,
    playerApi.stats().catch(none),
    api.tableMatchView({ type: "player", player: 0 }).catch(none),
    api.savedTableMatch().catch(none),
    ...shops.map((s) => playerApi.singleShop(s.id, null).catch(none)),
  ]);
  const checked = await Promise.all(decks.map((d) => api.checkDeck(d.id).catch(none)));
  const reports: Record<string, DeckReport> = {};
  decks.forEach((d, i) => {
    if (checked[i]) reports[d.id] = checked[i];
  });
  return {
    decks,
    rivals,
    reports,
    progress,
    packs,
    campaigns,
    runs,
    tournaments,
    stats,
    shops: Object.fromEntries(shops.flatMap((s, i): [string, ShopView][] => (views[i] ? [[s.id, views[i]]] : []))),
    match: open && open.view.status.type !== "finished" ? "table" : saved !== null ? "saved" : null,
  };
}

export function playerHub(snap: SetupSnapshot, canBuild: boolean, table: HubDriver["table"], online?: HubDriver["online"]): HubDriver {
  return {
    canBuild,
    load: () => loadHub(snap),
    table,
    online,
    endMatch: async () => {
      if (await api.tableMatchView({ type: "player", player: 0 })) await api.endTableMatch();
      if ((await api.savedTableMatch()) !== null) await api.discardSavedTableMatch();
    },
    saveDeck: playerApi.saveDeck,
    saveDeckPair: playerApi.saveDeckPair,
    deleteDeck: playerApi.deleteDeck,
    finishDeck: playerApi.finishDeck,
    setDeckStyle: playerApi.setDeckStyle,
    buyPacks: playerApi.buyPacks,
    openPack: playerApi.openPack,
    buyDeck: playerApi.buyDeck,
    buyLook: playerApi.buyLook,
    buyItem: playerApi.singleShop,
    shopOpens: () => void playerApi.liveShopOpens().then((changed) => changed && liveChanged(), () => undefined),
    takeGift: playerApi.takeGift,
    redeemCode: playerApi.redeemCode,
    store: playerApi.store,
    openStorePage: playerApi.openStorePage,
    openUnlockPack: playerApi.openUnlockPack,
    openLink: playerApi.openPopupLink,
  };
}
