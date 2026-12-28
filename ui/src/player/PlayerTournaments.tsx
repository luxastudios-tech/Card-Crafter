// Homebrew Player's Tournaments section. The core runs the tournament and
// deals each game; this screen shows it and asks for the deck.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, LimitedView, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice } from "../components/ui";
import { Ask } from "../hub/Ask";
import { CupBoard, CupChoices } from "../hub/Cups";
import { HubWait, useHubMaybe } from "../hub/HubPage";
import { LimitedScreen } from "../limited/LimitedScreen";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { TournamentBoard, TournamentChoices, TournamentHistory } from "../progression/TournamentsView";
import type { TournamentsState } from "../progression/tournamentTypes";
import { formatName, hasFormats, rulesFor } from "../setup/formats";
import { playerApi, type PlayerDeck } from "./api";
import { useNewMatch } from "./useNewMatch";

const LAST_DECK = "homebrew:tournament-deck";

export function PlayerTournaments({ onPlay, playerName = "" }: { /** A game started; show the table. */ onPlay: () => void; playerName?: string }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Card[]; decks: PlayerDeck[] } | null>(null);
  const [state, setState] = useState<TournamentsState | null>(null);
  const [deck, setDeck] = useState(() => localStorage.getItem(LAST_DECK) ?? "");
  const [second, setSecond] = useState("");
  const [leaving, setLeaving] = useState(false);
  const { begin, question } = useNewMatch();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const hub = useHubMaybe();
  const say = hub?.say;
  // The ready-drawn front end has its own place for what went wrong.
  useEffect(() => {
    if (error && data) say?.(error);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [error]);

  const load = useCallback(async () => {
    try {
      const [snap, cards, decks, now] = await Promise.all([api.getSetup(), api.listCards({}), playerApi.decks(), playerApi.tournaments()]);
      setData({ snap, cards, decks });
      setState(now);
      newsMayHaveCome();
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  async function run(f: () => Promise<TournamentsState | void>) {
    setBusy(true);
    setError(null);
    try {
      const s = await f();
      if (s) setState(s);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  if ((!data || !state) && hub) return <HubWait title="Tournaments" error={error} />;
  if (!data || !state) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const { snap, cards, decks } = data;
  const cardMap = new Map(cards.map((c) => [c.id, c]));
  const v = state.current;
  const rules = snap.rules.progression?.tournaments?.find((t) => t.id === v?.id);
  const name = rules?.name ?? "Tournament";
  const main = decks.filter((d) => d.kind !== "secondary");
  const chosen = main.some((d) => d.id === deck) ? deck : (main[0]?.id ?? "");
  // Rivals bring decks for the format the player's deck is built for.
  const format = main.find((d) => d.id === chosen)?.formatId ?? "";
  const secondRule = rulesFor(snap.rules, format).deck.secondary;
  const over = v?.place !== undefined;

  const play = () =>
    void run(async () => {
      if (v!.decks === "own") localStorage.setItem(LAST_DECK, chosen);
      if (!(await begin(() => playerApi.startTournamentMatch(v!.decks === "own" ? chosen : null, second || null, playerName)))) return;
      onPlay();
    });
  const leave = () => void run(() => playerApi.tournamentLeave());
  const playButton = (ready: boolean) => (
    <button type="button" className="primary" disabled={busy || !ready} title={ready ? undefined : "Finish your deck first"} onClick={play}>
      Play {v?.next && v.next.game > 1 ? `game ${v.next.game}` : "the match"}
    </button>
  );
  const drafting = !!v?.event?.draft && !v.event.draft.done;
  const warning = `You get no prize${rules?.entry?.amount ? " and your entry fee is not given back" : ""}.`;
  const secondPick = secondRule && (
    <label>
      {secondRule.label || "Secondary deck"}
      <select value={second} disabled={busy} onChange={(e) => setSecond(e.target.value)}>
        <option value="">The one of your deck</option>
        {decks
          .filter((d) => d.kind === "secondary" && (d.formatId ?? "") === format)
          .map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
      </select>
    </label>
  );
  const builder = v?.event && !over && (
    <LimitedScreen
      snap={snap}
      cards={cards}
      view={v.event}
      onView={() => undefined}
      instead={() => null}
      backend={{
        start: () => Promise.reject(new Error("The tournament has its own cards.")),
        pick: async (id) => eventOf(await playerApi.tournamentPick(id), setState),
        saveDeck: async (c, leaderId, auto) => eventOf(await playerApi.tournamentSaveDeck(c, leaderId, auto), setState),
        end: () => Promise.resolve(),
        play: () => Promise.resolve(),
      }}
    />
  );

  if (hub && !v) return <CupChoices list={snap.rules.progression?.tournaments ?? []} history={state.history} busy={busy} onEnter={(id) => void run(() => playerApi.tournamentStart(id))} />;
  if (hub && v)
    return (
      <CupBoard
        v={v}
        name={name}
        rules={rules}
        busy={busy}
        decks={v.decks === "own" ? { list: main, at: chosen, onPick: setDeck, second: secondPick } : undefined}
        ready={v.decks === "own" ? !!chosen : !!v.event?.report.valid}
        cards={builder || undefined}
        drafting={drafting}
        onPlay={play}
        onLeave={() => setLeaving(true)}
        onDone={leave}
        over={
          question ||
          (leaving && (
            <Ask
              title="Leave the tournament?"
              text={warning}
              yes="Leave"
              onNo={() => setLeaving(false)}
              onYes={() => {
                setLeaving(false);
                leave();
              }}
            />
          ))
        }
      />
    );

  return (
    <div className="stack" aria-label="Tournament hall">
      {question}
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {!v ? (
        <TournamentChoices snap={snap} cards={cardMap} busy={busy} onEnter={(id) => void run(() => playerApi.tournamentStart(id))} />
      ) : (
        <TournamentBoard v={v} name={name} snap={snap} cards={cardMap} rules={rules}>
          <div className="row wrap">
            {!over && v.decks === "own" && (
              <>
                <label>
                  Your deck
                  <select value={chosen} disabled={busy} onChange={(e) => setDeck(e.target.value)}>
                    {main.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                        {hasFormats(snap.rules) ? ` (${formatName(snap.rules, d.formatId)})` : ""}
                      </option>
                    ))}
                  </select>
                </label>
                {secondPick}
              </>
            )}
            {!over && !drafting && playButton(v.decks === "own" ? !!chosen : !!v.event?.report.valid)}
            {over ? (
              <button type="button" className="primary" disabled={busy} onClick={leave}>
                Back to the tournaments
              </button>
            ) : (
              <button type="button" className="danger" disabled={busy} onClick={() => setLeaving(true)}>
                Leave the tournament
              </button>
            )}
          </div>
        </TournamentBoard>
      )}
      {builder}
      {(!v || over) && <TournamentHistory history={state.history} />}
      {leaving && (
        <ConfirmDialog
          title="Leave the tournament"
          message={`Leave ${name}? ${warning}`}
          confirmLabel="Leave"
          danger
          onCancel={() => setLeaving(false)}
          onConfirm={() => {
            setLeaving(false);
            leave();
          }}
        />
      )}
    </div>
  );
}

/** Keep the whole tournament, hand the event's part to its screen. */
function eventOf(s: TournamentsState, keep: (s: TournamentsState) => void): LimitedView {
  keep(s);
  return s.current!.event!;
}
