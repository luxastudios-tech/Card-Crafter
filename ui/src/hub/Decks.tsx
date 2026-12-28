// Decks: the player's decks with their sleeves, the deck builder, and the
// collection.
import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../api/client";
import { CARD_LEADER_KEY, type Card, type DeckEntry, type DeckInput, type DeckKind, type DeckReport, type LeaderStats, type Prints } from "../api/types";
import { notFoundYet } from "../campaigns/model";
import { useCardHover } from "../cards/CardHover";
import { FinishDeckDialog } from "../decks/FinishDeckDialog";
import { countsFor, leaderFit } from "../decks/filters";
import { copiedPair, pairForLeader, savedPairOf, type PairDraft } from "../decks/PairSection";
import type { PlayerDeck } from "../player/api";
import { chosenOnly } from "../player/chosenLooks";
import { STYLE_SLOTS } from "../progression/goals";
import { dressOf } from "../progression/lookArt";
import { elementIds } from "../render/resolve";
import { hasFormats, rulesFor } from "../setup/formats";
import { ArtBox, Cta, cx, HubCard, Lock, num, Panel, Pills, sceneFor } from "./bits";
import { Ask } from "./Ask";
import { useHub } from "./context";
import { cardPicture, deckElements, deckFace, deckSize, mayLead } from "./ways";
import { keptOut } from "../cards/keptOut";

interface Draft {
  id: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  leaderId: string | null;
  /** A copied deck's chosen foils and versions. */
  prints?: Prints;
  /** The second deck built with it. An empty name is made from the deck's when it is saved. */
  pair?: PairDraft | null;
}

export function Decks({ at }: { at?: string }) {
  const h = useHub();
  const [part, setPart] = useState<"decks" | "cards">(at === "cards" ? "cards" : "decks");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [chosen, setChosen] = useState(h.data.decks.find(isMain)?.id ?? "");
  if (draft) return <Builder draft={draft} onChange={setDraft} onDone={(id) => (setDraft(null), id && setChosen(id))} />;
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">{part === "decks" ? "Decks" : "Collection"}</h1>
        <span className="hub-space" />
        {part === "cards" && h.front.collection?.binder && <Cta onClick={() => h.open({ type: "collection" })}>Binders</Cta>}
        {part === "cards" && h.snap.rules.packs?.crafting?.enabled && <Cta onClick={() => h.open({ type: "packs" }, "craft")}>Craft cards</Cta>}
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

/** Second decks are shown with the main deck they are paired with. */
const isMain = (d: PlayerDeck) => d.kind !== "secondary";

/** A deck's second deck, and what keeps the two from being played. */
function useSecond() {
  const { snap, data } = useHub();
  return (d: PlayerDeck) => {
    const rule = rulesFor(snap.rules, d.formatId).deck.secondary;
    const label = rule?.label || "Second deck";
    const second = rule ? data.decks.find((x) => x.id === d.secondaryId && !isMain(x)) : undefined;
    const bad = (x: PlayerDeck) => (data.reports[x.id]?.valid === false ? firstProblem(data.reports[x.id]) : null);
    const its = second && bad(second);
    const problem = bad(d) ?? (its ? `${label}: ${its}` : rule?.required && !second ? `This deck has no ${label} yet.` : null);
    return { rule, label, second, problem };
  };
}

function DeckList({ chosen, onChoose, onEdit }: { chosen: string; onChoose: (id: string) => void; onEdit: (d: Draft) => void }) {
  const h = useHub();
  const decks = h.data.decks.filter(isMain);
  const secondOf = useSecond();
  const [removing, setRemoving] = useState<PlayerDeck | null>(null);
  const cur = decks.find((d) => d.id === chosen) ?? decks[0];
  // Games with several formats build on the full screen.
  const edit = (d: Draft) => (h.driver.preview ? void h.act(async () => undefined) : hasFormats(h.snap.rules) ? h.open({ type: "decks" }) : onEdit(d));
  const looks = (h.snap.rules.progression?.looks ?? []).filter((l) => l.kind === "sleeve");
  const owned = new Set(h.data.progress?.looks ?? []);
  const editing = (d: PlayerDeck): Draft => ({ id: d.id, name: d.name, description: d.description, cards: d.cards, leaderId: d.leaderId ?? null, pair: savedPairOf(d, h.data.decks) });
  const its = cur && secondOf(cur);
  /** Its second deck goes with a deleted deck, unless another deck uses it. */
  const goesAlong = (d: PlayerDeck) => {
    const s = secondOf(d).second;
    return s && !s.premade && !decks.some((x) => x.id !== d.id && x.secondaryId === s.id) ? s : undefined;
  };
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
            const ok = !secondOf(d).problem;
            const face = deckFace(d, h.cards, h.snap, h.rank);
            return (
              <button key={d.id} type="button" className="decks-tile" aria-pressed={d.id === cur?.id} onDoubleClick={() => h.driver.canBuild && !d.premade && edit(editing(d))} onClick={() => onChoose(d.id)}>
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
                <path d="M29 6v46M6 29h46" stroke="var(--metal-88)" strokeWidth="6" />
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
          {its?.second && (
            <p className="hub-text">
              {its.label}: {deckSize(its.second)} cards
            </p>
          )}
          {its?.problem && <p className="hub-text decks-bad">{its.problem}</p>}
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
                onClick={() => edit(cur.premade ? { id: null, name: `${cur.name} (copy)`.slice(0, 80), description: cur.description, cards: cur.cards, leaderId: cur.leaderId ?? null, ...chosenOnly(cur), pair: copiedPair(savedPairOf(cur, h.data.decks), chosenOnly(h.data.decks.find((x) => x.id === cur.secondaryId)).prints) } : editing(cur))}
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
          text={`“${removing.name}”${goesAlong(removing) ? ` and its ${secondOf(removing).label}` : ""} will be gone for good. The cards stay in your collection.`}
          yes="Delete it"
          onNo={() => setRemoving(null)}
          onYes={() => {
            setRemoving(null);
            const along = goesAlong(removing);
            void h.act(async () => {
              await h.driver.deleteDeck(removing.id);
              if (along) await h.driver.deleteDeck(along.id);
            }, `${removing.name} is deleted.`);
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
    return [...h.cards.values()].filter((c) => !c.deletedAt && !keptOut(c, h.snap) && !secret.has(c.id)).sort((a, b) => a.name.localeCompare(b.name));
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

/** Whether these cards follow the deck rules, looked up a moment after each change. Null cards: nothing to check. */
function useReport(cards: DeckEntry[] | null, leaderId: string | null, kind: DeckKind) {
  const [report, setReport] = useState<DeckReport | null>(null);
  const key = cards && JSON.stringify(cards);
  useEffect(() => {
    if (!cards) return setReport(null);
    let live = true;
    const t = setTimeout(() => void api.checkDeckCards(cards, leaderId, kind).then((r) => live && setReport(r), () => live && setReport(null)), 200);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [key, leaderId, kind]);
  return report;
}

function Builder({ draft: d, onChange, onDone }: { draft: Draft; onChange: (d: Draft) => void; onDone: (id: string | null) => void }) {
  const h = useHub();
  const [f, setF] = useState(ANY);
  const secondRule = h.snap.rules.deck.secondary;
  const pair: PairDraft | null = secondRule ? (d.pair ?? { id: null, name: "", description: "", cards: [] }) : null;
  const names: Record<DeckKind, string> = { primary: (secondRule && secondRule.primaryLabel) || "Main deck", secondary: secondRule?.label || "Second deck" };
  /** The deck the cards go into. */
  const [part, setPart] = useState<DeckKind>("primary");
  const inSecond = !!pair && part === "secondary";
  const list = inSecond ? pair.cards : d.cards;
  const setList = (cards: DeckEntry[]) => onChange(inSecond ? { ...d, pair: { ...pair, cards } } : { ...d, cards });
  // An optional second deck without cards is not brought.
  const brought = !!pair && (secondRule!.required || pair.cards.length > 0);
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
  /** Card types of the second deck: the leader's own list, else the rule's. */
  const stats = rule?.leaderStats ? (leader?.values[CARD_LEADER_KEY] as LeaderStats | undefined) : undefined;
  const ownTypes = stats?.secondaryCardTypeIds;
  const secondTypes = ownTypes?.length ? ownTypes : (secondRule?.cardTypeIds ?? []);
  const goesIn = (c: Card) => {
    if (!secondRule || !secondTypes.length) return true;
    return secondTypes.includes(c.cardTypeId) ? inSecond || !secondRule.onlyThere : !inSecond;
  };
  const report = useReport(d.cards, d.leaderId, "primary");
  const secondReport = useReport(brought ? pair.cards : null, d.leaderId, "secondary");
  const [anyElement, setAnyElement] = useState(false);
  /** Rules that every card of this deck has to match, the game's and the leader's own ("Shadow or Undead cards"). */
  const only = [...((inSecond ? secondRule!.custom : h.snap.rules.deck.custom) ?? []), ...((inSecond ? stats?.secondaryDeckRules : stats?.deckRules) ?? [])].filter((r) => r.everyCard);
  const suits = inSecond ? null : leaderFit(report, h.snap);
  const fits = leading || (!suits && !only.length) ? null : (c: Card) => (!suits || suits(c)) && only.every((r) => countsFor(r, c, h.snap));
  const pool = useCards(f).filter((c) => allowed(c.id) > 0 && (leading ? mayLead(c, h.snap, [h.snap.rarities[h.rank(c)]?.id ?? ""]) : goesIn(c) && (anyElement || !fits || fits(c))));
  const [n, more] = useMore(pool.length, f);
  const count = new Map(list.map((e) => [e.cardId, e.count]));
  const [here, there] = inSecond ? [secondReport, report] : [report, secondReport];
  const wrong = new Set((here?.problems ?? []).flatMap((p) => p.cardIds ?? []));
  const problems = [...(here?.valid === false ? here.problems.slice(0, 2).map((p) => p.message) : []), ...(there?.valid === false ? [`${names[inSecond ? "primary" : "secondary"]}: ${firstProblem(there)}`] : [])];
  /** What was in the second deck under each leader: picking them again brings it back. */
  const before = useRef(new Map<string, PairDraft>());
  /** Another leader. The second deck may have been built for the old one. */
  const lead = (leaderId: string | null) => {
    let next = pairForLeader(pair, d.leaderId, leaderId, d.id, h.data.decks, h.snap);
    const emptied = !!pair?.cards.length && !next?.cards.length;
    if (emptied && d.leaderId) before.current.set(d.leaderId, pair);
    const back = leaderId && !next?.cards.length ? before.current.get(leaderId) : undefined;
    if (back) {
      next = back;
      h.say(`The ${names.secondary} you had for this ${leaderName} is back.`);
    } else if (emptied) h.say(`The ${names.secondary} is empty again: it was built for another ${leaderName}.`);
    onChange({ ...d, leaderId, pair: next });
  };
  const show = (to: DeckKind) => {
    setLeading(false);
    setPart(to);
    // A search for one deck's cards seldom fits the other's.
    setF(ANY);
  };
  const change = (id: string, by: number) => {
    const next = (count.get(id) ?? 0) + by;
    if (by > 0 && next > allowed(id)) return h.say(`You have ${allowed(id)} ${allowed(id) === 1 ? "copy" : "copies"} of ${h.cards.get(id)?.name}.`);
    const rest = list.filter((e) => e.cardId !== id);
    const cards = next > 0 ? [...rest, { cardId: id, count: next }] : rest;
    cards.sort((a, b) => (h.cards.get(a.cardId)?.name ?? "").localeCompare(h.cards.get(b.cardId)?.name ?? ""));
    setList(cards);
  };
  const save = () => {
    let id: string | null = null;
    void h
      .act(async () => {
        const name = d.name.trim();
        const main: DeckInput = { id: d.id, name, description: d.description, cards: d.cards, leaderId: d.leaderId, ...(d.prints ? { prints: d.prints } : {}) };
        const saved = brought ? (await h.driver.saveDeckPair(main, { ...pair, name: pair.name.trim() || `${name} ${names.secondary}`.slice(0, 80), kind: "secondary" }))[0] : await h.driver.saveDeck(main);
        id = saved.id;
      }, `${d.name.trim()} is saved.`)
      .then((ok) => ok && onDone(id));
  };
  const total = list.reduce((n, e) => n + e.count, 0);
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">{leading ? `Choose your ${leaderName}` : inSecond ? names.secondary : d.id ? "Edit deck" : "New deck"}</h1>
        <span className="hub-space" />
        {leading && leader && <Cta onClick={() => setLeading(false)}>Keep {leader.name}</Cta>}
        {!leading && <Cta onClick={() => setFinishing(true)}>Finish it for me</Cta>}
        <Cta onClick={() => (d === start ? onDone(null) : setLeaving(true))}>Leave without saving</Cta>
      </div>
      <div className="hub-row">
        <Filters value={f} onChange={setF} />
        {fits && (
          <button type="button" className="decks-fil" aria-pressed={!anyElement} onClick={() => setAnyElement(!anyElement)}>
            Only cards that fit the {leader ? leaderName : "deck"}
          </button>
        )}
      </div>
      <div className="decks-build">
        <div key={leading ? "leader" : part} className="hub-scroll cards" onScroll={more} role="group" aria-label="Your cards">
          {leading && <p className="hub-text decks-hint">Pick the {leaderName} that leads this deck. {d.cards.length ? "Its other cards stay" : "The other cards come next"}{pair?.cards.length && rule?.leaderStats ? `, but the ${names.secondary} starts again empty` : ""}.</p>}
          {!leading && inSecond && <p className="hub-text decks-hint">Now pick the cards of your {names.secondary}.</p>}
          {pool.length === 0 && <p className="hub-text">No card matches.</p>}
          <div className="decks-cards five">
            {pool.slice(0, n).map((c) => (
              <button
                key={c.id}
                type="button"
                {...over.hover(c)}
                className={cx("decks-card", !leading && (count.get(c.id) ?? 0) >= allowed(c.id) && "out")}
                aria-label={leading ? `Make ${c.name} the ${leaderName}` : `Add ${c.name}, ${count.get(c.id) ?? 0} in the ${inSecond ? names.secondary : "deck"}`}
                onClick={() => (leading ? (lead(c.id), show("primary")) : change(c.id, 1))}
                onContextMenu={(e) => {
                  e.preventDefault();
                  h.zoom(c);
                }}
              >
                <HubCard card={c} w={206} h={288} />
                {!leading && (count.has(c.id) || Number.isFinite(allowed(c.id))) && (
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
              <button type="button" className="decks-line" aria-pressed={leading} aria-label={leader ? `${leaderName}: ${leader.name}. Change it` : `Pick a ${leaderName}`} onClick={() => (setF(ANY), setLeading(!leading))}>
                {leader && cardPicture(leader, h.snap) && <i className="strip" style={{ backgroundImage: `url("${cardPicture(leader, h.snap)}")` }} />}
                <em>{leaderName}</em>
                <b>{leader?.name ?? "Nobody yet"}</b>
              </button>
              {leader && (
                <button type="button" className="hub-link" onClick={() => lead(null)}>
                  Without
                </button>
              )}
            </div>
          )}
          {pair && (
            <Pills
              label="Deck to fill"
              value={part}
              onPick={show}
              list={[
                { id: "primary", name: `${names.primary} ${deckSize(d)}` },
                { id: "secondary", name: `${names.secondary} ${pair.cards.reduce((n, e) => n + e.count, 0)}` },
              ]}
            />
          )}
          <div className="count">
            <span className={(inSecond ? secondReport : report)?.valid === false ? "bad" : undefined}>
              {total} cards{here ? ` (${here.maxSize === here.minSize ? `needs ${here.minSize}` : here.maxSize === null ? `at least ${here.minSize}` : `${here.minSize} to ${here.maxSize}`})` : ""}
            </span>
          </div>
          <div className="hub-scroll" role="group" aria-label={inSecond ? `${names.secondary} list` : "Deck list"}>
            {list.map((e) => {
              const c = h.cards.get(e.cardId);
              const strip = cardPicture(c, h.snap);
              const el = c && h.snap.elements.find((x) => x.id === elementIds(c, h.snap)[0]);
              return (
                <div key={e.cardId} className={cx("decks-line", wrong.has(e.cardId) && "wrong")} {...over.hover(c)}>
                  {strip && <i className="strip" style={{ backgroundImage: `url("${strip}")` }} />}
                  <span className="n">{e.count}</span>
                  {el && <i className="hub-el" style={{ background: el.data.color }} />}
                  <button type="button" className="decks-name" disabled={!c} aria-label={c && `Look at ${c.name}`} onClick={() => c && h.zoom(c)}>
                    <b>{c?.name ?? "A card no longer in the game"}</b>
                  </button>
                  <button type="button" className="step" aria-label={`Take out one ${c?.name ?? "missing card"}`} onClick={() => change(e.cardId, -1)}>
                    −
                  </button>
                  <button type="button" className="step" disabled={!c || e.count >= allowed(e.cardId)} aria-label={`Add one more ${c?.name ?? "missing card"}`} onClick={() => change(e.cardId, 1)}>
                    +
                  </button>
                </div>
              );
            })}
          </div>
          {problems.map((p) => (
            <p key={p} className="hub-text decks-bad">
              {p}
            </p>
          ))}
          {pair && !inSecond && !leading && pair.cards.length === 0 && d.cards.length > 0 && <Cta onClick={() => show("secondary")}>Next: {names.secondary}</Cta>}
          <Cta hot disabled={h.busy || !d.name.trim()} onClick={save}>
            Save deck
          </Cta>
        </Panel>
      </div>
      {finishing && (
        <div className="decks-finish">
          <FinishDeckDialog
            deck={{ cards: list, leaderId: d.leaderId, kind: part, formatId: null, deckId: inSecond ? pair.id : d.id }}
            cards={h.cards}
            snap={h.snap}
            suggest={h.driver.finishDeck}
            hover={over.hover}
            onClose={() => setFinishing(false)}
            onAdd={(cards) => {
              setFinishing(false);
              setList(cards);
            }}
          />
        </div>
      )}
      {over.overlay}
      {leaving && <Ask title="Leave without saving?" text="The changes to this deck are lost." yes="Leave" onNo={() => setLeaving(false)} onYes={() => onDone(null)} />}
    </>
  );
}
