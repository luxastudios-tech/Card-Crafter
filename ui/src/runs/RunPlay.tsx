// Playing a run: the road of fights, what to take after a win, and the deck
// as it grows. Homebrew Player runs it on the player's run, the studio's Test
// tab on a pretend one; every rule is decided by the core.
import { useEffect, useState, type ReactNode } from "react";
import { assetUrl, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice } from "../components/ui";
import { FrontButton, FrontRoot, ScreenView, type FrontHost } from "../frontend/ScreenRenderer";
import { Ask } from "../hub/Ask";
import { HubPage, MapAndSide, useHubMaybe } from "../hub/HubPage";
import { RunSide } from "../hub/RunSide";
import { Prize } from "../campaigns/StopScreen";
import type { Reward } from "../progression/goalTypes";
import { CardFace } from "../render/CardFace";
import { bestText, foesOf, upgradeText } from "./model";
import type { CardCount, CurrentView, Run, RunResult, RunStep, Upgrade } from "./types";

export interface RunPlayProps {
  run: Run;
  current: CurrentView | null;
  /** The run that just ended, and what it paid. */
  ended: RunResult | null;
  got: Reward[];
  best?: number;
  snap: SetupSnapshot;
  host: FrontHost;
  /** Names of the decks to start with. */
  decks: { id: string; name: string; description?: string; cards: CardCount[] }[];
  onStep: (s: RunStep) => Promise<void>;
  onFight: () => Promise<void>;
  onLeave?: () => void;
  tools?: ReactNode;
}

export function UpgradeTile({ upgrade: u, snap, cards }: { upgrade: Upgrade; snap: SetupSnapshot; cards: Map<string, Card> }) {
  const card = u.cardId ? cards.get(u.cardId) : undefined;
  return (
    <span className="run-upgrade">
      {u.iconAssetId ? (
        <img className="run-upgrade-art" src={assetUrl(u.iconAssetId)} alt="" />
      ) : card ? (
        <span className="run-upgrade-art card">
          <CardFace card={card} snap={snap} />
        </span>
      ) : (
        <span className="run-upgrade-art gem" aria-hidden>
          ✦
        </span>
      )}
      <strong>{u.name}</strong>
      <small>{upgradeText(u, snap, (id) => cards.get(id)?.name)}</small>
    </span>
  );
}

function Road({ run, wins, over }: { run: Run; wins: number; over?: boolean }) {
  const rest = run.carry?.restEvery ?? 0;
  return (
    <ol className="run-road" aria-label={`${wins} of ${run.fights} fights won`}>
      {Array.from({ length: run.fights }, (_, i) => i + 1).map((n) => {
        const boss = foesOf(run, n).some((f) => f.boss);
        return (
          <li key={n} className={`${n <= wins ? "won" : n === wins + 1 && !over ? "now" : ""}${boss ? " boss" : ""}`} title={boss ? `Fight ${n}: a boss` : `Fight ${n}`}>
            <span aria-hidden>{n <= wins ? "✓" : boss ? "♛" : n}</span>
            {rest > 0 && n % rest === 0 && n < run.fights && (
              <i title="A rest stop" aria-hidden>
                ♥
              </i>
            )}
          </li>
        );
      })}
    </ol>
  );
}

function DeckList({ deck, cards, onPick, busy }: { deck: CardCount[]; cards: Map<string, Card>; onPick?: (id: string) => void; busy?: boolean }) {
  const rows = [...deck].sort((a, b) => (cards.get(a.cardId)?.name ?? "").localeCompare(cards.get(b.cardId)?.name ?? ""));
  return (
    <ul className="run-deck" aria-label="Cards in the deck">
      {rows.map((e) => {
        const name = cards.get(e.cardId)?.name ?? "A missing card";
        return (
          <li key={e.cardId}>
            {onPick ? (
              <button type="button" disabled={busy} aria-label={`Remove one ${name}`} onClick={() => onPick(e.cardId)}>
                <span>{name}</span> <b>× {e.count}</b>
              </button>
            ) : (
              <>
                <span>{name}</span> <b>× {e.count}</b>
              </>
            )}
          </li>
        );
      })}
    </ul>
  );
}

const size = (d: CardCount[]) => d.reduce((n, e) => n + e.count, 0);

export function RunPlay({ run, current: c, ended, got, best, snap, host, decks, onStep, onFight, onLeave, tools }: RunPlayProps) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const [showDeck, setShowDeck] = useState(false);
  const [removing, setRemoving] = useState(false);
  const { cards } = host;
  // Inside the ready-drawn front end everything stands on a page like its tabs.
  const hub = useHubMaybe();
  const say = hub?.say;
  useEffect(() => {
    if (error) say?.(error);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [error]);
  const front = snap.rules.frontEnd ?? {};
  const act = (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    f()
      .then(() => {
        setRemoving(false);
        setShowDeck(false);
      })
      .catch((e) => setError(errorMessage(e)))
      .finally(() => setBusy(false));
  };
  const step = (s: RunStep) => act(() => onStep(s));
  const resource = c?.kept && snap.resources.find((r) => r.id === c.kept!.resource)?.name;
  const mine = [...new Set(c?.upgrades ?? [])].map((id) => ({ u: run.upgrades?.find((x) => x.id === id), n: c!.upgrades.filter((x) => x === id).length })).filter((x): x is { u: Upgrade; n: number } => !!x.u);

  let body: ReactNode;
  if (!c && ended)
    body = (
      <div className="run-panel run-over" role="status">
        <h2 className="heading">{ended.wins >= ended.fights ? "You made it!" : "The run is over"}</h2>
        <Road run={run} wins={ended.wins} over />
        <p>
          {ended.wins} of {ended.fights} fights won.
        </p>
        {got.length > 0 && (
          <>
            <p>You got</p>
            <ul className="run-got">
              {got.map((r, i) => (
                <li key={i}>
                  <Prize reward={r} snap={snap} cards={cards} />
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
    );
  const choose = (
    <div className="run-starters" role="group" aria-label="Choose a deck to start with">
      {(run.starters ?? []).map((id, i) => {
        const d = decks.find((x) => x.id === id);
        return (
          <button key={id + i} type="button" className="run-pick" disabled={busy || !d} onClick={() => step({ type: "start", starter: i })}>
            <span className="run-fan" aria-hidden>
              {(d?.cards ?? []).slice(0, 3).map((e) => {
                const card = cards.get(e.cardId);
                return card ? <CardFace key={e.cardId} card={card} snap={snap} /> : null;
              })}
            </span>
            <strong>{d?.name ?? "A missing deck"}</strong>
            {d?.description && <small>{d.description}</small>}
          </button>
        );
      })}
    </div>
  );
  if (!c)
    body = (
      <>
        {body}
        <div className="run-panel">
          {!ended && <h2 className="heading">{run.name}</h2>}
          {!ended && run.description && <p>{run.description}</p>}
          <p>{ended ? "Set out again with" : `Win ${run.fights} ${run.fights === 1 ? "fight" : "fights in a row"}. ${run.carry && snap.resources.some((r) => r.id === run.carry!.resource) ? `Your ${snap.resources.find((r) => r.id === run.carry!.resource)!.name} carries over. ` : ""}Choose a deck to start with:`}</p>
          {choose}
        </div>
      </>
    );
  else if (c.offer && removing)
    body = (
      <div className="run-panel">
        <h2 className="heading">Remove a card</h2>
        <DeckList deck={c.deck} cards={cards} busy={busy} onPick={(cardId) => step({ type: "removeCard", cardId })} />
        <div className="run-buttons">
          <FrontButton label="Back" onClick={() => setRemoving(false)} />
        </div>
      </div>
    );
  else if (c.offer)
    body = (
      <div className="run-panel">
        <h2 className="heading">{c.offer.rested ? "A rest stop" : "Fight won!"}</h2>
        {!!c.offer.healed && (
          <p>
            You get back {Math.abs(c.offer.healed)} {resource}.
          </p>
        )}
        {(c.offer.cards.length > 0 || c.offer.upgrades.length > 0) && <p>Take one of these:</p>}
        <div className="run-offer" role="group" aria-label="Take one">
          {c.offer.cards.map((id) => {
            const card = cards.get(id);
            return card ? (
              <button key={id} type="button" className="run-pick" disabled={busy} aria-label={`Take ${card.name}`} onClick={() => step({ type: "takeCard", cardId: id })}>
                <span className="run-card">
                  <CardFace card={card} snap={snap} />
                </span>
              </button>
            ) : null;
          })}
          {c.offer.upgrades.map((id) => {
            const u = run.upgrades?.find((x) => x.id === id);
            return u ? (
              <button key={id} type="button" className="run-pick upgrade" disabled={busy} aria-label={`Take the upgrade ${u.name}`} onClick={() => step({ type: "takeUpgrade", upgrade: id })}>
                <UpgradeTile upgrade={u} snap={snap} cards={cards} />
              </button>
            ) : null;
          })}
        </div>
        <div className="run-buttons">
          {c.canRemove && <FrontButton label="Remove a card instead" disabled={busy} onClick={() => setRemoving(true)} />}
          <FrontButton label={c.offer.cards.length || c.offer.upgrades.length ? "Take nothing" : "Go on"} disabled={busy} onClick={() => step({ type: "skip" })} />
        </div>
      </div>
    );
  else
    body = (
      <div className="run-panel run-next">
        <p>{c.boss ? "A boss waits for you" : `Fight ${c.wins + 1}`}</p>
        <h2 className="heading">{c.foe}</h2>
        <div className="run-buttons">
          <FrontButton label={c.fighting ? "Back to the fight" : "Fight"} disabled={busy} onClick={() => act(onFight)} />
        </div>
      </div>
    );

  const overlay = (
    <div className={`run-stage${c ? "" : " start"}`}>
      {c && <Road run={run} wins={c.wins} />}
      {body}
      {c && mine.length > 0 && !c.offer && !hub && (
        <ul className="run-mine" aria-label="Your upgrades">
          {mine.map(({ u, n }) => (
            <li key={u.id} title={upgradeText(u, snap, (id) => cards.get(id)?.name)}>
              {u.iconAssetId ? <img src={assetUrl(u.iconAssetId)} alt="" /> : <span aria-hidden>✦</span>} {u.name}
              {n > 1 ? ` × ${n}` : ""}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
  const stage = (
    <FrontRoot front={front} className="camp-root">
      <ScreenView screen={{ ...(run.screen ?? { id: "run" }), name: run.name }} front={front} host={host} overlay={overlay} />
    </FrontRoot>
  );
  const giveUpText = `End this run after ${c?.wins ?? 0} won ${c?.wins === 1 ? "fight" : "fights"}? You get what those wins are worth, and can set out again.`;
  const giveUp = () => {
    setAsking(false);
    step({ type: "giveUp" });
  };
  if (hub)
    return (
      <HubPage title={run.name} onBack={onLeave} over={asking && <Ask title="Give up?" text={giveUpText} yes="Give up" onNo={() => setAsking(false)} onYes={giveUp} />}>
        <MapAndSide
          label="Your run"
          side={<RunSide run={run} current={c} best={best} resource={resource || undefined} upgrades={mine.map((m) => ({ ...m, text: upgradeText(m.u, snap, (id) => cards.get(id)?.name) }))} busy={busy} onGiveUp={() => setAsking(true)} />}
        >
          {stage}
        </MapAndSide>
      </HubPage>
    );
  return (
    <div className="stack run-play">
      <div className="row wrap camp-bar">
        {onLeave && (
          <button type="button" className="small" onClick={onLeave}>
            ← Runs
          </button>
        )}
        <strong>{run.name}</strong>
        {!c && best !== undefined && <span className="badge">{bestText(run, best)}</span>}
        <span className="spacer" />
        {c?.kept && (
          <span className="run-kept">
            {resource}: {c.kept.left ?? c.kept.full}
            {c.kept.full ? ` of ${c.kept.full}` : ""}
          </span>
        )}
        {c && (
          <button type="button" className="small" aria-pressed={showDeck} onClick={() => setShowDeck(!showDeck)}>
            Deck ({size(c.deck)})
          </button>
        )}
        {c && (
          <button type="button" className="small" disabled={busy} onClick={() => setAsking(true)}>
            Give up
          </button>
        )}
        {tools}
      </div>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {c && showDeck && (
        <div className="panel">
          <DeckList deck={c.deck} cards={cards} />
          {mine.length > 0 && (
            <ul className="run-deck" aria-label="Upgrades in full">
              {mine.map(({ u, n }) => (
                <li key={u.id}>
                  <span>
                    <strong>{u.name}</strong> {upgradeText(u, snap, (id) => cards.get(id)?.name)}
                  </span>{" "}
                  <b>× {n}</b>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      {stage}
      {asking && (
        <ConfirmDialog
          title="Give up"
          message={giveUpText}
          confirmLabel="Give up"
          danger
          onCancel={() => setAsking(false)}
          onConfirm={giveUp}
        />
      )}
    </div>
  );
}
