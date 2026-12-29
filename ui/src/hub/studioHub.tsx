// The ready-drawn front end in the studio's preview: the real screens with a
// pretend player. Everything can be looked at, nothing is bought or saved.
import { Link } from "react-router-dom";
import { api } from "../api/client";
import type { SetupSnapshot } from "../api/types";
import { checkAll } from "../routes/DeckBuilder";
import { loadTestCollection } from "../routes/PackTest";
import { sampleStatus } from "../shop/model";
import type { HubData, HubDriver } from "./driver";

const no = () => Promise.reject(new Error("This is a preview."));

async function loadSample(projectId: string, snap: SetupSnapshot): Promise<HubData> {
  const [all, progress, tested] = await Promise.all([api.listDecks(), api.sampleProgress().catch(() => null), snap.rules.packs?.enabled ? api.testPackStatus(loadTestCollection(projectId)).catch(() => null) : null]);
  const decks = all.map((d) => ({ ...d, premade: true, missingCards: 0 }));
  return {
    decks,
    rivals: [],
    reports: await checkAll(all),
    progress,
    packs: tested && { ...sampleStatus(snap, all), ...tested, shopDecks: sampleStatus(snap, all).shopDecks },
    shops: {},
    campaigns: [],
    runs: null,
    tournaments: null,
    stats: null,
    match: null,
  };
}

export function studioHub(projectId: string, snap: SetupSnapshot): HubDriver {
  return {
    preview: true,
    canBuild: true,
    load: () => loadSample(projectId, snap),
    table: () => (
      <p>
        In Homebrew Player the match starts here. <Link to="/game">Try one in Game Studio</Link>
      </p>
    ),
    endMatch: no,
    saveDeck: no,
    saveDeckPair: no,
    deleteDeck: no,
    finishDeck: no,
    setDeckStyle: no,
    buyPacks: no,
    openPack: no,
    buyDeck: no,
    buyLook: no,
    buyItem: no,
    takeGift: no,
    redeemCode: no,
    openUnlockPack: no,
    openLink: no,
  };
}
