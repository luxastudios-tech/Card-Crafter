// The scenario editor: a board drawn zone by zone. Cards are added to a zone
// from a picker; clicking one opens its settings (tapped, counters, values,
// what it is attached to). Players' amounts, decks and the turn the match
// starts in are set above it.
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, Navigate, useNavigate, useParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { ANY_ELEMENT, colorlessName, type Card, type Deck, type SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice, PageHeader, Section } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { PuzzleSection } from "../puzzles/PuzzleSection";
import { TutorialSection } from "../tutorials/TutorialSection";
import { matchSides } from "../render/back";
import { useUnsaved } from "../studio/unsaved";
import { CardPicker } from "../scenarios/CardPicker";
import { PlaceFields, placeText } from "../scenarios/PlaceFields";
import {
  addCard,
  attach,
  bringsDeck,
  cardsAt,
  countAt,
  hasAttached,
  hostsFor,
  missingCards,
  places,
  playerOf,
  removeCard,
  setCard,
  setPlayer,
  shiftCard,
  tidy,
  type Place,
  type Scenario,
  type ScenarioCard,
  type ScenarioData,
} from "../scenarios/model";
import { useApp } from "../state/AppContext";
import { termFor } from "../table/terms";
import { leaderLabel, playerName } from "./TestBench";

/** A whole number, or nothing (the box is empty). */
function NumberBox({ label, value, placeholder, onChange, min, disabled, children }: { label: string; value: number | undefined; placeholder?: string; onChange: (n: number | undefined) => void; min?: number; disabled?: boolean; children?: ReactNode }) {
  return (
    <label>
      {children ?? label}
      <input
        type="number"
        className="scenario-number"
        aria-label={label}
        value={value ?? ""}
        placeholder={placeholder}
        min={min}
        step={1}
        disabled={disabled}
        onChange={(e) => {
          const n = e.target.value === "" ? undefined : Math.trunc(Number(e.target.value));
          onChange(n === undefined || Number.isNaN(n) ? undefined : min === undefined ? n : Math.max(min, n));
        }}
      />
    </label>
  );
}

/** Set one entry of a small table of numbers, or take it out. */
function withEntry<T>(table: Record<string, T> | undefined, key: string, value: T | undefined): Record<string, T> {
  const next = { ...(table ?? {}) };
  if (value === undefined) delete next[key];
  else next[key] = value;
  return next;
}

function PlacedCard({ c, index, d, snap, cards, selected, onSelect }: { c: ScenarioCard; index: number; d: ScenarioData; snap: SetupSnapshot; cards: Map<string, Card>; selected: boolean; onSelect: () => void }) {
  const face = matchSides(c.cardId, cards, snap).face;
  const name = face?.name ?? "Card no longer in the game";
  const shown = face && c.values ? { ...face, values: { ...face.values, ...c.values } } : face;
  const copies = c.copies ?? 1;
  const host = c.attachedTo === undefined ? undefined : d.cards?.find((x) => x.key === c.attachedTo);
  return (
    <li>
      <button type="button" className={`bench-card scenario-card ${selected ? "selected" : ""} ${c.tapped ? "tapped" : ""}`} data-card={index} aria-label={`${name}${copies > 1 ? ` (${copies} copies)` : ""}`} aria-pressed={selected} onClick={onSelect}>
        {shown ? <CardFace card={shown} snap={snap} fallback={<span className="bench-card-text">{name}</span>} /> : <span className="bench-card-text danger-text">Missing</span>}
        <span className="bench-card-caption small">
          {name}
          {copies > 1 && <span className="badge">×{copies}</span>}
          {c.leader && <span className="badge good">{leaderLabel(snap)}</span>}
          {c.tapped && <span className="badge">{termFor(snap.rules.terms, "tapped").toLowerCase()}</span>}
          {c.faceDown && <span className="badge">{termFor(snap.rules.terms, "faceDown").toLowerCase()}</span>}
          {c.token && <span className="badge">token</span>}
          {placeText(c, snap) && <span className="badge">{placeText(c, snap)}</span>}
          {Object.entries(c.counters ?? {}).map(([k, n]) => (
            <span key={k} className="badge">
              {k} {n}
            </span>
          ))}
          {Object.keys(c.values ?? {}).length + (c.changes?.length ?? 0) > 0 && <span className="badge warning">changed</span>}
          {host && <span className="badge">on {matchSides(host.cardId, cards, snap).face?.name ?? "a card"}</span>}
        </span>
      </button>
    </li>
  );
}

function CardSettings({ d, i, at, snap, cards, disabled, onChange, onSelect }: { d: ScenarioData; i: number; at: Place; snap: SetupSnapshot; cards: Map<string, Card>; disabled: boolean; onChange: (d: ScenarioData) => void; onSelect: (i: number | null) => void }) {
  const c = d.cards![i];
  const [counter, setCounter] = useState("");
  const face = matchSides(c.cardId, cards, snap).face;
  const set = (patch: Partial<ScenarioCard>) => onChange(setCard(d, i, patch));
  const fields = (snap.cardTypes.find((t) => t.id === face?.cardTypeId)?.data.fields ?? []).filter((f) => f.kind === "number");
  const other = Object.keys(c.values ?? {}).filter((k) => !fields.some((f) => f.id === k));
  const player = c.player ?? 0;
  const players = Array.from({ length: snap.rules.players }, (_, p) => p);
  const here = cardsAt(d, at);
  const single = (c.copies ?? 1) === 1;
  const kept = (c.changes?.length ?? 0) + other.length;
  const nameOf = (n: number) => `${matchSides(d.cards![n].cardId, cards, snap).face?.name ?? "Card"} (${whereText(d.cards![n], snap)})`;
  const hostIndex = c.attachedTo === undefined ? -1 : d.cards!.findIndex((x) => x.key === c.attachedTo);
  return (
    <div className="stack" aria-label="Card settings">
      <div className="row">
        <h3 className="grow">{face?.name ?? "Card no longer in the game"}</h3>
        <button type="button" className="link" onClick={() => onSelect(null)}>
          Close
        </button>
      </div>
      <div className="row wrap">
        <button
          type="button"
          disabled={disabled || here.indexOf(i) <= 0}
          onClick={() => {
            const r = shiftCard(d, i, -1, at);
            onChange(r.data);
            onSelect(r.index);
          }}
        >
          {at.zone.role === "deck" ? "Closer to the top" : "Earlier"}
        </button>
        <button
          type="button"
          disabled={disabled || here.indexOf(i) === here.length - 1}
          onClick={() => {
            const r = shiftCard(d, i, 1, at);
            onChange(r.data);
            onSelect(r.index);
          }}
        >
          {at.zone.role === "deck" ? "Closer to the bottom" : "Later"}
        </button>
        <button
          type="button"
          className="danger-text"
          disabled={disabled}
          onClick={() => {
            onChange(removeCard(d, i));
            onSelect(null);
          }}
        >
          Remove
        </button>
      </div>
      <label>
        Where
        <select
          aria-label="Where"
          disabled={disabled || hostIndex >= 0}
          value={`${player}|${c.zone}`}
          onChange={(e) => {
            const [p, zone] = [Number(e.target.value.split("|")[0]), e.target.value.split("|").slice(1).join("|")];
            set({ player: p, zone, place: undefined, owner: c.owner === p ? undefined : c.owner, controller: c.controller === p ? undefined : c.controller });
          }}
        >
          {places(snap).flatMap((x) =>
            (x.player === null ? players : [x.player]).map((p) => (
              <option key={`${p}|${x.zone.id}`} value={`${p}|${x.zone.id}`}>
                {x.player === null ? `${x.zone.name} (${playerName(p)}'s card)` : `${playerName(p)}'s ${x.zone.name}`}
              </option>
            )),
          )}
        </select>
      </label>
      <NumberBox label="Copies" min={1} value={c.copies ?? 1} disabled={disabled || hasAttached(d, c) || c.leader} onChange={(n) => set({ copies: n ?? 1, ...((n ?? 1) > 1 ? { key: undefined, place: undefined } : {}) })} />
      <div className="row wrap">
        <label className="check">
          <input type="checkbox" checked={!!c.tapped} disabled={disabled} onChange={(e) => set({ tapped: e.target.checked })} />
          {termFor(snap.rules.terms, "tapped")}
        </label>
        <label className="check">
          <input type="checkbox" checked={!!c.faceDown} disabled={disabled} onChange={(e) => set({ faceDown: e.target.checked })} />
          {termFor(snap.rules.terms, "faceDown")}
        </label>
        <label className="check">
          <input type="checkbox" checked={!!c.token} disabled={disabled} onChange={(e) => set({ token: e.target.checked })} />
          Token
        </label>
        {snap.rules.deck.leader && (
          <label className="check">
            <input
              type="checkbox"
              checked={!!c.leader}
              disabled={disabled || !single}
              onChange={(e) => {
                const owner = c.owner ?? player;
                // One leader each: this one takes the place of another.
                onChange({ ...d, cards: d.cards!.map((x, n) => (n === i ? { ...x, leader: e.target.checked } : e.target.checked && x.leader && (x.owner ?? x.player ?? 0) === owner ? { ...x, leader: false } : x)) });
              }}
            />
            {leaderLabel(snap)}
          </label>
        )}
      </div>
      <PlaceFields c={c} cards={d.cards!} at={at} typeId={face?.cardTypeId} snap={snap} disabled={disabled} onChange={set} />
      {fields.length > 0 && (
        <fieldset className="scenario-values">
          <legend>Values on the board</legend>
          <div className="row wrap">
            {fields.map((f) => {
              const v = c.values?.[f.id];
              const printed = face?.values[f.id];
              return <NumberBox key={f.id} label={f.label} disabled={disabled} value={typeof v === "number" ? v : undefined} placeholder={typeof printed === "number" ? String(printed) : "printed"} onChange={(n) => set({ values: withEntry(c.values, f.id, n) })} />;
            })}
          </div>
          <p className="muted small">Leave a box empty to use what the card says. A damaged card is one with less than its printed amount.</p>
        </fieldset>
      )}
      <fieldset className="scenario-values">
        <legend>Counters</legend>
        <div className="row wrap">
          {Object.entries(c.counters ?? {}).map(([k, n]) => (
            <span key={k} className="row">
              <NumberBox label={k} value={n} disabled={disabled} onChange={(v) => set({ counters: { ...c.counters, [k]: v ?? 0 } })} />
              <button type="button" className="link" disabled={disabled} aria-label={`Remove ${k} counters`} onClick={() => set({ counters: withEntry(c.counters, k, undefined) })}>
                Remove
              </button>
            </span>
          ))}
        </div>
        <form
          className="row"
          onSubmit={(e) => {
            e.preventDefault();
            const k = counter.trim();
            if (k && !(k in (c.counters ?? {}))) set({ counters: { ...c.counters, [k]: 1 } });
            setCounter("");
          }}
        >
          <input aria-label="New counter name" placeholder="Counter name" maxLength={60} value={counter} disabled={disabled} onChange={(e) => setCounter(e.target.value)} />
          <button type="submit" disabled={disabled || !counter.trim()}>
            Add
          </button>
        </form>
      </fieldset>
      <label>
        Attached to
        <select aria-label="Attached to" disabled={disabled} value={hostIndex} onChange={(e) => onChange(attach(d, i, Number(e.target.value) < 0 ? null : Number(e.target.value)))}>
          <option value={-1}>Nothing</option>
          {hostsFor(d, i).map((n) => (
            <option key={n} value={n}>
              {nameOf(n)}
            </option>
          ))}
        </select>
      </label>
      {players.length > 1 && (
        <div className="row wrap">
          <label>
            Owned by
            <select aria-label="Owned by" disabled={disabled} value={c.owner ?? player} onChange={(e) => set({ owner: Number(e.target.value) === player ? undefined : Number(e.target.value), leader: false })}>
              {players.map((p) => (
                <option key={p} value={p}>
                  {playerName(p)}
                </option>
              ))}
            </select>
          </label>
          <label>
            Controlled by
            <select aria-label="Controlled by" disabled={disabled} value={c.controller ?? player} onChange={(e) => set({ controller: Number(e.target.value) === player ? undefined : Number(e.target.value), controlBase: undefined })}>
              {players.map((p) => (
                <option key={p} value={p}>
                  {playerName(p)}
                </option>
              ))}
            </select>
          </label>
        </div>
      )}
      {kept > 0 && (
        <p className="small">
          Keeps {kept} {kept === 1 ? "change" : "changes"} effects made to it in the match it was saved from.{" "}
          <button type="button" className="link" disabled={disabled} onClick={() => set({ changes: undefined, values: Object.fromEntries(Object.entries(c.values ?? {}).filter(([k]) => !other.includes(k))) })}>
            Remove {kept === 1 ? "it" : "them"}
          </button>
        </p>
      )}
    </div>
  );
}

function whereText(c: ScenarioCard, snap: SetupSnapshot): string {
  const z = snap.rules.zones.find((x) => x.id === c.zone);
  return z?.shared ? z.name : `${playerName(c.player ?? 0)}'s ${z?.name ?? c.zone}`;
}

export function ScenarioEditor() {
  const { id } = useParams();
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [saved, setSaved] = useState<{ name: string; data: ScenarioData } | null>(null);
  const [name, setName] = useState("");
  const [data, setData] = useState<ScenarioData | null>(null);
  const [picking, setPicking] = useState<Place | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);

  const load = useCallback(async () => {
    try {
      const [s, c, ds] = await Promise.all([api.getSetup(), api.listCards({}), api.listDecks()]);
      setCards([...c].sort((a, b) => a.name.localeCompare(b.name)));
      setDecks(ds);
      const found = (s.scenarios as Scenario[]).find((x) => x.id === id);
      if (found) {
        setSaved({ name: found.name, data: found.data });
        setName(found.name);
        setData(found.data);
      }
      setSnap(s);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [id]);
  useEffect(() => {
    if (project) void load();
  }, [project, load]);

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const dirty = saved !== null && data !== null && (name !== saved.name || JSON.stringify(tidy(data)) !== JSON.stringify(tidy(saved.data)));
  useUnsaved(dirty);
  useEffect(() => {
    if (!dirty) return;
    const warn = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  if (!data || !saved) {
    return (
      <>
        <PageHeader title="Scenarios" />
        <Notice kind="error">This scenario no longer exists.</Notice>
        <Link to="/scenarios">Back to Scenarios</Link>
      </>
    );
  }
  const readOnly = project.readOnly;
  const rules = snap.rules;
  const players = Array.from({ length: rules.players }, (_, p) => p);
  const change = (d: ScenarioData) => {
    setMessage(null);
    setData(d);
  };
  const set = (patch: Partial<ScenarioData>) => change({ ...data, ...patch });
  const gone = missingCards(data, cardMap);
  const reads = !!data.puzzle || !!data.tutorial;
  const board = places(snap);
  const chosen = selected !== null && data.cards?.[selected] ? selected : null;
  const chosenPlace = chosen === null ? undefined : board.find((b) => cardsAt(data, b).includes(chosen));
  const deckZone = rules.zones.find((z) => z.role === "deck");
  const primary = decks.filter((x) => x.kind !== "secondary");

  async function save(): Promise<boolean> {
    if (!data || !id) return false;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const clean = tidy(data);
      await api.saveSetupItem("scenario", { id, name: name.trim(), data: clean });
      setSaved({ name: name.trim(), data: clean });
      setName(name.trim());
      setMessage("Saved.");
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    } finally {
      setBusy(false);
    }
  }
  const test = async () => {
    if ((dirty && !readOnly && !(await save())) || !id) return;
    navigate(`/bench?scenario=${id}`);
  };

  const playerBox = (p: number) => {
    const pl = playerOf(data, p);
    const pooled = snap.elements.filter((e) => e.data.pool);
    const pools = [...pooled.map((e) => ({ id: e.id, name: e.name, start: e.data.pool!.starting })), ...(pooled.length > 0 ? [{ id: ANY_ELEMENT, name: colorlessName(snap), start: rules.colorlessPool?.starting ?? 0 }] : [])];
    const placedDeck = (data.cards ?? []).some((c) => (c.player ?? 0) === p && c.zone === deckZone?.id);
    return (
      <div className="stack tight" key={p} aria-label={`${playerName(p)}'s amounts`}>
        <div className="row wrap">
          {snap.resources.map((r) => (
            <NumberBox key={r.id} label={`${playerName(p)} ${r.name}`} value={pl.resources?.[r.id]} placeholder={String(r.data.startingValue)} disabled={readOnly} onChange={(n) => change(setPlayer(data, p, { resources: withEntry(pl.resources, r.id, n) }))}>
              {r.name}
            </NumberBox>
          ))}
          {pools.map((e) => (
            <NumberBox key={e.id} label={`${playerName(p)} ${e.name} pool`} min={0} value={pl.pools?.[e.id]} placeholder={String(e.start)} disabled={readOnly} onChange={(n) => change(setPlayer(data, p, { pools: withEntry(pl.pools, e.id, n) }))}>
              {e.name} pool
            </NumberBox>
          ))}
          {!data.puzzle && !data.tutorial && (
            <label>
              {deckZone?.name ?? "Deck"}
              <select aria-label={`${playerName(p)} deck`} disabled={readOnly} value={pl.deckId ?? ""} onChange={(e) => change(setPlayer(data, p, { deckId: e.target.value || undefined }))}>
                <option value="">{placedDeck ? "Only the cards placed in it" : "Picked when the match starts"}</option>
                {primary.map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.name}
                    {placedDeck ? ", under the placed cards" : ""}
                  </option>
                ))}
                {pl.deckId && !decks.some((x) => x.id === pl.deckId) && <option value={pl.deckId}>A deck that no longer exists</option>}
              </select>
            </label>
          )}
          <NumberBox label={`${playerName(p)} also draws`} min={0} value={pl.draw} placeholder="0" disabled={readOnly} onChange={(n) => change(setPlayer(data, p, { draw: n }))}>
            Also draws
          </NumberBox>
        </div>
      </div>
    );
  };

  const zoneBox = (at: Place) => {
    const here = cardsAt(data, at);
    const n = countAt(data, at);
    return (
      <section key={`${at.player}|${at.zone.id}`} className={`bench-zone role-${at.zone.role}`} aria-label={at.player === null ? at.zone.name : `${at.zone.name} of ${playerName(at.player)}`}>
        <div className="row wrap bench-zone-head">
          <strong>{at.zone.name}</strong>
          <span className="muted small">
            {n} {n === 1 ? "card" : "cards"}
            {at.zone.role === "deck" && n > 0 ? " · the first is on top" : ""}
          </span>
          <span className="spacer" />
          <button type="button" className="small" disabled={readOnly} onClick={() => setPicking(at)}>
            Add cards
          </button>
        </div>
        {here.length > 0 && (
          <ul className={`bench-cards ${at.zone.role === "deck" ? "scenario-deck" : ""}`}>
            {here.map((i) => (
              <PlacedCard key={i} c={data.cards![i]} index={i} d={data} snap={snap} cards={cardMap} selected={chosen === i} onSelect={() => setSelected(chosen === i ? null : i)} />
            ))}
          </ul>
        )}
      </section>
    );
  };

  return (
    <div className="stack">
      <PageHeader
        title={saved.name}
        subtitle="Set up the board, then start a match from it. Anything you leave alone starts as the game's rules say."
        actions={
          <div className="row wrap">
            <button onClick={() => (dirty ? setLeaving(true) : navigate("/scenarios"))}>Back</button>
            <button disabled={busy || readOnly || !dirty || !name.trim()} onClick={() => void save()}>
              Save
            </button>
            <button className="primary" disabled={busy || gone > 0 || !name.trim()} onClick={() => void test()}>
              {dirty && !readOnly ? "Save and test it" : "Test it"}
            </button>
          </div>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && <Notice kind="success">{message}</Notice>}
      {gone > 0 && (
        <Notice kind="warning">
          {gone} placed {gone === 1 ? "card is" : "cards are"} no longer in the game.{" "}
          <button type="button" className="link" disabled={readOnly} onClick={() => {
            setSelected(null);
            // From the end, so the places of the others stay right.
            change((data.cards ?? []).reduceRight((d, c, i) => (cardMap.has(c.cardId.replace(/#back$/, "")) ? d : removeCard(d, i)), data));
          }}>
            Remove {gone === 1 ? "it" : "them"}
          </button>
        </Notice>
      )}
      <Section title="Where the match starts">
        <div className="row wrap">
          <label className="grow">
            Name
            <input aria-label="Name" maxLength={60} value={name} disabled={readOnly} onChange={(e) => setName(e.target.value)} />
          </label>
          <NumberBox label="Turn" min={1} value={data.turn} disabled={readOnly} onChange={(n) => set({ turn: n ?? 1 })} />
          <label>
            Whose turn
            <select aria-label="Whose turn" value={data.activePlayer} disabled={readOnly} onChange={(e) => set({ activePlayer: Number(e.target.value) })}>
              {players.map((p) => (
                <option key={p} value={p}>
                  {playerName(p)}
                </option>
              ))}
            </select>
          </label>
          <label>
            Starts
            <select aria-label="Starts" value={data.phase ?? ""} disabled={readOnly} onChange={(e) => set({ phase: e.target.value || undefined })}>
              <option value="">At the start of the turn</option>
              {rules.phases.map((x) => (
                <option key={x.id} value={x.id}>
                  In the {x.name} phase
                </option>
              ))}
            </select>
          </label>
        </div>
        {(rules.states ?? []).length > 0 && (
          <div className="row wrap" role="group" aria-label="Match states">
            {rules.states!.map((s) =>
              s.values?.length ? (
                <label key={s.id}>
                  {s.name}
                  <select aria-label={s.name} value={data.states?.[s.id] ?? ""} disabled={readOnly} onChange={(e) => set({ states: withEntry(data.states, s.id, e.target.value === "" ? undefined : Number(e.target.value)) })}>
                    <option value="">As usual ({s.values[s.start ?? 0]?.name ?? s.values[0].name})</option>
                    {s.values.map((v, i) => (
                      <option key={v.id} value={i}>
                        {v.name}
                      </option>
                    ))}
                  </select>
                </label>
              ) : (
                <NumberBox key={s.id} label={s.name} value={data.states?.[s.id]} placeholder={String(s.start ?? 0)} disabled={readOnly} onChange={(n) => set({ states: withEntry(data.states, s.id, n) })} />
              ),
            )}
          </div>
        )}
        <p className="muted small">{data.phase ? "The match starts inside this phase. What happens at its start, such as drawing or gaining resources, has already happened." : "The turn begins as usual: the player draws, gains resources, and abilities that trigger at the start of a turn go off."}</p>
        <label>
          {reads ? "What the player reads" : "Notes"}
          <textarea aria-label={reads ? "What the player reads" : "Notes"} rows={2} maxLength={4000} value={data.description ?? ""} disabled={readOnly} placeholder={data.tutorial ? "What it teaches, shown in the list of tutorials" : data.puzzle ? "Set the scene, or say what makes this one hard" : "What this board is for"} onChange={(e) => set({ description: e.target.value })} />
        </label>
      </Section>
      {!data.tutorial && <PuzzleSection id={id!} data={data} savedAs={saved.data} readOnly={readOnly} ready={!busy && gone === 0 && !!name.trim()} save={async () => !dirty || readOnly || (await save())} onChange={change} />}
      <TutorialSection id={id!} data={data} decks={primary} snap={snap} cards={cards} readOnly={readOnly} ready={!busy && gone === 0 && !!name.trim()} save={async () => !dirty || readOnly || (await save())} onChange={change} />
      <div className="scenario-layout">
        <div className="stack">
          {players.map((p) => (
            <Section key={p} title={playerName(p)}>
              {playerBox(p)}
              <div className="bench-zones">{board.filter((b) => b.player === p).map(zoneBox)}</div>
              {!bringsDeck(data, p, snap) && <p className="muted small">{reads ? "This player's deck is empty." : "You pick this player's deck when you start the match."}</p>}
            </Section>
          ))}
          {board.some((b) => b.player === null) && (
            <Section title="Shared">
              <div className="bench-zones">{board.filter((b) => b.player === null).map(zoneBox)}</div>
            </Section>
          )}
        </div>
        <aside className="panel scenario-side" aria-label="Selected card">
          {chosen !== null && chosenPlace ? (
            <CardSettings key={chosen} d={data} i={chosen} at={chosenPlace} snap={snap} cards={cardMap} disabled={readOnly} onChange={change} onSelect={setSelected} />
          ) : (
            <p className="muted">Click a placed card to change it: how many, whether it is {termFor(rules.terms, "tapped").toLowerCase()}, its values, counters and what it is attached to.</p>
          )}
        </aside>
      </div>
      {picking && (
        <CardPicker
          title={`Add to ${picking.player === null ? picking.zone.name : `${playerName(picking.player)}'s ${picking.zone.name}`}`}
          cards={cards}
          snap={snap}
          count={countAt(data, picking)}
          onAdd={(c) => change(addCard(data, c.id, picking.zone.id, picking.player ?? 0))}
          onClose={() => setPicking(null)}
        />
      )}
      {leaving && <ConfirmDialog title="Leave without saving?" message={<p>Your changes to this scenario will be lost.</p>} confirmLabel="Leave" danger onConfirm={() => navigate("/scenarios")} onCancel={() => setLeaving(false)} />}
    </div>
  );
}
