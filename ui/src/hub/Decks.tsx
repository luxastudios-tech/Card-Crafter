// Decks: the player's decks with their sleeves, the deck builder, and the
// collection.
import { useDeferredValue, useEffect, useMemo, useState } from "react";
import { api } from "../api/client";
import type { Card, DeckEntry, DeckReport } from "../api/types";
import { notFoundYet } from "../campaigns/model";
import { useCardHover } from "../cards/CardHover";
import { FinishDeckDialog } from "../decks/FinishDeckDialog";
import type { PlayerDeck } from "../player/api";
import { STYLE_SLOTS } from "../progression/goals";
import { dressOf } from "../progression/lookArt";
import { elementIds } from "../render/resolve";
import { hasFormats } from "../setup/formats";
import { ArtBox, Cta, cx, HubCard, Lock, num, Panel, Pills, sceneFor } from "./bits";
import { Ask } from "./Ask";
import { useHub } from "./context";
import { cardPicture, deckElements, deckFace, deckSize, mayLead } from "./ways";

interface Draft {
  id: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  leaderId: string | null;
}

export function Decks({ at }: { at?: string }) {
  const h = useHub();
  const [part, setPart] = useState<"decks" | "cards">(at === "cards" ? "cards" : "decks");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [chosen, setChosen] = useState(h.data.decks[0]?.id ?? "");
  if (draft) return <Builder draft={draft} onChange={setDraft} onDone={(id) => (setDraft(null), id && setChosen(id))} />;
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">{part === "decks" ? "Decks" : "Collection"}</h1>
        <span className="hub-space" />
        {part === "cards" && h.front.collection?.binder && <Cta onClick={() => h.open({ type: "collection" })}>Binders</Cta>}
        {part === "cards" && h.snap.rules.packs?.crafting?.enabled && <Cta onClick={() => h.open({ type: "packs" })}>Craft cards</Cta>}
        {part === "decks" && <Cta onClick={() => h.open({ type: "decks" })}>Import, export and print</Cta>}
        <Pills
          label="Decks or collection"
          value={part}
          onPick={setPart}
          list={[
            { id: "decks", name: "My decks" },
            { id: "cards", name: "Collection" },
          ]}
        />
      </div>
      {part === "decks" ? <DeckList chosen={chosen} onChoose={setChosen} onEdit={setDraft} /> : <Collection />}
    </>
  );
}

/** Games with a second deck or several formats build on the full screen. */
const plainDecks = (h: ReturnType<typeof useHub>) => !h.snap.rules.deck.secondary && !hasFormats(h.snap.rules);

function DeckList({ chosen, onChoose, onEdit }: { chosen: string; onChoose: (id: string) => void; onEdit: (d: Draft) => void }) {
  const h = useHub();
  const { decks, reports } = h.data;
  const [removing, setRemoving] = useState<PlayerDeck | null>(null);
  const cur = decks.find((d) => d.id === chosen) ?? decks[0];
  const edit = (d: Draft) => (h.driver.preview ? void h.act(async () => undefined) : plainDecks(h) ? onEdit(d) : h.open({ type: "decks" }));
  const looks = (h.snap.rules.progression?.looks ?? []).filter((l) => l.kind === "sleeve");
  const owned = new Set(h.data.progress?.looks ?? []);
  const styleOf = (d: PlayerDeck) => d.style ?? h.snap.rules.progression?.deckStyles?.[d.id];
  const wear = (d: PlayerDeck, sleeve: string | undefined) => {
    const { sleeve: _old, ...rest } = styleOf(d) ?? {};
    void h.act(() => h.driver.setDeckStyle(d.id, sleeve ? { ...rest, sleeve } : rest));
  };
  return (
    <div className="decks-body">
      <div className="hub-scroll">
        <div className="decks-grid">
          {decks.map((d) => {
            const ok = reports[d.id]?.valid !== false;
            const face = deckFace(d, h.cards, h.snap, h.rank);
            return (
              <button key={d.id} type="button" className="decks-tile" aria-pressed={d.id === cur?.id} onClick={() => onChoose(d.id)}>
                <i className="bg" style={{ backgroundImage: `url("${sceneFor(d.id)}")` }} />
                <i className="fade" />
                <DeckStack deck={d} face={face} />
                <b>{d.name}</b>
                <em className={ok ? undefined : "bad"}>{ok ? `${deckSize(d)} cards${d.premade ? ", ready-made" : ""}` : "Not ready to play"}</em>
              </button>
            );
          })}
          {h.driver.canBuild && (
            <button type="button" className="decks-new" onClick={() => edit({ id: null, name: "New deck", description: "", cards: [], leaderId: null })}>
              <svg width="58" height="58" viewBox="0 0 58 58" aria-hidden>
                <path d="M29 6v46M6 29h46" stroke="#ffcf7d" strokeWidth="6" />
              </svg>
              New deck
            </button>
          )}
        </div>
      </div>
      {cur && (
        <Panel label="Chosen deck" className="decks-panel">
          <h2 className={cur.name.length > 22 ? "long" : undefined}>{cur.name}</h2>
          <div className="decks-els">
            {deckElements(cur, h.cards, h.snap).slice(0, 4).map((e) => (
              <span key={e.id}>
                <i className="hub-el" style={{ background: e.data.color }} />
                {e.name}
              </span>
            ))}
          </div>
          <div className="decks-pair">
            <Back deck={cur} w={164} />
            {(() => {
              const face = deckFace(cur, h.cards, h.snap, h.rank);
              return (
                face && (
                  <button type="button" aria-label={`Look at ${face.name}`} onClick={() => h.zoom(face)}>
                    <HubCard card={face} w={164} h={231} />
                  </button>
                )
              );
            })()}
          </div>
          {reports[cur.id]?.valid === false && <p className="hub-text decks-bad">{firstProblem(reports[cur.id])}</p>}
          {looks.length > 0 && (
            <>
              <h3 className="hub-sec">Deck sleeves</h3>
              <div className="decks-sleeves">
                <button type="button" aria-pressed={!styleOf(cur)?.sleeve} aria-label="The game's own card back" onClick={() => wear(cur, undefined)}>
                  <Plain w={78} />
                </button>
                {looks.map((l) => {
                  const mine = owned.has(l.id);
                  const good = h.goods.find((g) => g.buy.type === "look" && g.buy.look === l.id);
                  return (
                    <button key={l.id} type="button" className={mine ? undefined : "lock"} aria-pressed={styleOf(cur)?.sleeve === l.id} aria-label={`${l.name}${mine ? "" : good ? ", for sale" : ", not yours yet"}`} onClick={() => (mine ? wear(cur, l.id) : good ? h.buy(good) : h.say(`${l.name}: a reward you can still earn.`))}>
                      <ArtBox art={{ type: "look", look: l }} w={78} h={110} />
                      {!mine && <Lock />}
                    </button>
                  );
                })}
              </div>
            </>
          )}
          <span className="hub-space" />
          <div className="hub-row decks-links">
            {STYLE_SLOTS.some((s) => s.kind !== "sleeve" && h.snap.rules.progression?.looks?.some((l) => l.kind === s.kind)) && (
              <button type="button" className="hub-link" onClick={() => h.open({ type: "looks" })}>
                Deck boxes, card backs and playmats
              </button>
            )}
            <span className="hub-space" />
            </div>
          <div className="hub-row">
            {h.driver.canBuild && (
              <Cta
                style={{ flex: 1 }}
                onClick={() => edit(cur.premade ? { id: null, name: `${cur.name} (copy)`.slice(0, 80), description: cur.description, cards: cur.cards, leaderId: cur.leaderId ?? null } : { id: cur.id, name: cur.name, description: cur.description, cards: cur.cards, leaderId: cur.leaderId ?? null })}
              >
                {cur.premade ? "Copy and edit" : "Edit cards"}
              </Cta>
            )}
            <Cta hot style={{ flex: 1 }} onClick={() => h.go("play", { deck: cur.id })}>
              Play
            </Cta>
          </div>
          {!cur.premade && h.driver.canBuild && (
            <button type="button" className="hub-link" onClick={() => setRemoving(cur)}>
              Delete this deck
            </button>
          )}
        </Panel>
      )}
      {removing && (
        <Ask
          title="Delete this deck?"
          text={`“${removing.name}” is gone for good. The cards stay in your collection.`}
          yes="Delete it"
          onNo={() => setRemoving(null)}
          onYes={() => {
            setRemoving(null);
            void h.act(() => h.driver.deleteDeck(removing.id), `${removing.name} is deleted.`);
          }}
        />
      )}
    </div>
  );
}

const firstProblem = (r: DeckReport | undefined) => r?.problems[0]?.message ?? "This deck does not follow the deck rules yet.";

function Plain({ w }: { w: number }) {
  return <ArtBox art={{ type: "look", look: { id: "", name: "", kind: "cardBack", color: "#26405a" } }} w={w} h={w * 1.41} />;
}

/** A deck's own back: its card back, else its sleeves, else the game's. */
function Back({ deck, w }: { deck: PlayerDeck; w: number }) {
  const h = useHub();
  const dress = dressOf(h.snap.rules, deck.style ?? h.snap.rules.progression?.deckStyles?.[deck.id]);
  return <ArtBox art={{ type: "look", look: { id: "", name: "", kind: dress?.sleeve ? "sleeve" : "cardBack", color: dress?.sleeve ?? "#26405a", assetId: dress?.back } }} w={w} h={w * 1.41} />;
}

function DeckStack({ deck, face }: { deck: PlayerDeck; face?: Card }) {
  return (
    <span className="decks-stack" aria-hidden>
      <span className="k1">
        <Back deck={deck} w={160} />
      </span>
      <span className="k2">
        <Back deck={deck} w={160} />
      </span>
      {face && (
        <span className="ft">
          <HubCard card={face} w={168} h={236} />
        </span>
      )}
    </span>
  );
}

// ------------------------------------------------------------ finding cards

interface Filter {
  element: string;
  type: string;
  rarity: string;
  find: string;
}
const ANY: Filter = { element: "", type: "", rarity: "", find: "" };

function useCards(f: Filter) {
  const h = useHub();
  const find = useDeferredValue(f.find.trim().toLowerCase());
  const all = useMemo(() => {
    const secret = notFoundYet(h.snap.rules, h.data.packs?.cards);
    return [...h.cards.values()].filter((c) => !c.deletedAt && !secret.has(c.id)).sort((a, b) => a.name.localeCompare(b.name));
  }, [h.cards, h.snap, h.data.packs]);
  return useMemo(() => {
    const rarity = h.snap.rarities.findIndex((r) => r.id === f.rarity);
    return all.filter((c) => (!f.element || elementIds(c, h.snap).includes(f.element)) && (!f.type || c.cardTypeId === f.type) && (!f.rarity || h.rank(c) === rarity) && (!find || c.name.toLowerCase().includes(find)));
  }, [all, f.element, f.type, f.rarity, find, h.snap, h.rank]);
}

function Filters({ value: f, onChange }: { value: Filter; onChange: (f: Filter) => void }) {
  const { snap } = useHub();
  return (
    <div className="decks-filters">
      {snap.elements.length > 0 &&
        [{ id: "", name: "All", color: "" }, ...snap.elements.map((e) => ({ id: e.id, name: e.name, color: e.data.color }))].slice(0, 11).map((e) => (
          <button key={e.id} type="button" className="decks-fil" aria-pressed={f.element === e.id} onClick={() => onChange({ ...f, element: e.id })}>
            {e.color && <i className="hub-el" style={{ background: e.color }} />}
            {e.name}
          </button>
        ))}
      {snap.cardTypes.length > 1 && (
        <select aria-label="Card type" value={f.type} onChange={(e) => onChange({ ...f, type: e.target.value })}>
          <option value="">Every type</option>
          {snap.cardTypes.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
      )}
      {snap.rarities.length > 1 && (
        <select aria-label="Rarity" value={f.rarity} onChange={(e) => onChange({ ...f, rarity: e.target.value })}>
          <option value="">Every rarity</option>
          {snap.rarities.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
      )}
      <input type="search" aria-label="Find a card" placeholder="Find a card" value={f.find} onChange={(e) => onChange({ ...f, find: e.target.value })} />
    </div>
  );
}

/** Draws only what fits, and more as the player scrolls: a game can have thousands of cards. */
function useMore(n: number, reset: unknown) {
  const [shown, setShown] = useState(60);
  useEffect(() => setShown(60), [reset]);
  return [
    Math.min(n, shown),
    (e: React.UIEvent<HTMLElement>) => {
      const el = e.currentTarget;
      if (el.scrollTop + el.clientHeight > el.scrollHeight - 900) setShown((s) => Math.min(n, s + 60));
    },
  ] as const;
}

const ownedOf = (h: ReturnType<typeof useHub>) => new Map((h.data.packs?.enabled || h.data.packs?.someLocked ? h.data.packs.cards : []).map((o) => [o.cardId, o]));

function Collection() {
  const h = useHub();
  const [f, setF] = useState(ANY);
  const [mine, setMine] = useState(false);
  const own = useMemo(() => ownedOf(h), [h.data.packs]);
  const allowed = (c: Card) => own.get(c.id)?.allowed ?? null;
  const locked = (c: Card) => allowed(c) === 0;
  const hide = h.front.collection?.locked === "hidden" || mine;
  const found = useCards(f);
  const list = found.filter((c) => !hide || !locked(c));
  const [n, more] = useMore(list.length, f);
  const have = found.filter((c) => !locked(c)).length;
  return (
    <>
      <div className="hub-row">
        <Filters value={f} onChange={setF} />
        {own.size > 0 && (
          <button type="button" className="decks-fil" aria-pressed={mine} onClick={() => setMine(!mine)}>
            {num(have)} of {num(found.length)} mine
          </button>
        )}
      </div>
      <div className="hub-scroll cards" onScroll={more}>
        {list.length === 0 && <p className="hub-text">No card matches.</p>}
        <div className="decks-cards">
          {list.slice(0, n).map((c) => {
            const o = own.get(c.id);
            const out = locked(c);
            return (
              <button key={c.id} type="button" className={cx("decks-card", out && "out")} aria-label={`${c.name}${out ? ", not yours yet" : ""}`} onClick={() => h.zoom(c)}>
                <HubCard card={c} w={212} h={297} />
                {o && <span className="cnt">{out ? "Not yet" : o.pulled ? `× ${o.pulled}` : "Yours"}</span>}
              </button>
            );
          })}
        </div>
      </div>
    </>
  );
}

function Builder({ draft: d, onChange, onDone }: { draft: Draft; onChange: (d: Draft) => void; onDone: (id: string | null) => void }) {
  const h = useHub();
  const [f, setF] = useState(ANY);
  const [report, setReport] = useState<DeckReport | null>(null);
  const [finishing, setFinishing] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [start] = useState(d);
  const over = useCardHover(h.snap);
  const own = useMemo(() => ownedOf(h), [h.data.packs]);
  const allowed = (id: string) => own.get(id)?.allowed ?? Infinity;
  const rule = h.snap.rules.deck.leader;
  const leader = rule && d.leaderId ? h.cards.get(d.leaderId) : undefined;
  const leaderName = rule?.label || "Leader";
  const [leading, setLeading] = useState(!!rule && !d.leaderId && d.cards.length === 0);
  const pool = useCards(f).filter((c) => allowed(c.id) > 0 && (!leading || mayLead(c, h.snap, [h.snap.rarities[h.rank(c)]?.id ?? ""])));
  const [n, more] = useMore(pool.length, f);
  const count = new Map(d.cards.map((e) => [e.cardId, e.count]));
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => void api.checkDeckCards(d.cards, d.leaderId).then((r) => live && setReport(r), () => live && setReport(null)), 200);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [d.cards, d.leaderId]);
  const change = (id: string, by: number) => {
    const next = (count.get(id) ?? 0) + by;
    if (by > 0 && next > allowed(id)) return h.say(`You have ${allowed(id)} ${allowed(id) === 1 ? "copy" : "copies"} of ${h.cards.get(id)?.name}.`);
    const rest = d.cards.filter((e) => e.cardId !== id);
    const cards = next > 0 ? [...rest, { cardId: id, count: next }] : rest;
    cards.sort((a, b) => (h.cards.get(a.cardId)?.name ?? "").localeCompare(h.cards.get(b.cardId)?.name ?? ""));
    onChange({ ...d, cards });
  };
  const save = () => {
    let id: string | null = null;
    void h
      .act(async () => {
        const saved = await h.driver.saveDeck({ id: d.id, name: d.name.trim(), description: d.description, cards: d.cards, leaderId: d.leaderId });
        id = saved.id;
      }, `${d.name.trim()} is saved.`)
      .then((ok) => ok && onDone(id));
  };
  const total = deckSize(d);
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">{d.id ? "Edit deck" : "New deck"}</h1>
        <span className="hub-space" />
        <Cta onClick={() => setFinishing(true)}>Finish it for me</Cta>
        <Cta onClick={() => (d === start ? onDone(null) : setLeaving(true))}>Leave without saving</Cta>
      </div>
      <Filters value={f} onChange={setF} />
      <div className="decks-build">
        <div className="hub-scroll cards" onScroll={more} role="group" aria-label="Your cards">
          {leading && <p className="hub-text decks-hint">Pick the card that leads this deck.</p>}
          {pool.length === 0 && <p className="hub-text">No card matches.</p>}
          <div className="decks-cards five">
            {pool.slice(0, n).map((c) => (
              <button
                key={c.id}
                type="button"
                className={cx("decks-card", (count.get(c.id) ?? 0) >= allowed(c.id) && "out")}
                aria-label={leading ? `Make ${c.name} the ${leaderName}` : `Add ${c.name}, ${count.get(c.id) ?? 0} in the deck`}
                onClick={() => (leading ? (onChange({ ...d, leaderId: c.id }), setLeading(false)) : change(c.id, 1))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  h.zoom(c);
                }}
              >
                <HubCard card={c} w={206} h={288} />
                {(count.has(c.id) || Number.isFinite(allowed(c.id))) && (
                  <span className="cnt">
                    {count.get(c.id) ?? 0}
                    {Number.isFinite(allowed(c.id)) ? ` / ${allowed(c.id)}` : ""}
                  </span>
                )}
              </button>
            ))}
          </div>
        </div>
        <Panel label="Cards in this deck" className="decks-list">
          <input aria-label="Deck name" maxLength={80} value={d.name} onChange={(e) => onChange({ ...d, name: e.target.value })} />
          {rule && (
            <div className="decks-leader">
              <button type="button" className="decks-line" aria-pressed={leading} aria-label={leader ? `${leaderName}: ${leader.name}. Change it` : `Pick a ${leaderName}`} onClick={() => setLeading(!leading)}>
                {leader && cardPicture(leader, h.snap) && <i className="strip" style={{ backgroundImage: `url("${cardPicture(leader, h.snap)}")` }} />}
                <em>{leaderName}</em>
                <b>{leader?.name ?? "Nobody yet"}</b>
              </button>
              {leader && (
                <button type="button" className="hub-link" onClick={() => onChange({ ...d, leaderId: null })}>
                  Without
                </button>
              )}
            </div>
          )}
          <div className="count">
            <span className={report && !report.valid ? "bad" : undefined}>{total} cards</span>
            <span>Click a card to take it out</span>
          </div>
          <div className="hub-scroll" role="group" aria-label="Deck list">
            {d.cards.map((e) => {
              const c = h.cards.get(e.cardId);
              const strip = cardPicture(c, h.snap);
              const el = c && h.snap.elements.find((x) => x.id === elementIds(c, h.snap)[0]);
              return (
                <button key={e.cardId} type="button" className="decks-line" aria-label={`Take out one ${c?.name ?? "missing card"}`} onClick={() => change(e.cardId, -1)}>
                  {strip && <i className="strip" style={{ backgroundImage: `url("${strip}")` }} />}
                  <span className="n">{e.count}</span>
                  {el && <i className="hub-el" style={{ background: el.data.color }} />}
                  <b>{c?.name ?? "A card no longer in the game"}</b>
                </button>
              );
            })}
          </div>
          {report && !report.valid && <p className="hub-text decks-bad">{firstProblem(report)}</p>}
          <Cta hot disabled={h.busy || !d.name.trim()} onClick={save}>
            Save deck
          </Cta>
        </Panel>
      </div>
      {finishing && (
        <div className="decks-finish">
          <FinishDeckDialog
            deck={{ cards: d.cards, leaderId: d.leaderId, kind: "primary", formatId: null, deckId: d.id }}
            cards={h.cards}
            snap={h.snap}
            suggest={h.driver.finishDeck}
            hover={over.hover}
            onClose={() => setFinishing(false)}
            onAdd={(cards) => {
              setFinishing(false);
              onChange({ ...d, cards });
            }}
          />
          {over.overlay}
        </div>
      )}
      {leaving && <Ask title="Leave without saving?" text="The changes to this deck are lost." yes="Leave" onNo={() => setLeaving(false)} onYes={() => onDone(null)} />}
    </>
  );
}
