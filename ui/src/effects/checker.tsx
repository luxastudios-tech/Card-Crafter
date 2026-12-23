// The ability checker: what is probably a mistake in the game's abilities.
// The core does the checking (`engine::advice`); here it is shown beside the
// ability being edited, and for the whole game on the Effects screen. A
// warning the creator calls fine stays away on this computer.
import { createContext, useCallback, useContext, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import { Link } from "react-router-dom";
import { errorMessage, onGameChanged } from "../api/client";
import { Notice, Section } from "../components/ui";
import { onOtherWindow } from "../studio/windows";
import { rulesApi, type CardDraft, type Finding } from "./rulesApi";

// ------------------------------------------------------- what is called fine

const storeKey = (projectId: string) => `cardforge.checker.${projectId}`;
const keyOf = (f: Finding) => JSON.stringify([f.kind, f.place.kind, f.place.id, !!f.place.back, f.abilityId ?? "", f.message]);
const listeners = new Set<() => void>();

function fineText(projectId: string): string {
  try {
    return localStorage.getItem(storeKey(projectId)) ?? "[]";
  } catch {
    return "[]";
  }
}

function readFine(text: string): string[] {
  try {
    const list = JSON.parse(text);
    return Array.isArray(list) ? list.filter((x) => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function useFine(projectId: string) {
  const text = useSyncExternalStore(
    (fn) => {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
    () => fineText(projectId),
  );
  const fine = useMemo(() => new Set(readFine(text)), [text]);
  const keep = useCallback(
    (list: string[]) => {
      try {
        localStorage.setItem(storeKey(projectId), JSON.stringify(list.slice(-500)));
      } catch {
        // Without storage the warning comes back next time.
      }
      for (const l of [...listeners]) l();
    },
    [projectId],
  );
  return {
    isFine: useCallback((f: Finding) => fine.has(keyOf(f)), [fine]),
    callFine: useCallback((f: Finding) => keep([...fine, keyOf(f)]), [fine, keep]),
    showAll: useCallback(() => keep([]), [keep]),
  };
}

// ------------------------------------------------------------ in the editors

interface Shown {
  list: Finding[];
  callFine: (f: Finding) => void;
  /** The card they are about, as it is being edited. */
  draft: CardDraft;
  back?: boolean;
}
const FindingsContext = createContext<Shown | null>(null);

/** Checks pause while the card is being typed. */
const WAIT_MS = 400;

/** What the checker says about the card being edited. */
export function useCardFindings(projectId: string | undefined, active: boolean, draft: CardDraft): Shown {
  const [found, setFound] = useState<Finding[]>([]);
  const { isFine, callFine } = useFine(projectId ?? "");
  const { id, cardTypeId, name, values } = draft;
  useEffect(() => {
    if (!active || !projectId) return;
    let live = true;
    const t = setTimeout(() => {
      // A card half written may not be readable; the save says so.
      rulesApi.checkAbilities({ id, cardTypeId, name, values }).then(
        (l) => live && setFound(l ?? []),
        () => live && setFound([]),
      );
    }, WAIT_MS);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [active, projectId, id, cardTypeId, name, values]);
  const card = useMemo(() => ({ id, cardTypeId, name, values }), [id, cardTypeId, name, values]);
  return useMemo(() => ({ list: found.filter((f) => !isFine(f)), callFine, draft: card }), [found, isFine, callFine, card]);
}

/** The findings about one side of the card, for the editors inside. */
export function FindingsOf({ list, back, children }: { list: Shown; back: boolean; children: ReactNode }) {
  const value = useMemo(() => ({ ...list, back, list: list.list.filter((f) => !!f.place.back === back) }), [list, back]);
  return <FindingsContext.Provider value={value}>{children}</FindingsContext.Provider>;
}

/** The card being edited around an ability, and which side the ability is on. */
export function useEditedCard(): { draft: CardDraft; back: boolean } | null {
  const shown = useContext(FindingsContext);
  return shown && { draft: shown.draft, back: !!shown.back };
}

/** `named` says which ability each is about. */
function FindingList({ list, onFine, named }: { list: Finding[]; onFine: (f: Finding) => void; named?: boolean }) {
  if (list.length === 0) return null;
  return (
    <ul className="plain-list findings" aria-label="Ability checker">
      {list.map((f) => (
        <li key={keyOf(f)} className="small">
          {named && f.ability && <strong>{f.ability}: </strong>}
          <span className="warning-text">{f.message}</span>{" "}
          <button type="button" className="link" title="Don't show this again" onClick={() => onFine(f)}>
            It&apos;s fine
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Below an ability in a list: what the checker says about it. */
export function AbilityFindings({ id }: { id: string }) {
  const shown = useContext(FindingsContext);
  if (!shown) return null;
  return <FindingList list={shown.list.filter((f) => f.abilityId === id)} onFine={shown.callFine} />;
}

/** What it says about the card as a whole. */
export function CardFindings() {
  const shown = useContext(FindingsContext);
  if (!shown) return null;
  return <FindingList list={shown.list.filter((f) => !f.abilityId)} onFine={shown.callFine} />;
}

// ----------------------------------------------------------- the whole game

const PLACES: Record<Finding["place"]["kind"], string> = { card: "Card", cardType: "Card type", keyword: "Keyword", state: "Match-wide state" };

function placeLink({ kind, id }: Finding["place"]): string {
  if (kind === "card") return `/cards/${id}?tab=config`;
  return kind === "state" ? "/setup?tab=rules" : `/setup?tab=${kind}&item=${id}`;
}

export function AbilityCheckerSection({ projectId }: { projectId: string }) {
  const [found, setFound] = useState<Finding[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { isFine, callFine, showAll } = useFine(projectId);
  useEffect(() => {
    if (!projectId) return;
    let live = true;
    const read = () =>
      rulesApi.checkAbilities().then(
        (l) => {
          if (!live) return;
          setFound(l ?? []);
          setError(null);
        },
        (e) => live && setError(errorMessage(e)),
      );
    void read();
    const stop = onGameChanged(() => void read());
    const stopOther = onOtherWindow((c) => c === "data" && void read());
    return () => {
      live = false;
      stop();
      stopOther();
    };
  }, [projectId]);
  const list = (found ?? []).filter((f) => !isFine(f));
  const hidden = (found?.length ?? 0) - list.length;
  // One entry for each card, keyword or type, in the order they were found.
  const groups = new Map<string, Finding[]>();
  for (const f of list) {
    const k = `${f.place.kind} ${f.place.id} ${!!f.place.back}`;
    groups.set(k, [...(groups.get(k) ?? []), f]);
  }
  return (
    <Section title={list.length ? `Ability checker (${list.length})` : "Ability checker"}>
      <p className="muted small">Looks for abilities that can never happen, that find no target, that set each other off forever, and texts that say another number than the card uses.</p>
      {error && <Notice kind="error">{error}</Notice>}
      {!found && !error && <p className="muted">Checking…</p>}
      {found && list.length === 0 && <p>{hidden ? "Nothing else to look at." : "Nothing to look at: every ability makes sense for this game."}</p>}
      {groups.size > 0 && (
        <ul className="plain-list" aria-label="What the checker found">
          {[...groups.values()].map((g) => {
            const { place } = g[0];
            return (
              <li key={keyOf(g[0])} className="finding-group">
                <Link to={placeLink(place)}>{place.name || "Unnamed"}</Link>{" "}
                <span className="muted small">
                  {PLACES[place.kind]}
                  {place.back ? ", other side" : ""}
                </span>
                <FindingList named list={g} onFine={callFine} />
              </li>
            );
          })}
        </ul>
      )}
      {hidden > 0 && (
        <p className="muted small">
          {hidden} called fine.{" "}
          <button type="button" className="link" onClick={showAll}>
            Show {hidden === 1 ? "it" : "them"} again
          </button>
        </p>
      )}
    </Section>
  );
}
