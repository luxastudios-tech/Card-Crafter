// Playing a campaign: the map, the stop the player is at, and the campaign's
// own deck. Homebrew Player runs it on the player's journey, the studio's
// Test tab on a pretend one; every rule is decided by the core.
import { useMemo, useState, type ReactNode } from "react";
import { assetUrl, errorMessage } from "../api/client";
import type { Card, CardPack, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice } from "../components/ui";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { LimitedScreen } from "../limited/LimitedScreen";
import { OpeningPack } from "../packs/OpeningPack";
import { PackArt } from "../packs/PackArt";
import { MAX_OPEN_AT_ONCE } from "../packs/model";
import { decksFor, formatName, hasFormats, rulesFor } from "../setup/formats";
import { newsMayHaveCome } from "../progression/NewsToasts";
import type { Reward } from "../progression/goalTypes";
import { CampaignMap } from "./CampaignMap";
import { MoneyRow, Prize, StopScreen } from "./StopScreen";
import type { Campaign, CampaignView, Opened, Step, Stepped } from "./types";

export interface CampaignDriver {
  step: (s: Step) => Promise<Stepped>;
  /** Open packs the campaign gave. */
  open: (pack: string, count: number) => Promise<Opened>;
  /** Start the battle; the caller then shows the table. */
  fight: (stop: string, deck: string | null, secondary: string | null) => Promise<void>;
}

export interface DeckOption {
  id: string;
  name: string;
  formatId?: string | null;
  secondary?: boolean;
}

export interface CampaignPlayProps {
  campaign: Campaign;
  view: CampaignView;
  onView: (v: CampaignView) => void;
  driver: CampaignDriver;
  snap: SetupSnapshot;
  cards: Card[];
  host: FrontHost;
  /** The player's decks, for battles played with them. */
  decks: DeckOption[];
  /** Start at this stop (the studio: try one out). */
  at?: string | null;
  onAt?: (stop: string | null) => void;
  /** The studio's test: everything can be paid, any stop can be entered. */
  testing?: boolean;
  /** Back to the campaigns. */
  onLeave?: () => void;
  tools?: ReactNode;
}

const LAST_DECK = "homebrew:campaign-deck";

export function CampaignPlay({ campaign, view, onView, driver, snap, cards, host, decks, at: start = null, onAt, testing, onLeave, tools }: CampaignPlayProps) {
  const [at, setStop] = useState<string | null>(start);
  const [deckOpen, setDeckOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [got, setGot] = useState<Reward[] | null>(null);
  const [opening, setOpening] = useState<{ pack: CardPack; count: number } | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [asking, setAsking] = useState(false);
  const [deck, setDeck] = useState(() => localStorage.getItem(LAST_DECK) ?? "");
  const [second, setSecond] = useState("");
  const front = snap.rules.frontEnd ?? {};
  const go = (id: string | null) => {
    setStop(id);
    setError(null);
    onAt?.(id);
  };
  const stop = campaign.stops?.find((s) => s.id === at);
  const does = stop?.does;
  const state = view.stops.find((s) => s.id === at);
  const format = state?.format ?? "";
  const fitting = decksFor(snap.rules, decks, format);
  const main = fitting.filter((d) => !d.secondary);
  const chosen = main.some((d) => d.id === deck) ? deck : (main[0]?.id ?? "");
  const secondRule = rulesFor(snap.rules, format).deck.secondary;
  // One picked at another battle may not fit this one.
  const seconds = secondRule ? fitting.filter((d) => d.secondary) : [];
  const chosenSecond = seconds.some((d) => d.id === second) ? second : "";
  const brings = does?.type === "battle" && !does.playerDeck && !campaign.ownDeck;
  const shop = does?.type === "shop" ? snap.rules.campaigns?.shops?.find((s) => s.id === does.shop) : undefined;
  // The campaign's deck rules stand where those of sealed decks do.
  const deckSnap = useMemo<SetupSnapshot>(() => ({ ...snap, rules: { ...snap.rules, packs: { ...snap.rules.packs, limited: { ...snap.rules.packs?.limited, deck: campaign.ownDeck?.rules } } as SetupSnapshot["rules"]["packs"] } }), [snap, campaign.ownDeck?.rules]);

  const closed = Object.entries(view.packs ?? {}).flatMap(([id, n]) => {
    const pack = snap.rules.packs?.packs?.find((x) => x.id === id);
    return pack && n > 0 ? [{ pack, n }] : [];
  });
  const packsLeft = closed.reduce((n, x) => n + x.n, 0);
  const openPack = (x: (typeof closed)[number]) => {
    setGot(null);
    setChoosing(false);
    setOpening({ pack: x.pack, count: Math.min(x.n, MAX_OPEN_AT_ONCE) });
  };
  /** Straight to the pack when there is one kind, else a choice. */
  const openPacks = () => (closed.length === 1 ? openPack(closed[0]) : (setGot(null), setChoosing(true)));

  async function run<T>(f: () => Promise<T>): Promise<T | undefined> {
    setBusy(true);
    setError(null);
    try {
      return await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  const step = (s: Step) =>
    void run(async () => {
      const r = await driver.step(s);
      onView(r.view);
      if (r.got.length) setGot(r.got);
      if (s.type === "finish" || s.type === "choose") go(null);
      newsMayHaveCome();
    });
  const fight = () =>
    void run(async () => {
      if (brings) localStorage.setItem(LAST_DECK, chosen);
      await driver.fight(at!, brings ? chosen || null : null, brings && chosenSecond ? chosenSecond : null);
    });

  const deckChoice = brings && !(view.fighting === at) && (
    <div className="camp-deck-choice">
      <label>
        Your deck{" "}
        <select value={chosen} disabled={busy} onChange={(e) => setDeck(e.target.value)}>
          {main.length === 0 && <option value="">You have no {hasFormats(snap.rules) ? `${formatName(snap.rules, format)} deck` : "deck"} yet</option>}
          {main.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
        </select>
      </label>
      {secondRule && (
        <label>
          {secondRule.label || "Secondary deck"}{" "}
          <select value={chosenSecond} disabled={busy} onChange={(e) => setSecond(e.target.value)}>
            <option value="">The one of your deck</option>
            {seconds.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
          </select>
        </label>
      )}
    </div>
  );

  return (
    <div className="stack camp-play" aria-label={campaign.name} role="region">
      <div className="row wrap camp-bar">
        {onLeave && (
          <button type="button" className="small" onClick={onLeave}>
            ← Campaigns
          </button>
        )}
        {(at || deckOpen) && (
          <button
            type="button"
            className="small"
            onClick={() => {
              go(null);
              setDeckOpen(false);
            }}
          >
            ← Map
          </button>
        )}
        <strong>{campaign.name}</strong>
        {view.finished && <span className="badge">Finished</span>}
        <span className="spacer" />
        {!testing && view.money.length > 0 && <MoneyRow money={view.money} />}
        {campaign.ownDeck && !deckOpen && (
          <button
            type="button"
            className="small"
            onClick={() => {
              go(null);
              setDeckOpen(true);
            }}
          >
            Campaign deck{view.deck && !view.deck.report.valid ? " (not ready)" : ""}
          </button>
        )}
        {packsLeft > 0 && (
          <button type="button" className="small primary" onClick={openPacks}>
            Packs to open ({packsLeft})
          </button>
        )}
        {view.started && (
          <button type="button" className="small" disabled={busy} onClick={() => setAsking(true)}>
            Start over
          </button>
        )}
        {tools}
      </div>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {deckOpen && view.deck ? (
        <>
          <p className="small muted">This deck is only for this campaign. The cards you find on the way join it.</p>
          <LimitedScreen
            snap={deckSnap}
            cards={cards}
            view={view.deck}
            onView={() => undefined}
            instead={() => null}
            title="Your campaign deck"
            backend={{
              start: () => Promise.reject(new Error("The campaign has its own cards.")),
              pick: () => Promise.reject(new Error("The campaign has its own cards.")),
              saveDeck: async (c, leader, auto) => {
                const r = await driver.step({ type: "deck", cards: c, leader, auto });
                onView(r.view);
                return r.view.deck!;
              },
              end: () => Promise.resolve(),
              play: () => Promise.resolve(),
            }}
          />
        </>
      ) : stop && state ? (
        <StopScreen key={stop.id} stop={stop} state={state} shop={shop} map={campaign.map} front={front} host={host} bought={view.bought} money={testing ? null : view.money} busy={busy} fighting={view.fighting === stop.id} deckChoice={deckChoice} onStep={step} onFight={fight} onBack={() => go(null)} />
      ) : (
        <CampaignMap campaign={campaign} view={testing ? { ...view, stops: view.stops.map((s) => (s.state === "locked" || s.state === "hidden" ? { ...s, state: "open" as const } : s)) } : view} front={front} host={host} onEnter={go} />
      )}
      {got && (
        <div className="camp-got" role="dialog" aria-label="You got" onClick={() => setGot(null)}>
          <div className="front-panel">
            <h2>You got</h2>
            <ul>
              {got.map((r, i) => (
                <li key={i} style={{ animationDelay: `${i * 120}ms` }}>
                  <Prize reward={r} snap={snap} cards={host.cards} />
                </li>
              ))}
            </ul>
            <div className="row">
              {got.some((r) => r.type === "packs") && packsLeft > 0 && (
                <button type="button" className="primary" onClick={openPacks}>
                  Open now
                </button>
              )}
              <button type="button" className="primary" autoFocus onClick={() => setGot(null)}>
                Continue
              </button>
            </div>
          </div>
        </div>
      )}
      {choosing && (
        <div className="camp-got" role="dialog" aria-label="Packs to open" onClick={() => setChoosing(false)}>
          <div className="front-panel">
            <h2>Packs to open</h2>
            <ul>
              {closed.map((x) => (
                <li key={x.pack.id}>
                  <button type="button" className="camp-pick" aria-label={`Open ${x.pack.name}`} onClick={() => openPack(x)}>
                    <PackArt look={x.pack.look} name={x.pack.name} imageUrl={x.pack.look.imageAssetId ? assetUrl(x.pack.look.imageAssetId) : null} width={130} />
                    <strong>× {x.n}</strong>
                  </button>
                </li>
              ))}
            </ul>
            <button type="button" onClick={() => setChoosing(false)}>
              Later
            </button>
          </div>
        </div>
      )}
      {opening && (
        <OpeningPack
          pack={opening.pack}
          count={opening.count}
          snap={snap}
          cards={host.cards}
          open={async () => {
            const o = await driver.open(opening.pack.id, opening.count);
            onView(o.view);
            newsMayHaveCome();
            return o.opening;
          }}
          onDone={() => setOpening(null)}
          again={(view.packs?.[opening.pack.id] ?? 0) >= opening.count}
        />
      )}
      {asking && (
        <ConfirmDialog
          title="Start over"
          message={`Play ${campaign.name} from the beginning? What you already got stays yours${campaign.ownDeck ? ", but the campaign's deck goes back to its first cards" : ""}. Rewards are not given a second time.`}
          confirmLabel="Start over"
          danger
          onCancel={() => setAsking(false)}
          onConfirm={() => {
            setAsking(false);
            step({ type: "restart" });
          }}
        />
      )}
    </div>
  );
}
