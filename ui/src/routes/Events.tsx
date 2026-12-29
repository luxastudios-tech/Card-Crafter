// The Events page: what brings players of the published game back. Events
// that switch their currency, goods, quests and campaigns together, a
// calendar of daily gifts, and reward tracks.
import { useCallback, useEffect, useMemo, useState } from "react";
import { Link, Navigate, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, Deck, FrontAction, FrontEnd, GameRules, SetupSnapshot } from "../api/types";
import { tidyCampaigns } from "../campaigns/model";
import { useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { actionsOf, startScreen, withButton } from "../frontend/model";
import { EventEditor, EventYear } from "../live/EventEditor";
import { PreviewButton } from "../live/PreviewButton";
import { LoginEditor, TrackList } from "../live/TrackEditors";
import { MAX_EVENTS, duplicateEvent, hasEvents, hasGifts, hasLive, hasTracks, hasUnlocks, newEvent, readyEvent, removeEvent, tidyLive, withLive } from "../live/model";
import { CodeList, UnlockPackList } from "../live/UnlockEditors";
import { UnlocksView } from "../live/UnlocksView";
import { pretendOpen, pretendRedeem } from "../live/unlocks";
import { EventsView, GiftsView, TracksView } from "../live/views";
import { tidyPacks } from "../packs/tidy";
import { tidyProgression } from "../progression/goals";
import type { ProgressView } from "../progression/goalTypes";
import { EventDays, today, upcoming, whenText } from "../shop/dates";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";
import { useDraft } from "../studio/useDraft";

/** The parts of the rules an event reaches into. */
const PARTS = ["live", "campaigns", "packs", "progression", "frontEnd"] as const;
type Doc = Pick<GameRules, (typeof PARTS)[number]>;
const docOf = (r: GameRules): Doc => ({ live: r.live, campaigns: r.campaigns, packs: r.packs, progression: r.progression, frontEnd: r.frontEnd });
const written = (d: Doc): Doc => ({ live: tidyLive(d.live), campaigns: tidyCampaigns(d.campaigns), packs: d.packs && tidyPacks(d.packs), progression: tidyProgression(d.progression), frontEnd: d.frontEnd });

type Tab = "events" | "gifts" | "tracks" | "codes" | "unlockPacks" | "player";
const TABS: [Tab, string][] = [
  ["events", "Events"],
  ["gifts", "Daily gifts"],
  ["tracks", "Reward tracks"],
  ["codes", "Bonus codes"],
  ["unlockPacks", "Unlock Packs"],
  ["player", "As a player"],
];

export function Events() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const { doc, commit, reset, undo, redo, canUndo, canRedo } = useDraft<Doc>({});
  const [params] = useSearchParams();
  const [tab, setTab] = useState<Tab>(() => TABS.find(([id]) => id === params.get("tab"))?.[0] ?? "events");
  const [at, setAt] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const [s, c, a, d] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets(), api.listDecks()]);
    setSnap(s);
    setCards([...c].sort((x, y) => x.name.localeCompare(y.name)));
    setAssets(a);
    setDecks(d);
    reset(docOf(s.rules));
  }, [reset]);
  useEffect(() => {
    void load().catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [load]);

  const images = useMemo(() => assets.filter((a) => a.mime.startsWith("image/")), [assets]);
  const now = useMemo<SetupSnapshot | null>(() => snap && { ...snap, rules: { ...snap.rules, ...doc } }, [snap, doc]);
  const dirty = !!snap && JSON.stringify(written(doc)) !== JSON.stringify(written(docOf(snap.rules)));
  useUnsaved(dirty);
  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !now) return <p className="muted">{status?.text ?? "Loading…"}</p>;
  const readOnly = project.readOnly;
  const rules = now.rules;
  const events = rules.live?.events ?? [];
  const event = events.find((e) => e.id === at) ?? events[0];
  const onRules = (r: GameRules) => commit(docOf(r));
  const add = (e: ReturnType<typeof newEvent>) => {
    onRules(withLive(rules, { events: [...events, e] }));
    setAt(e.id);
  };

  async function save() {
    setBusy(true);
    setStatus(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const next: GameRules = { ...(await api.getSetup()).rules };
      const parts = written(doc);
      for (const k of PARTS) {
        if (parts[k]) Object.assign(next, { [k]: parts[k] });
        else delete next[k];
      }
      await api.saveRules(next);
      await load();
      setStatus({ kind: "success", text: "Events saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  // A designed front end needs a button to these pages.
  const there = new Set(actionsOf(doc.frontEnd).map((a) => a.type));
  const start = doc.frontEnd?.enabled && !doc.frontEnd.hub?.enabled ? startScreen(doc.frontEnd) : undefined;
  const missing = (
    [
      [hasEvents(rules), "Events", { type: "events" }],
      [hasGifts(rules), "Daily gifts", { type: "gifts" }],
      [hasTracks(rules), "Reward track", { type: "tracks" }],
      [hasUnlocks(rules), "Codes and Unlock Packs", { type: "unlocks" }],
    ] as [boolean, string, FrontAction][]
  ).filter(([has, , a]) => start && has && !there.has(a.type));

  return (
    <EventDays.Provider value={rules.live}>
      <PageHeader
        title="Events"
        subtitle="Give players a reason to come back: events that switch everything they need on and off together, a gift for each day, tracks of prizes to climb, bonus codes, and Unlock Packs full of rewards. All of it follows the player's own clock and works offline."
        actions={
          <>
            <PreviewButton unsaved={dirty} day={event && upcoming(event.dates)?.from && upcoming(event.dates)!.from! > today() ? upcoming(event.dates)!.from : undefined} />
            <button type="button" disabled={!canUndo} onClick={undo}>
              Undo
            </button>
            <button type="button" disabled={!canRedo} onClick={redo}>
              Redo
            </button>
            <button type="button" className="primary" disabled={busy || readOnly || !dirty} onClick={() => void save()}>
              Save changes
            </button>
          </>
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      {missing.length > 0 && (
        <Notice>
          No button of your front end leads to{" "}
          {missing.map(([, label, action]) => (
            <button key={label} type="button" className="small" disabled={readOnly} onClick={() => commit({ ...doc, frontEnd: withButton(doc.frontEnd!, label, action) })}>
              {label}: add one
            </button>
          ))}
        </Notice>
      )}
      <div className="segmented" role="group" aria-label="Events sections">
        {TABS.map(([id, label]) => (
          <button key={id} type="button" aria-pressed={tab === id} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>
      {tab === "events" && (
        <div className="stack">
          {events.length > 0 && (
            <section className="panel">
              <EventYear events={events} onPick={setAt} />
            </section>
          )}
          <div className="live-studio">
            <div className="stack tight">
              {events.map((e) => (
                <button key={e.id} type="button" className="live-pick" aria-pressed={e.id === event?.id} onClick={() => setAt(e.id)}>
                  {e.name || "No name"}
                  <small>{whenText(e.dates) ?? "No days yet"}</small>
                </button>
              ))}
              <button
                type="button"
                className={events.length ? undefined : "primary"}
                disabled={readOnly || events.length >= MAX_EVENTS}
                onClick={() => {
                  const r = readyEvent(rules);
                  onRules(r.rules);
                  setAt(r.id);
                }}
              >
                Add a ready-made event
              </button>
              <button type="button" disabled={readOnly || events.length >= MAX_EVENTS} onClick={() => add(newEvent(events.length))}>
                Add an empty event
              </button>
            </div>
            {event ? (
              <section className="panel">
                <EventEditor key={event.id} event={event} snap={now} cards={cards} decks={decks} images={images} disabled={readOnly} onRules={onRules} onDelete={() => setDeleting(true)} onDuplicate={() => add(duplicateEvent(event))} />
              </section>
            ) : (
              <p className="muted">An event has a name, days and a banner, and holds whatever else belongs to it: its own currency, things in the shop, quests, campaigns and prizes. A ready-made one comes with a currency, three quests and a track of prizes, all for you to change.</p>
            )}
          </div>
        </div>
      )}
      {tab === "gifts" && (
        <section className="panel">
          <LoginEditor value={rules.live?.login} snap={now} cards={cards} disabled={readOnly} onChange={(login) => onRules(withLive(rules, { login }))} />
          {hasGifts(rules) && (
            <p>
              <Link to="/front-end?tab=gifts">Design the page players see</Link>
              {dirty && <span className="small muted"> Save your changes first.</span>}
            </p>
          )}
        </section>
      )}
      {tab === "tracks" && (
        <section className="panel">
          <TrackList snap={now} cards={cards} disabled={readOnly} onRules={onRules} />
        </section>
      )}
      {tab === "codes" && <CodeList snap={now} cards={cards} disabled={readOnly} onRules={onRules} />}
      {tab === "unlockPacks" && <UnlockPackList snap={now} cards={cards} images={images} disabled={readOnly} onRules={onRules} />}
      {tab === "player" && (dirty ? <p className="muted">Save your changes to see them as a player would.</p> : <LivePreview />)}
      {deleting && event && (
        <ConfirmDialog
          title="Delete the event"
          message={`Delete ${event.name}? Its currency, goods and campaigns stay in the game and are there all the time. Undo brings the event back until you leave this screen.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setDeleting(false)}
          onConfirm={() => {
            onRules(removeEvent(rules, event.id));
            setDeleting(false);
          }}
        />
      )}
    </EventDays.Provider>
  );
}

/** What a new player sees today, from the saved game. */
export function LivePreview({ page, run, front }: { run?: (a: FrontAction) => void; /** The front end with its unsaved changes. */ front?: FrontEnd; page?: "events" | "gifts" | "tracks" | "unlocks" }) {
  const { project } = useApp();
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Map<string, Card>; progress: ProgressView } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void Promise.all([api.getSetup(), api.listCards({}), api.sampleProgress()])
      .then(([snap, c, progress]) => setData({ snap, cards: new Map(c.map((x) => [x.id, x])), progress }))
      .catch((e) => setError(errorMessage(e)));
  }, []);
  if (!data) return <p className="muted">{error ?? "Loading…"}</p>;
  const all = !page;
  const rules = data.snap.rules;
  if (all && !hasLive(rules)) return <p className="muted">Add an event, daily gifts, a reward track, a bonus code or an Unlock Pack first.</p>;
  return (
    <div className="stack">
      {(page === "events" || (all && hasEvents(rules))) && <EventsView {...data} />}
      {(page === "gifts" || (all && hasGifts(rules))) && <GiftsView {...data} snap={front ? { ...data.snap, rules: { ...rules, frontEnd: front } } : data.snap} gameName={project?.summary.name} run={run} />}
      {(page === "tracks" || (all && hasTracks(rules))) && <TracksView {...data} />}
      {(page === "unlocks" || (all && hasUnlocks(rules))) && <UnlocksPreview {...data} />}
    </div>
  );
}

/** Codes work and packs open, with one of each to try, and nobody gets anything. */
function UnlocksPreview({ snap, cards, progress }: { snap: SetupSnapshot; cards: Map<string, Card>; progress: ProgressView }) {
  const [me, setMe] = useState<ProgressView>(() => ({ ...progress, unlocks: Object.fromEntries((snap.rules.live?.unlockPacks ?? []).map((p) => [p.id, 1])) }));
  return <UnlocksView snap={snap} cards={cards} progress={me} onRedeem={async (code) => pretendRedeem(snap.rules, me, code)} onOpen={async (id) => pretendOpen(snap.rules, me, id)} onChange={setMe} />;
}
