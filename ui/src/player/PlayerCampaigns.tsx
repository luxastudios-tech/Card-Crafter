// Homebrew Player's Campaigns section and its shops. The core keeps the
// journey and decides everything; battles open the table in place.
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, FrontAction, PackStatus, SetupSnapshot } from "../api/types";
import { CampaignCover, CampaignList } from "../campaigns/CampaignList";
import { CampaignPlay } from "../campaigns/CampaignPlay";
import { freshView, progressText } from "../campaigns/model";
import { SingleShop } from "../campaigns/SingleShop";
import type { Campaign, CampaignView, ShopItem, ShopView } from "../campaigns/types";
import { itemName } from "../live/model";
import { paidText } from "../sales/paid";
import { PaidSteps } from "../sales/PaidSteps";
import { Modal, Notice } from "../components/ui";
import { HubPage, HubWait, Shelf, useHubMaybe } from "../hub/HubPage";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { rewardText } from "../progression/goals";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { PlayTable } from "../routes/GameTable";
import { playerApi, type PlayerDeck } from "./api";
import { useNewMatch } from "./useNewMatch";

interface Common {
  gameName: string;
  playerName?: string;
  /** Buttons creators placed on a campaign's screens. */
  run?: (a: FrontAction) => void;
}

function useHost(data: { snap: SetupSnapshot; cards: Card[] } | null, gameName: string, playerName: string, run: Common["run"]): FrontHost | null {
  return useMemo(() => data && { gameName, snap: data.snap, cards: new Map(data.cards.map((c) => [c.id, c])), profile: { name: playerName }, ownership: null, run: run ?? (() => {}) }, [data, gameName, playerName, run]);
}

export function PlayerCampaigns({ gameId, gameName, playerName = "", only, run, afterMatch, onChange }: Common & { gameId: string; /** A button that opens one campaign. */ only?: string; afterMatch: () => Promise<string | null>; /** Cards may have come. */ onChange?: () => void }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Card[]; decks: PlayerDeck[] } | null>(null);
  const [views, setViews] = useState<CampaignView[] | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  const { begin, question } = useNewMatch();
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    try {
      const [snap, cards, decks, now] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.decks(), playerApi.campaigns()]);
      setData({ snap, cards, decks });
      setViews(now);
      newsMayHaveCome();
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (!playing) void load();
  }, [load, playing]);
  const host = useHost(data, gameName, playerName, run);
  const hub = useHubMaybe();

  if ((!data || !views || !host) && hub) return <HubWait title="Campaigns" error={error} />;
  if (!data || !views || !host) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const list = data.snap.rules.campaigns?.list ?? [];
  const alone = only ?? (list.length === 1 ? list[0].id : undefined);
  const id = open ?? alone;
  const campaign = list.find((c) => c.id === id);
  const view = views.find((v) => v.id === id);
  if (playing)
    return (
      <div className="stack">
        <div className="way-back">
          <button type="button" className="small" onClick={() => setPlaying(false)}>
            ← {campaign?.name ?? "Campaign"}
          </button>
        </div>
        <PlayTable projectId={gameId} player header={<span />} afterMatch={afterMatch} defaultName={playerName} onLeave={() => setPlaying(false)} staged />
      </div>
    );
  if ((!campaign || !view) && hub) return <CampaignShelf list={list} views={views} host={host} onOpen={setOpen} />;
  if (!campaign || !view) return <CampaignList list={list} views={views} host={host} onOpen={setOpen} />;
  return (
    <>
      <CampaignPlay
        key={campaign.id}
        campaign={campaign}
        view={view}
        onView={(v) => {
          setViews(views.map((x) => (x.id === v.id ? v : { ...x, money: v.money })));
          onChange?.();
        }}
        snap={data.snap}
        cards={data.cards}
        host={host}
        decks={data.decks.map((d) => ({ id: d.id, name: d.name, formatId: d.formatId, secondary: d.kind === "secondary" }))}
        onLeave={alone ? undefined : () => setOpen(null)}
        driver={{
          step: (s) => playerApi.campaignStep(campaign.id, s),
          open: (pack, count) => playerApi.campaignOpen(campaign.id, pack, count),
          fight: async (stop, deck, second) => {
            if (!(await begin(() => playerApi.startCampaignMatch(campaign.id, stop, deck, second, playerName)))) return;
            setPlaying(true);
          },
        }}
      />
      {question}
    </>
  );
}

/** The campaigns to pick from, in the ready-drawn front end. */
export function CampaignShelf({ list, views, host, onOpen }: { list: Campaign[]; views: CampaignView[]; host: FrontHost; onOpen: (id: string) => void }) {
  return (
    <HubPage title="Campaigns">
      <Shelf
        label="Campaigns"
        onOpen={onOpen}
        list={list.map((c) => {
          const v = views.find((x) => x.id === c.id) ?? freshView(c);
          const seen = v.stops.filter((s) => s.state !== "hidden");
          return { id: c.id, name: c.name, text: c.description, verb: v.started ? (v.finished ? "Visit again" : "Continue") : "Start", line: progressText(v), part: seen.length ? seen.filter((s) => s.state === "done").length / seen.length : 0, cover: <CampaignCover campaign={c} view={v} host={host} /> };
        })}
      />
    </HubPage>
  );
}

export function PlayerShop({ shopId, gameName, run, onBack, onChange }: Common & { shopId: string; onBack?: () => void; onChange?: () => void }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Card[] } | null>(null);
  const [view, setView] = useState<ShopView | null>(null);
  /** The player's packs and decks, for shops that sell those too. */
  const [status, setStatus] = useState<PackStatus | null>(null);
  /** A bundle just bought: what was in it. */
  const [got, setGot] = useState<ShopView | null>(null);
  /** Being bought for real money. */
  const [paying, setPaying] = useState<ShopItem | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const tabbed = (snap: SetupSnapshot) => !!snap.rules.campaigns?.shops?.find((s) => s.id === shopId)?.tabs?.length;
  useEffect(() => {
    void (async () => {
      try {
        const [snap, cards, v] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.singleShop(shopId, null)]);
        if (tabbed(snap)) setStatus(await playerApi.packStatus());
        setData({ snap, cards });
        setView(v);
        // The creator may have switched items on or off since.
        if (await playerApi.liveShopOpens().catch(() => false)) {
          const [now, then] = await Promise.all([api.getSetup(), playerApi.singleShop(shopId, null)]);
          setData({ snap: now, cards });
          setView(then);
        }
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shopId]);
  const host = useHost(data, gameName, "", run);
  const shop = data?.snap.rules.campaigns?.shops?.find((s) => s.id === shopId);
  const notice = error && (
    <Notice kind="error" onDismiss={() => setError(null)}>
      {error}
    </Notice>
  );
  if (!data || !host || !view || !shop) return notice || <p className="muted">Loading…</p>;
  /** One purse pays for everything, so each purchase shows on both sides. */
  const bought = async (next: PackStatus) => {
    setStatus(next);
    onChange?.();
    newsMayHaveCome();
    setView(await playerApi.singleShop(shopId, null));
  };
  return (
    <div className="stack">
      {notice}
      {got && (
        <Notice kind="success" onDismiss={() => setGot(null)}>
          You got {[...got.got.map((r) => rewardText(data.snap.rules, r, (id) => host.cards.get(id)?.name)), ...(got.gotDecks ?? []).map((d) => `the deck ${d}`)].join(", ")}.
        </Notice>
      )}
      <SingleShop
        shop={shop}
        bought={view.bought}
        money={view.money}
        deals={view.deals}
        decks={view.decks}
        status={status}
        front={host.snap.rules.frontEnd ?? {}}
        host={host}
        busy={busy}
        onBack={onBack}
        openPacks={async (pack, count, pay) => {
          const o = await playerApi.openPack(pack, count, pay);
          await bought(o.status);
          return o;
        }}
        buyDeck={async (deck) => {
          const r = await playerApi.buyDeck(deck);
          await bought(r.status);
          return r;
        }}
        onBuy={(i, deal) => {
          if (i.paid) return setPaying(i);
          setBusy(true);
          setError(null);
          playerApi
            .singleShop(shopId, i.id, deal)
            .then(async (v) => {
              setView(v);
              setGot(v.got.length > 1 || v.gotDecks?.length ? v : null);
              onChange?.();
              newsMayHaveCome();
              if (tabbed(data.snap)) setStatus(await playerApi.packStatus());
            })
            .catch((e) => setError(errorMessage(e)))
            .finally(() => setBusy(false));
        }}
      />
      {paying?.paid && (
        <Modal title={`${itemName(data.snap.rules, paying, (id) => host.cards.get(id)?.name)}, ${paidText(paying.paid)}`} onClose={() => setPaying(null)}>
          <PaidSteps
            item={`${shopId}/${paying.id}`}
            paid={paying.paid}
            snap={data.snap}
            cards={host.cards}
            store={playerApi.store}
            openPage={playerApi.openStorePage}
            redeem={playerApi.redeemCode}
            onGot={() => {
              onChange?.();
              newsMayHaveCome();
              void playerApi.singleShop(shopId, null).then(setView, () => undefined);
              if (tabbed(data.snap)) void playerApi.packStatus().then(setStatus, () => undefined);
            }}
          />
          <div className="modal-actions">
            <button type="button" onClick={() => setPaying(null)}>
              Close
            </button>
          </div>
        </Modal>
      )}
    </div>
  );
}
