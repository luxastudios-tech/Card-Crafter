// Homebrew Player's events, daily gifts and reward tracks, and the gift that
// is offered when the game opens.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, FrontAction, SetupSnapshot } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { hasEvents, hasGifts, hasTracks, hasUnlocks } from "../live/model";
import { EventsView, GiftsView, TracksView } from "../live/views";
import { UnlocksView } from "../live/UnlocksView";
import { newsMayHaveCome, onNews } from "../progression/NewsToasts";
import type { ProgressView } from "../progression/goalTypes";
import { playerApi } from "./api";

export type LivePage = "events" | "gifts" | "tracks" | "unlocks";

export function PlayerLive({ page, run, onChange, gameName }: { gameName?: string; /** Missing: everything the game has. */ page?: LivePage; run?: (a: FrontAction) => void; /** A gift may have brought cards. */ onChange?: () => void }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  const [progress, setProgress] = useState<ProgressView | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void Promise.all([api.getSetup(), api.listCards({}), playerApi.progress()])
      .then(([snap, cards, p]) => {
        setData({ snap, cards: new Map(cards.map((c) => [c.id, c])) });
        setProgress(p);
        newsMayHaveCome();
      })
      .catch((e) => setError(errorMessage(e)));
  }, []);
  if (!data || !progress) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const take = async () => {
    setBusy(true);
    setError(null);
    try {
      setProgress(await playerApi.takeGift());
      newsMayHaveCome();
      onChange?.();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const rules = data.snap.rules;
  const props = { ...data, progress };
  const show = (p: LivePage, has: boolean) => page === p || (!page && has);
  return (
    <div className="stack">
      {error && <Notice kind="error">{error}</Notice>}
      {show("gifts", hasGifts(rules)) && <GiftsView {...props} busy={busy} gameName={gameName} run={run} onTake={() => void take()} />}
      {show("events", hasEvents(rules)) && <EventsView {...props} run={run} onTracks={page && run ? () => run({ type: "tracks" }) : undefined} />}
      {show("tracks", hasTracks(rules)) && <TracksView {...props} />}
      {show("unlocks", hasUnlocks(rules)) && (
        <UnlocksView
          {...props}
          onRedeem={playerApi.redeemCode}
          onOpen={playerApi.openUnlockPack}
          store={playerApi.store}
          onChange={(p) => {
            setProgress(p);
            newsMayHaveCome();
            onChange?.();
          }}
        />
      )}
    </div>
  );
}

/** Today's gift, offered by itself once: when the game opens, or after a match. */
export function GiftOffer({ snap, cards, onChange, gameName }: { gameName?: string; snap: SetupSnapshot; cards: Map<string, Card>; onChange?: () => void }) {
  const [progress, setProgress] = useState<ProgressView | null>(null);
  const [asked, setAsked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const look = useCallback(async () => {
    // A new player is asked about the tutorial first.
    if ((await playerApi.tutorials().catch(() => null))?.offer) return;
    const p = await playerApi.progress().catch(() => null);
    if (p?.live?.login?.ready) {
      setProgress(p);
      setAsked(true);
    }
  }, []);
  useEffect(() => {
    if (asked) return;
    void look();
    return onNews(() => void look());
  }, [asked, look]);
  if (!progress) return null;
  return (
    <Modal title={snap.rules.live?.login?.name || "Daily gifts"} onClose={() => setProgress(null)}>
      {error && <Notice kind="error">{error}</Notice>}
      <GiftsView
        snap={snap}
        cards={cards}
        progress={progress}
        busy={busy}
        untitled
        gameName={gameName}
        onBack={() => setProgress(null)}
        onTake={() => {
          setBusy(true);
          setError(null);
          playerApi
            .takeGift()
            .then((p) => {
              setProgress(p);
              newsMayHaveCome();
              onChange?.();
            })
            .catch((e) => setError(errorMessage(e)))
            .finally(() => setBusy(false));
        }}
      />
      <div className="modal-actions">
        <button type="button" onClick={() => setProgress(null)}>
          {progress.live?.login?.ready ? "Later" : "Close"}
        </button>
      </div>
    </Modal>
  );
}
