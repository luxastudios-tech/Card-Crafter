// Everything about a run except its look: the fights and who turns up in
// them, the cards and upgrades offered, Health that carries over, prizes.
import { BackgroundPicker } from "../table/BackgroundPicker";
import { useMemo, useState, type ReactNode } from "react";
import type { Asset, Card, Deck, Screen, SetupSnapshot } from "../api/types";
import { SCREEN_PRESETS, presetBackground, type ScreenPreset } from "../campaigns/model";
import { BoardSelect, BringsSecond, DeckSelect } from "../campaigns/StopInspector";
import { ImageSelect } from "../components/ImageSelect";
import { CardSelect, RewardsEditor } from "../progression/RewardsEditor";
import { Check, NumberInput } from "../setup/controls";
import { BonusTable } from "./BonusTable";
import { MAX_FIGHTS, bonusText, foeName, foesOf, newUpgrade } from "./model";
import type { Foe, OfferCard, Run, Upgrade } from "./types";

/** The run's backdrop: a ready one to pick, then `children` design it. */
export function RunLook({ run, onChange, disabled, children }: { run: Run; onChange: (r: Run) => void; disabled?: boolean; children: (s: Screen) => ReactNode }) {
  const start = (p: ScreenPreset) => onChange({ ...run, screen: { id: "run", name: "Run", ...presetBackground(p) } });
  return (
    <div className="stack">
      <p className="small muted">This lies behind the run&apos;s fights and offers, which Homebrew draws in the middle. Add pictures, moving scenery and texts around them.</p>
      <div className="row wrap">
        <label>
          {run.screen ? "Start again from" : "Start from"}
          <select value="" disabled={disabled} onChange={(e) => e.target.value && start(e.target.value as ScreenPreset)}>
            <option value="">Choose a look…</option>
            {SCREEN_PRESETS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        {run.screen && (
          <button type="button" disabled={disabled} onClick={() => onChange({ ...run, screen: undefined })}>
            Use the plain look
          </button>
        )}
      </div>
      {run.screen ? children(run.screen) : <p className="muted">This run shows a plain screen in your theme&apos;s colors.</p>}
    </div>
  );
}

export interface RunEditorProps {
  run: Run;
  snap: SetupSnapshot;
  cards: Card[];
  decks: Deck[];
  images: Asset[];
  problems: string[];
  disabled?: boolean;
  onChange: (r: Run) => void;
  onlyCards: string[];
  /** Change the cards found only here, and the run, in one go. */
  onOnlyCards: (ids: string[], r: Run) => void;
  onDuplicate: () => void;
  onDelete: () => void;
}

const whole = (v: number | null | undefined, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

export function RunEditor(p: RunEditorProps) {
  const { run, snap, decks, images, disabled } = p;
  const set = (patch: Partial<Run>) => p.onChange({ ...run, ...patch });
  const live = useMemo(() => p.cards.filter((c) => !c.deletedAt), [p.cards]);
  const names = useMemo(() => ({ opponents: new Map(snap.aiOpponents.map((o) => [o.id, o.name])), decks: new Map(decks.map((d) => [d.id, d.name])) }), [snap, decks]);
  const foes = run.foes ?? [];
  const setFoe = (i: number, patch: Partial<Foe>) => set({ foes: foes.map((f, j) => (j === i ? { ...f, ...patch } : f)) });
  const starters = run.starters ?? [];
  const mainDecks = decks.filter((d) => d.kind !== "secondary");
  const carry = run.carry;
  const prizes = run.prizes ?? [];
  return (
    <div className="stack run-editor">
      {p.problems.map((t) => (
        <p key={t} className="small danger-text">
          {t}
        </p>
      ))}
      <section className="panel stack" aria-label="About the run">
        <h3>About the run</h3>
        <div className="row wrap">
          <label>
            Name
            <input aria-label="Run name" value={run.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
          </label>
          <NumberInput label="Fights to win" value={run.fights} min={1} max={MAX_FIGHTS} disabled={disabled} onChange={(v) => set({ fights: whole(v, 1, MAX_FIGHTS) })} />
          <label>
            Who begins
            <select value={run.first ?? ""} disabled={disabled} onChange={(e) => set({ first: (e.target.value || undefined) as Run["first"] })}>
              <option value="">As the game&apos;s rules say</option>
              <option value="player">The player</option>
              <option value="opponent">The opponent</option>
            </select>
          </label>
          <label>
            Picture in the list
            <ImageSelect label="Run picture" kind="artwork" value={run.imageAssetId ?? null} images={images} emptyLabel="Its look" disabled={disabled} onChange={(id) => set({ imageAssetId: id ?? undefined })} />
          </label>
        </div>
        <label>
          Description
          <textarea rows={2} value={run.description ?? ""} maxLength={600} disabled={disabled} onChange={(e) => set({ description: e.target.value || undefined })} />
        </label>
        <BackgroundPicker value={run.tableBackground} images={images} usual="The game's table" disabled={disabled} onChange={(tableBackground) => set({ tableBackground })} />
        <h4>Decks to start with</h4>
        <p className="small muted">The player picks one. Small decks make each new card count. Build them in the Deck Builder; they need not be among the decks you publish.</p>
        <div className="row wrap">
          {starters.map((id) => (
            <span key={id} className="badge">
              {names.decks.get(id) ?? "A missing deck"}{" "}
              <button type="button" className="link" disabled={disabled} aria-label={`Remove ${names.decks.get(id) ?? "missing deck"}`} onClick={() => set({ starters: starters.filter((x) => x !== id) })}>
                ×
              </button>
            </span>
          ))}
          <DeckSelect label="Add a deck to start with" value="" decks={mainDecks.filter((d) => !starters.includes(d.id))} empty="Choose a deck…" disabled={disabled || starters.length >= 20} onChange={(id) => id && set({ starters: [...starters, id] })} />
        </div>
        {starters.map((id) => (
          <BringsSecond key={id} deck={id} decks={decks} snap={snap} />
        ))}
      </section>

      <section className="panel stack" aria-label="Opponents">
        <h3>Opponents</h3>
        <p className="small muted">Each fight draws one of the opponents that can turn up in it, nobody twice before everyone had a turn. A boss comes before all others.</p>
        <Fights run={run} names={names} />
        {foes.map((f, i) => (
          <div key={i} className="run-row" role="group" aria-label={`Opponent ${i + 1}`}>
            <div className="row wrap">
              <label>
                Opponent
                <select
                  value={f.opponent ?? (f.easy ? "easy" : "normal")}
                  disabled={disabled}
                  onChange={(e) => {
                    const v = e.target.value;
                    const o = snap.aiOpponents.find((x) => x.id === v);
                    const d = o?.data.deck;
                    const deck = d?.type === "always" ? d.deckId : f.deck || (o?.data.suggestedDeckId ?? "");
                    setFoe(i, o ? { opponent: v, easy: undefined, deck } : { opponent: undefined, easy: v === "easy" || undefined });
                  }}
                >
                  <option value="normal">The computer</option>
                  <option value="easy">The computer, easy</option>
                  {f.opponent && !names.opponents.has(f.opponent) && <option value={f.opponent}>A missing opponent</option>}
                  {snap.aiOpponents.map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.name}
                    </option>
                  ))}
                </select>
              </label>
              <DeckSelect label="Its deck" value={f.deck} decks={mainDecks} empty="Choose a deck…" disabled={disabled} onChange={(deck) => setFoe(i, { deck: deck ?? "" })} />
              <BoardSelect value={f.scenario} snap={snap} disabled={disabled} onChange={(scenario) => setFoe(i, { scenario })} />
              <label>
                Shown as
                <input value={f.name ?? ""} maxLength={60} placeholder={foeName({ ...f, name: "" }, names)} disabled={disabled} onChange={(e) => setFoe(i, { name: e.target.value || undefined })} />
              </label>
            </div>
            <BringsSecond deck={f.deck} decks={decks} snap={snap} />
            <div className="row wrap">
              <NumberInput label="From fight" value={f.from ?? 1} min={1} max={run.fights} disabled={disabled} onChange={(v) => setFoe(i, fightsOf(whole(v, 1, run.fights), f.to, run.fights))} />
              <NumberInput label="To fight" value={Math.min(f.to ?? run.fights, run.fights)} min={1} max={run.fights} disabled={disabled} onChange={(v) => setFoe(i, fightsOf(f.from, whole(v, 1, run.fights), run.fights, true))} />
              <Check label="A boss" checked={!!f.boss} disabled={disabled} onChange={(on) => setFoe(i, { boss: on || undefined })} />
              <button type="button" className="small danger" disabled={disabled} aria-label={`Remove opponent ${i + 1}`} onClick={() => set({ foes: foes.filter((_, j) => j !== i) })}>
                Remove
              </button>
            </div>
          </div>
        ))}
        <div className="row wrap">
          <button type="button" disabled={disabled || foes.length >= 200} onClick={() => set({ foes: [...foes, { deck: "" }] })}>
            Add an opponent
          </button>
          <button type="button" disabled={disabled || foes.length >= 200} onClick={() => set({ foes: [...foes, { deck: "", boss: true, from: run.fights }] })}>
            Add a boss for the last fight
          </button>
        </div>
      </section>

      <Offers {...p} live={live} set={set} />
      <Upgrades {...p} live={live} set={set} />

      <section className="panel stack" aria-label="Between fights">
        <h3>Between fights</h3>
        <div className="row wrap">
          <Check label="The player may remove a card instead" checked={run.canRemove !== false} disabled={disabled} onChange={(on) => set({ canRemove: on ? undefined : false })} />
          {run.canRemove !== false && <NumberInput label="Never fewer cards than" value={run.minCards} min={1} max={500} disabled={disabled} onChange={(v) => set({ minCards: whole(v, 1, 500) })} />}
        </div>
        <label>
          Carries over from fight to fight
          <select value={carry?.resource ?? ""} disabled={disabled} onChange={(e) => set({ carry: e.target.value ? { afterWin: 0, restEvery: 3, rest: 50, ...carry, resource: e.target.value } : undefined })}>
            <option value="">Nothing: every fight starts fresh</option>
            {carry && !snap.resources.some((r) => r.id === carry.resource) && <option value={carry.resource}>Something that is gone</option>}
            {snap.resources.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
          </select>
        </label>
        {carry && (
          <div className="row wrap">
            <NumberInput label="Given back after each win, % of what is missing" value={carry.afterWin} min={0} max={100} disabled={disabled} onChange={(v) => set({ carry: { ...carry, afterWin: whole(v, 0, 100) } })} />
            <NumberInput label="A rest stop after every … fights (0: none)" value={carry.restEvery} min={0} max={MAX_FIGHTS} disabled={disabled} onChange={(v) => set({ carry: { ...carry, restEvery: whole(v, 0, MAX_FIGHTS) } })} />
            {carry.restEvery > 0 && <NumberInput label="A rest stop gives back, % of what is missing" value={carry.rest} min={0} max={100} disabled={disabled} onChange={(v) => set({ carry: { ...carry, rest: whole(v, 0, 100) } })} />}
          </div>
        )}
      </section>

      <section className="panel stack" aria-label="Prizes">
        <h3>Prizes</h3>
        <p className="small muted">A run ends with the first loss or the last win. The player then gets every prize they have won enough fights for. The run&apos;s cards and upgrades stay in the run.</p>
        {prizes.map((z, i) => (
          <div key={i} className="run-row" role="group" aria-label={`Prize ${i + 1}`}>
            <div className="row wrap">
              <NumberInput label="For this many wins" value={z.wins} min={1} max={run.fights} disabled={disabled} onChange={(v) => set({ prizes: prizes.map((x, j) => (j === i ? { ...x, wins: whole(v, 1, run.fights) } : x)) })} />
              <button type="button" className="small danger" disabled={disabled} aria-label={`Remove prize ${i + 1}`} onClick={() => set({ prizes: prizes.filter((_, j) => j !== i) })}>
                Remove
              </button>
            </div>
            <RewardsEditor value={z.rewards} snap={snap} cards={live} disabled={disabled} onChange={(rewards) => set({ prizes: prizes.map((x, j) => (j === i ? { ...x, rewards: rewards ?? [] } : x)) })} />
          </div>
        ))}
        <div>
          <button type="button" disabled={disabled || prizes.length >= 50} onClick={() => set({ prizes: [...prizes, { wins: Math.min(run.fights, (prizes[prizes.length - 1]?.wins ?? 0) + 1), rewards: [] }] })}>
            Add a prize
          </button>
        </div>
      </section>

      <div className="row wrap">
        <button type="button" disabled={disabled} onClick={p.onDuplicate}>
          Duplicate the run
        </button>
        <button type="button" className="danger" disabled={disabled} onClick={p.onDelete}>
          Delete the run
        </button>
      </div>
    </div>
  );
}

/** The fights someone turns up in; the end just changed wins over the other. */
function fightsOf(from: number | undefined, to: number | undefined, fights: number, toWins = false): Pick<Foe, "from" | "to"> {
  let [a, b] = [from ?? 1, to ?? fights];
  if (a > b) [a, b] = toWins ? [b, b] : [a, a];
  return { from: a > 1 ? a : undefined, to: b < fights ? b : undefined };
}

/** Who can turn up in each fight, at a glance. */
function Fights({ run, names }: { run: Run; names: Parameters<typeof foeName>[1] }) {
  if (!run.foes?.length) return null;
  return (
    <ol className="run-fights" aria-label="Who turns up in each fight">
      {Array.from({ length: run.fights }, (_, i) => i + 1).map((n) => {
        const here = foesOf(run, n);
        const boss = here.some((f) => f.boss);
        return (
          <li key={n} className={here.length ? (boss ? "boss" : undefined) : "empty"}>
            <b>{boss ? "♛ " : ""}{n}</b>
            <span>{here.length ? here.map((f) => foeName(f, names)).join(", ") : "Nobody"}</span>
          </li>
        );
      })}
    </ol>
  );
}

type PartProps = RunEditorProps & { live: Card[]; set: (patch: Partial<Run>) => void };

function Offers({ run, snap, live, set, disabled }: PartProps) {
  const list = run.cards ?? [];
  const [kind, setKind] = useState("");
  const byId = new Map(live.map((c) => [c.id, c]));
  const total = list.reduce((n, c) => n + (c.weight ?? 1), 0);
  const has = new Set(list.map((c) => c.cardId));
  const setCard = (i: number, patch: Partial<OfferCard>) => set({ cards: list.map((c, j) => (j === i ? { ...c, ...patch } : c)) });
  const more = live.filter((c) => !has.has(c.id) && (!kind || c.cardTypeId === kind));
  return (
    <section className="panel stack" aria-label="Cards to take">
      <h3>Cards to take</h3>
      <div className="row wrap">
        <NumberInput label="Cards to choose from after a win (0: none)" value={run.cardOffers} min={0} max={6} disabled={disabled} onChange={(v) => set({ cardOffers: whole(v, 0, 6) })} />
      </div>
      {run.cardOffers > 0 && (
        <>
          <p className="small muted">{list.length ? `${list.length} ${list.length === 1 ? "card" : "cards"} can be offered. A card with twice the odds comes up twice as often.` : "Add the cards that can be offered."}</p>
          <ul className="run-cards" aria-label="Cards that can be offered">
            {list.map((c, i) => {
              const name = byId.get(c.cardId)?.name ?? "A missing card";
              return (
                <li key={c.cardId}>
                  <span>{name}</span>
                  <NumberInput label="Odds" value={c.weight ?? 1} min={1} max={1000} disabled={disabled} onChange={(v) => setCard(i, { weight: whole(v, 1, 1000) })} />
                  <NumberInput label="After wins" value={c.from ?? 1} min={1} max={run.fights} disabled={disabled} onChange={(v) => setCard(i, { from: whole(v, 1, run.fights) > 1 ? whole(v, 1, run.fights) : undefined })} />
                  <small className="muted">{Math.round(((c.weight ?? 1) / total) * 1000) / 10}%</small>
                  <button type="button" className="link" disabled={disabled} aria-label={`Stop offering ${name}`} onClick={() => set({ cards: list.filter((_, j) => j !== i) })}>
                    ×
                  </button>
                </li>
              );
            })}
          </ul>
          <div className="row wrap">
            <label>
              Card type
              <select value={kind} onChange={(e) => setKind(e.target.value)}>
                <option value="">All types</option>
                {snap.cardTypes.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            </label>
            <CardSelect label="Add a card" value="" cards={more} disabled={disabled} onChange={(cardId) => cardId && set({ cards: [...list, { cardId }] })} />
            <button type="button" disabled={disabled || !more.length} onClick={() => set({ cards: [...list, ...more.map((c) => ({ cardId: c.id }))] })}>
              Add {more.length === 1 ? "this card" : `all ${more.length}`}
            </button>
            {list.length > 0 && (
              <button type="button" disabled={disabled} onClick={() => set({ cards: [] })}>
                Remove all
              </button>
            )}
          </div>
        </>
      )}
    </section>
  );
}

function Upgrades({ run, snap, live, images, set, disabled, onlyCards, onOnlyCards }: PartProps) {
  const list = run.upgrades ?? [];
  const [open, setOpen] = useState<string | null>(null);
  const change = (i: number, patch: Partial<Upgrade>) => list.map((u, j) => (j === i ? { ...u, ...patch } : u));
  const setUp = (i: number, patch: Partial<Upgrade>) => set({ upgrades: change(i, patch) });
  return (
    <section className="panel stack" aria-label="Upgrades">
      <h3>Upgrades</h3>
      <p className="small muted">An upgrade helps the player in every fight until the run ends: with extra resources and cards, or with a card whose abilities work all match long without being played. Build that card like any other, with the ability editor.</p>
      <div className="row wrap">
        <NumberInput label="Upgrades to choose from after a win (0: none)" value={run.upgradeOffers} min={0} max={6} disabled={disabled} onChange={(v) => set({ upgradeOffers: whole(v, 0, 6) })} />
      </div>
      {list.map((u, i) => {
        const card = live.find((c) => c.id === u.cardId);
        const about = [bonusText(u.bonus, snap), card?.name].filter(Boolean).join(", ");
        return (
          <div key={u.id} className="run-row" role="group" aria-label={u.name || `Upgrade ${i + 1}`}>
            <div className="row wrap">
              <button type="button" className="link" aria-expanded={open === u.id} onClick={() => setOpen(open === u.id ? null : u.id)}>
                {u.name || "No name"}
              </button>
              <span className={about ? "small muted" : "small danger-text"}>{about || "It does nothing yet."}</span>
              <span className="spacer" />
              <button type="button" className="small danger" disabled={disabled} aria-label={`Remove ${u.name || `upgrade ${i + 1}`}`} onClick={() => set({ upgrades: list.filter((_, j) => j !== i) })}>
                Remove
              </button>
            </div>
            {open === u.id && (
              <>
                <div className="row wrap">
                  <label>
                    Name
                    <input aria-label="Upgrade name" value={u.name} maxLength={60} disabled={disabled} onChange={(e) => setUp(i, { name: e.target.value })} />
                  </label>
                  <label>
                    Picture
                    <ImageSelect label="Upgrade picture" kind="icons" value={u.iconAssetId ?? null} images={images} emptyLabel="Its card, or a gem" disabled={disabled} onChange={(id) => setUp(i, { iconAssetId: id ?? undefined })} />
                  </label>
                </div>
                <label>
                  What players read (empty: Homebrew writes it)
                  <textarea rows={2} value={u.text ?? ""} maxLength={300} disabled={disabled} onChange={(e) => setUp(i, { text: e.target.value || undefined })} />
                </label>
                <div className="row wrap">
                  <CardSelect
                    label="A card that works all match long"
                    value={u.cardId ?? ""}
                    cards={live}
                    disabled={disabled}
                    onChange={(cardId) => setUp(i, { cardId: cardId || undefined })}
                  />
                  {u.cardId && (
                    <Check
                      label="Never found elsewhere"
                      checked={onlyCards.includes(u.cardId)}
                      disabled={disabled}
                      onChange={(on) => onOnlyCards(on ? [...onlyCards, u.cardId!] : onlyCards.filter((x) => x !== u.cardId), run)}
                    />
                  )}
                </div>
                <BonusTable value={u.bonus} snap={snap} disabled={disabled} onChange={(bonus) => setUp(i, { bonus })} />
                <div className="row wrap">
                  <NumberInput label="Odds" value={u.weight ?? 1} min={1} max={1000} disabled={disabled} onChange={(v) => setUp(i, { weight: whole(v, 1, 1000) })} />
                  <NumberInput label="Times one run can have it" value={u.limit ?? 1} min={1} max={20} disabled={disabled} onChange={(v) => setUp(i, { limit: whole(v, 1, 20) })} />
                  <NumberInput label="Offered after this many wins" value={u.from ?? 1} min={1} max={run.fights} disabled={disabled} onChange={(v) => setUp(i, { from: whole(v, 1, run.fights) > 1 ? whole(v, 1, run.fights) : undefined })} />
                </div>
              </>
            )}
          </div>
        );
      })}
      <div>
        <button
          type="button"
          disabled={disabled || list.length >= 200}
          onClick={() => {
            const u = newUpgrade(list.length + 1);
            set({ upgrades: [...list, u] });
            setOpen(u.id);
          }}
        >
          Add an upgrade
        </button>
      </div>
    </section>
  );
}
