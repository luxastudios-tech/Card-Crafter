// Sealed & draft test: run the game's sealed and draft events the way a
// player of the published game would. The engine opens the packs, runs the
// computer drafters and checks the deck, as in CardForge Player; the event
// lives only on this screen (and in this browser's storage, so it survives
// switching screens) and never changes the project.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, LimitedTest as TestEvent, LimitedView, SetupSnapshot } from "../api/types";
import { Notice, PageHeader } from "../components/ui";
import { LimitedScreen } from "../limited/LimitedScreen";
import { useApp } from "../state/AppContext";

const storageKey = (projectId: string) => `limited-test:${projectId}`;

function loadEvent(projectId: string): unknown {
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    return raw ? (JSON.parse(raw) as unknown) : null;
  } catch {
    return null;
  }
}

function storeEvent(projectId: string, event: unknown) {
  try {
    if (event === null) localStorage.removeItem(storageKey(projectId));
    else localStorage.setItem(storageKey(projectId), JSON.stringify(event));
  } catch {
    // Storage full or off: the test still works, it just starts over next time.
  }
}

export function LimitedTest() {
  const { project } = useApp();
  const navigate = useNavigate();
  const projectId = project?.summary.id ?? "";
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [event, setEvent] = useState<unknown>(null);
  const [view, setView] = useState<LimitedView | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const keep = useCallback(
    (t: TestEvent | null) => {
      setEvent(t?.event ?? null);
      setView(t?.view ?? null);
      storeEvent(projectId, t?.event ?? null);
      return t?.view ?? null;
    },
    [projectId],
  );

  useEffect(() => {
    if (!projectId) return;
    void (async () => {
      try {
        const [s, c] = await Promise.all([api.getSetup(), api.listCards({})]);
        setSnap(s);
        setCards(c);
        const saved = loadEvent(projectId);
        if (saved) {
          try {
            keep(await api.testLimitedView(saved));
          } catch {
            // An event from an older version, or one that no longer reads: start over.
            keep(null);
          }
        }
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setLoaded(true);
      }
    })();
  }, [projectId, keep]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!loaded || !snap) return <p className="muted">{error ?? "Loading…"}</p>;
  const l = snap.rules.packs?.limited;
  const on = !!(l?.sealed?.enabled || l?.draft?.enabled);

  return (
    <div className="stack">
      <PageHeader
        title="Sealed & draft test"
        subtitle="Run your sealed and draft events the way a player of the published game would: open or draft the packs, build a deck from them and play the computer rivals. Nothing changes in your project."
        actions={
          <Link className="button-link" to="/packs">
            Sealed and draft settings
          </Link>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {!on && !view ? (
        <Notice kind="info">
          This game has no sealed or draft events yet. Turn them on under <Link to="/packs">Card packs</Link>, Sealed and draft.
        </Notice>
      ) : (
        <>
          <p className="small muted" aria-label="Test note">
            Uses the saved settings. Matches open in <Link to="/game">Game Studio</Link>, like a normal match against the computer.
          </p>
          <LimitedScreen
            snap={snap}
            cards={cards}
            view={view}
            onView={setView}
            backend={{
              start: async (mode) => keep(await api.testLimitedStart(mode))!,
              pick: async (id) => keep(await api.testLimitedPick(event, id))!,
              saveDeck: async (cs, leaderId, auto) => keep(await api.testLimitedSaveDeck(event, cs, leaderId, auto))!,
              end: async () => {
                keep(null);
              },
              play: async (rival, level) => {
                await api.startLimitedTestMatch(event, rival, level, "");
                navigate("/game");
              },
            }}
          />
        </>
      )}
    </div>
  );
}
