// What the versions of a game added, changed and removed, card by card, with
// the creator's notes. Players see it after an update; the Publish screen
// shows the same for what is about to be published.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Ability, Card, SetupSnapshot } from "../api/types";
import { Modal, Notice, formatDate } from "../components/ui";
import { describeAbility } from "../effects/describe";
import { CardFace } from "../render/CardFace";
import type { CardChange, CardChanges, ChangesView, FactChange, VersionChanges } from "./types";

/** Cards of a kind shown before "Show all". */
const FIRST = 24;

export const hasCardChanges = (c: CardChanges) => (c.added?.length ?? 0) + (c.changed?.length ?? 0) + (c.removed?.length ?? 0) > 0;

const abilityText = (a: Ability, snap: SetupSnapshot) => a.text?.trim() || describeAbility(a, { snap, library: [] });

/** The abilities that differ, in words: before and after, or one of them for a gained or lost one. */
export function abilityChanges(c: FactChange, snap: SetupSnapshot): { before: string; after: string }[] {
  const list = (v: unknown) => (Array.isArray(v) ? (v as Ability[]) : []);
  const before = list(c.abilitiesBefore);
  const after = list(c.abilitiesAfter);
  const same = (a: Ability, b: Ability) => JSON.stringify(a) === JSON.stringify(b);
  const out = after.flatMap((a) => {
    const b = before.find((x) => x.id === a.id);
    if (b && same(a, b)) return [];
    return [{ before: b ? abilityText(b, snap) : "", after: abilityText(a, snap) }];
  });
  return [...out, ...before.filter((b) => !after.some((a) => a.id === b.id)).map((b) => ({ before: abilityText(b, snap), after: "" }))];
}

function Change({ label, before, after }: { label: string; before: string; after: string }) {
  // Nothing to put into words, such as a new picture or a value only the rules use.
  if (before === after) return <li>{label}: changed</li>;
  return (
    <li>
      {label}: {before ? <del>{before}</del> : <span className="muted">nothing</span>} <span aria-hidden>→</span>
      <span className="sr-only"> is now </span> {after ? <ins>{after}</ins> : <span className="muted">nothing</span>}
    </li>
  );
}

function ChangedCard({ change, card, snap }: { change: CardChange; card: Card; snap: SetupSnapshot }) {
  return (
    <li className="whats-new-changed" aria-label={card.name}>
      <CardFace card={card} snap={snap} width="100%" />
      <div>
        <strong>{card.name}</strong>
        <ul className="small">
          {change.changes.flatMap((c, i) =>
            c.abilitiesBefore || c.abilitiesAfter
              ? abilityChanges(c, snap).map((a, j) => <Change key={`${i}-${j}`} label={c.label} {...a} />)
              : [<Change key={i} label={c.label} before={c.before} after={c.after} />],
          )}
        </ul>
      </div>
    </li>
  );
}

/** The first of a long list, and a button for the rest. */
function useSome<T>(list: T[]): [T[], React.ReactNode] {
  const [all, setAll] = useState(false);
  if (all || list.length <= FIRST) return [list, null];
  return [
    list.slice(0, FIRST),
    <button key="all" type="button" className="small" onClick={() => setAll(true)}>
      Show all {list.length}
    </button>,
  ];
}

export function CardChangesView({ changes, snap, cards }: { changes: CardChanges; snap: SetupSnapshot; cards: Map<string, Card> }) {
  const known = (id: string) => cards.get(id);
  const [added, moreAdded] = useSome((changes.added ?? []).map(known).filter((c): c is Card => !!c));
  const [changed, moreChanged] = useSome((changes.changed ?? []).filter((c) => cards.has(c.card)));
  const removed = changes.removed ?? [];
  return (
    <>
      {added.length > 0 && (
        <section className="stack tight" aria-label="New cards">
          <h4>
            New cards <span className="muted small">{changes.added!.length}</span>
          </h4>
          <ul className="whats-new-added">
            {added.map((c) => (
              <li key={c.id} aria-label={c.name}>
                <CardFace card={c} snap={snap} width="100%" />
              </li>
            ))}
          </ul>
          {moreAdded && <div>{moreAdded}</div>}
        </section>
      )}
      {changed.length > 0 && (
        <section className="stack tight" aria-label="Changed cards">
          <h4>
            Changed cards <span className="muted small">{changes.changed!.length}</span>
          </h4>
          <ul className="whats-new-list">
            {changed.map((c) => (
              <ChangedCard key={c.card} change={c} card={cards.get(c.card)!} snap={snap} />
            ))}
          </ul>
          {moreChanged && <div>{moreChanged}</div>}
        </section>
      )}
      {removed.length > 0 && (
        <section className="stack tight" aria-label="Removed cards">
          <h4>
            Removed cards <span className="muted small">{removed.length}</span>
          </h4>
          <p>{removed.join(", ")}</p>
        </section>
      )}
    </>
  );
}

function VersionView({ v, snap, cards }: { v: VersionChanges; snap: SetupSnapshot; cards: Map<string, Card> }) {
  const notes = v.notes ?? [];
  return (
    <div className="stack whats-new-version">
      {notes.map((n) => (
        <div key={n.version} className="stack tight">
          {notes.length > 1 && <h4>Version {n.version}</h4>}
          <p className="whats-new-notes">{n.text}</p>
        </div>
      ))}
      <CardChangesView changes={v.cards} snap={snap} cards={cards} />
    </div>
  );
}

/** Every update the player installed, newest open. */
export function WhatsNewView({ versions, snap, cards }: { versions: VersionChanges[]; snap: SetupSnapshot; cards: Map<string, Card> }) {
  if (versions.length === 0) return <p className="muted">Nothing yet. New and changed cards show here after the game updates.</p>;
  return (
    <div className="stack whats-new" aria-label="What's new">
      {versions.map((v, i) => (
        <details key={`${v.version}-${v.at}`} open={i === 0}>
          <summary>
            <strong>Version {v.version}</strong> <span className="small muted">{v.at ? `installed ${formatDate(v.at)}` : ""}</span>
          </summary>
          <VersionView v={v} snap={snap} cards={cards} />
        </details>
      ))}
    </div>
  );
}

/** Shown once after an update, over whatever the game opens on. */
export function WhatsNewDialog({ gameName, v, snap, cards, onClose }: { gameName: string; v: VersionChanges; snap: SetupSnapshot; cards: Map<string, Card>; onClose: () => void }) {
  return (
    <Modal title={`What's new in ${gameName} ${v.version}`} onClose={onClose}>
      <div className="whats-new whats-new-dialog">
        <VersionView v={v} snap={snap} cards={cards} />
      </div>
      <div className="row modal-actions">
        <button type="button" className="primary" onClick={onClose}>
          Continue
        </button>
      </div>
    </Modal>
  );
}

/** Loads the changes with the cards they name. */
export function useWhatsNew(load: () => Promise<ChangesView>) {
  const [data, setData] = useState<{ view: ChangesView; snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = useCallback(async () => {
    try {
      const [view, snap, cards] = await Promise.all([load(), api.getSetup(), api.listCards({})]);
      setData({ view, snap, cards: new Map(cards.map((c) => [c.id, c])) });
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [load]);
  useEffect(() => {
    void run();
  }, [run]);
  return { data, error };
}

export function WhatsNewPage({ load }: { load: () => Promise<ChangesView> }) {
  const { data, error } = useWhatsNew(load);
  if (!data) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  return <WhatsNewView versions={data.view.versions} snap={data.snap} cards={data.cards} />;
}

/** The project's changes since it was last published, as the front end preview's page. */
export async function changesAsPreview(): Promise<ChangesView> {
  const cards = await api.changesSincePublish();
  return { versions: cards && hasCardChanges(cards) ? [{ version: "next", from: "", at: "", cards }] : [], unseen: false };
}
