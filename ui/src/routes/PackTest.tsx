// Pack test: open the project's card packs the way a player of the published
// game would, with a pretend collection that starts from the cards unlocked
// by default. Packs are opened by the same engine code as Homebrew Player;
// the collection lives only on this screen (and in this browser's storage,
// so it survives switching screens) and never changes the project.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, PackStatus, SetupSnapshot, TestCollection } from "../api/types";
import { Notice, PageHeader } from "../components/ui";
import { PacksScreen } from "../packs/PacksScreen";
import { packRules } from "../packs/model";
import { printKey } from "../render/versions";
import { useApp } from "../state/AppContext";

const EMPTY: TestCollection = { cards: {}, packsOpened: 0 };
const storageKey = (projectId: string) => `pack-test:${projectId}`;

export function loadTestCollection(projectId: string): TestCollection {
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    if (!raw) return EMPTY;
    const v = JSON.parse(raw) as Partial<TestCollection>;
    const cards: Record<string, number> = {};
    for (const [id, n] of Object.entries(v.cards ?? {})) {
      if (typeof n === "number" && n > 0) cards[id] = Math.floor(n);
    }
    const foils: Record<string, Record<string, number>> = {};
    for (const [id, kinds] of Object.entries(v.foils ?? {})) {
      if (!kinds || typeof kinds !== "object") continue;
      const clean: Record<string, number> = {};
      for (const [k, n] of Object.entries(kinds)) if (typeof n === "number" && n > 0) clean[k] = Math.floor(n);
      if (Object.keys(clean).length) foils[id] = clean;
    }
    const guarantees: Record<string, Record<string, number>> = {};
    for (const [id, since] of Object.entries(v.guarantees ?? {})) {
      if (!since || typeof since !== "object") continue;
      const clean: Record<string, number> = {};
      for (const [k, n] of Object.entries(since)) if (typeof n === "number" && n > 0) clean[k] = Math.floor(n);
      if (Object.keys(clean).length) guarantees[id] = clean;
    }
    return {
      cards,
      ...(Object.keys(foils).length ? { foils } : {}),
      ...(Object.keys(guarantees).length ? { guarantees } : {}),
      ...(typeof v.dust === "number" && v.dust > 0 ? { dust: Math.floor(v.dust) } : {}),
      packsOpened: typeof v.packsOpened === "number" && v.packsOpened > 0 ? Math.floor(v.packsOpened) : 0,
    };
  } catch {
    return EMPTY;
  }
}

function storeTestCollection(projectId: string, c: TestCollection) {
  try {
    localStorage.setItem(storageKey(projectId), JSON.stringify(c));
  } catch {
    // Storage full or off: the test still works, it just starts over next time.
  }
}

export function PackTest() {
  const { project } = useApp();
  const projectId = project?.summary.id ?? "";
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [collection, setCollection] = useState<TestCollection>(() => (projectId ? loadTestCollection(projectId) : EMPTY));
  const [status, setStatus] = useState<PackStatus | null>(null);
  /** Remounts the screen on Start over so open dialogs and filters reset. */
  const [round, setRound] = useState(0);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c] = await Promise.all([api.getSetup(), api.listCards({})]);
      setSnap(s);
      setCards(c);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  // The project can arrive after the first render: read its saved test collection then.
  useEffect(() => {
    if (projectId) setCollection(loadTestCollection(projectId));
  }, [projectId]);

  useEffect(() => {
    if (!projectId) return;
    let live = true;
    api
      .testPackStatus(collection)
      .then((st) => live && setStatus(st))
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
  }, [projectId, collection]);

  const update = (next: TestCollection) => {
    setCollection(next);
    storeTestCollection(projectId, next);
  };

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !status) return <p className="muted">{error ?? "Loading…"}</p>;

  const rules = packRules(snap);
  const packs = rules.packs ?? [];

  return (
    <div className="stack">
      <PageHeader
        title="Pack test"
        subtitle="Open your card packs the way a player of the published game would. You start with the cards unlocked by default, and what you pull is kept here only: nothing changes in your project."
        actions={
          <>
            <Link className="button-link" to="/packs">
              Card pack settings
            </Link>
            <button
              type="button"
              disabled={collection.packsOpened === 0}
              title="Forget every pulled card and start again like a new player"
              onClick={() => {
                update(EMPTY);
                setRound((r) => r + 1);
              }}
            >
              Start over
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {!rules.enabled ? (
        <Notice kind="info">
          Card packs are off for this game, so players have every card and see no Packs screen. Turn them on under <Link to="/packs">Card packs</Link> to test them here.
        </Notice>
      ) : (
        <>
          {packs.length === 0 && (
            <Notice kind="info">
              This game has no packs yet. Make one under <Link to="/packs">Card packs</Link>.
            </Notice>
          )}
          <p className="small muted" aria-label="Pack test note">
            Uses the saved card pack settings. Unsaved changes on the Card packs screen are not included.
          </p>
          <PacksScreen
            key={round}
            snap={snap}
            cards={cards}
            status={status}
            collectionTitle="Test collection"
            openPacks={async (packId, count) => {
              const o = await api.testOpenPacks(collection, packId, count);
              const next: TestCollection = { cards: { ...collection.cards }, packsOpened: collection.packsOpened + count };
              const foils = { ...(collection.foils ?? {}) };
              for (const c of o.cards) {
                next.cards[c.cardId] = c.pulled;
                const print = printKey(c.version, c.foil);
                if (print) foils[c.cardId] = { ...(foils[c.cardId] ?? {}), [print]: (foils[c.cardId]?.[print] ?? 0) + 1 };
              }
              if (Object.keys(foils).length) next.foils = foils;
              if (collection.dust) next.dust = collection.dust;
              for (const g of o.status.guarantees ?? []) {
                if (g.since > 0) next.guarantees = { ...next.guarantees, [g.packId]: { ...next.guarantees?.[g.packId], [g.guaranteeId]: g.since } };
              }
              update(next);
              setStatus(o.status);
              return o;
            }}
            craft={async (action) => {
              const r = await api.testCraft(collection, action);
              if (r.collection) update(r.collection);
              setStatus(r.status);
              return r;
            }}
          />
        </>
      )}
    </div>
  );
}
