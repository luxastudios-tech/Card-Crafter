// The event builder: one event with its days, banner, currency, goods,
// quests, campaigns and tracks. Everything ticked here gets its days.
import { BackgroundPicker } from "../table/BackgroundPicker";
import type { ReactNode } from "react";
import { Link } from "react-router-dom";
import type { Asset, Card, Deck, GameRules, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { GoalList } from "../progression/GoalEditor";
import { currencies } from "../progression/goals";
import type { Exchange } from "../progression/goalTypes";
import { Check, NumberInput } from "../setup/controls";
import { DatesField, addDays, today, upcoming, whenText } from "../shop/dates";
import { BannerView } from "./Banner";
import { BannerEditor } from "./BannerEditor";
import { MEMBER_KINDS, candidates, eventOf, eventProblems, setEvent, setMember, type MemberKind } from "./model";
import type { Leftover, LiveEvent } from "./types";

const WORDS: Record<MemberKind, { title: string; none: ReactNode }> = {
  currencies: { title: "Its currency", none: <>The game has no currency of this kind. <Link to="/rewards">Add one under Rewards</Link></> },
  items: { title: "In the shop", none: <Link to="/shop">Put things in a shop first</Link> },
  packs: { title: "Card packs", none: <Link to="/packs">Make a pack first</Link> },
  decks: { title: "Decks for sale", none: <Link to="/shop">Sell a deck in the shop first</Link> },
  campaigns: { title: "Campaigns", none: <Link to="/campaigns">Make a campaign first</Link> },
  tracks: { title: "Reward tracks", none: "Make one under Reward tracks first." },
};
const whole = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

export function EventEditor({ event: e, snap, cards, decks, images, disabled, onRules, onDelete, onDuplicate }: { event: LiveEvent; /** With the unsaved changes. */ snap: SetupSnapshot; cards: Card[]; decks: Deck[]; images: Asset[]; disabled?: boolean; onRules: (r: GameRules) => void; onDelete: () => void; onDuplicate: () => void }) {
  const rules = snap.rules;
  const set = (patch: Partial<LiveEvent>) => onRules(setEvent(rules, { ...e, ...patch }));
  const names = { card: (id: string) => cards.find((c) => c.id === id)?.name, deck: (id: string) => decks.find((d) => d.id === id)?.name };
  const problems = eventProblems(rules, e);
  const shops = (rules.campaigns?.shops ?? []).filter((s) => !s.campaign);
  return (
    <div className="stack" role="group" aria-label={`Event ${e.name}`}>
      <div className="row wrap">
        <label>
          Name
          <input value={e.name} maxLength={60} disabled={disabled} onChange={(x) => set({ name: x.target.value })} />
        </label>
        <NumberInput label="Tell players so many days before" value={e.announce ?? 0} min={0} max={60} disabled={disabled} onChange={(v) => set({ announce: whole(v, 0, 60) || undefined })} />
        <span className="spacer" />
        <button type="button" disabled={disabled} onClick={onDuplicate}>
          Duplicate
        </button>
        <button type="button" className="danger" disabled={disabled} onClick={onDelete}>
          Delete the event
        </button>
      </div>
      <DatesField of={e.name || "the event"} value={e.dates} fixed canRepeat disabled={disabled} onChange={(dates) => set({ dates: dates ?? {} })} />
      {problems.length > 0 && (
        <Notice kind="warning">
          {problems.map((p) => (
            <div key={p}>{p}</div>
          ))}
        </Notice>
      )}
      <label>
        Description, on the events page
        <textarea rows={2} value={e.description ?? ""} maxLength={600} disabled={disabled} onChange={(x) => set({ description: x.target.value || undefined })} />
      </label>
      <fieldset className="stack tight">
        <legend>Banner</legend>
        <BannerView banner={{ ...e.banner, title: e.banner.title || e.name }} until={upcoming(e.dates)?.until} />
        <BannerEditor value={e.banner} images={images} titleHint={e.name} disabled={disabled} onChange={(banner) => set({ banner })} />
        {shops.length > 0 && (
          <div className="row wrap" role="group" aria-label="Shops with the banner">
            <span className="small muted">Also at the top of</span>
            {shops.map((s) => (
              <Check key={s.id} label={s.name} checked={!!e.shops?.includes(s.id)} disabled={disabled} onChange={(on) => set({ shops: on ? [...(e.shops ?? []), s.id] : e.shops?.filter((x) => x !== s.id) })} />
            ))}
          </div>
        )}
      </fieldset>
      <BackgroundPicker value={e.tableBackground} images={images} usual="The game's table" disabled={disabled} onChange={(tableBackground) => set({ tableBackground })} />
      <p className="small muted">While the event is on, every match is played on this table, unless the player chose a table look or the match belongs to a campaign, run or tournament with a background of its own.</p>
      <h3>What comes and goes with it</h3>
      <p className="small muted">Tick what belongs to the event. It is there only on the event&apos;s days, and follows when you change them. Untick it and it is there all the time again.</p>
      <div className="live-members">
        {MEMBER_KINDS.map((kind) => {
          const all = candidates(rules, kind, names);
          return (
            <fieldset key={kind} className="stack tight" aria-label={WORDS[kind].title}>
              <legend>{WORDS[kind].title}</legend>
              {!all.length && <span className="small muted">{WORDS[kind].none}</span>}
              {all.map((m) => {
                const owner = eventOf(rules.live, kind, m.id);
                const other = owner && owner.id !== e.id ? owner.name : null;
                return <Check key={m.id} label={other ? `${m.name} (in ${other})` : m.name} checked={owner?.id === e.id} disabled={disabled || !!other} onChange={(on) => onRules(setMember(rules, e.id, kind, m.id, on))} />;
              })}
              {kind === "currencies" && !!e.currencies?.length && <LeftoverFields event={e} rules={rules} disabled={disabled} onChange={(leftover) => set({ leftover })} />}
            </fieldset>
          );
        })}
      </div>
      <h3>Quests</h3>
      <p className="small muted">Each can be done once while the event is on. What a player does before it begins does not count.</p>
      <GoalList title="Event quests" word="quest" goals={e.quests ?? []} snap={snap} cards={cards} images={images} disabled={disabled} onChange={(quests) => set({ quests })} />
    </div>
  );
}

function LeftoverFields({ event: e, rules, disabled, onChange }: { event: LiveEvent; rules: GameRules; disabled?: boolean; onChange: (l: Leftover) => void }) {
  const l = e.leftover ?? { type: "expire" as const };
  // Only a currency that stays can take what is left.
  const into = currencies(rules).filter((c) => {
    const own = rules.progression?.currencies?.find((x) => x.id === c.id);
    return !own || (!own.expires && !e.currencies?.includes(c.id));
  });
  const ex: Exchange = l.type === "convert" ? l.into : { ...(into[0]?.id ? { to: into[0].id } : {}), per: 10, gives: 1 };
  const setEx = (patch: Partial<Exchange>) => {
    const next = { ...ex, ...patch };
    if (!next.to) delete next.to;
    onChange({ type: "convert", into: next });
  };
  return (
    <div className="stack tight">
      <label>
        What is left when it ends
        <select value={l.type} disabled={disabled} onChange={(x) => onChange(x.target.value === "convert" ? { type: "convert", into: ex } : { type: x.target.value as "expire" | "keep" })}>
          <option value="expire">Is gone</option>
          <option value="keep">Stays for the next time</option>
          <option value="convert" disabled={!into.length}>
            Becomes another currency{into.length ? "" : " (the game has no other)"}
          </option>
        </select>
      </label>
      {l.type === "convert" && (
        <div className="row wrap" role="group" aria-label="Exchange">
          <NumberInput label="Every" value={ex.per} min={1} max={1000000} disabled={disabled} onChange={(v) => setEx({ per: whole(v, 1, 1000000) })} />
          <NumberInput label="Become" value={ex.gives} min={1} max={1000000} disabled={disabled} onChange={(v) => setEx({ gives: whole(v, 1, 1000000) })} />
          <label>
            Of
            <select value={ex.to ?? ""} disabled={disabled} onChange={(x) => setEx({ to: x.target.value })}>
              {!into.some((c) => c.id === (ex.to ?? "")) && <option value={ex.to ?? ""}>A currency that does not stay</option>}
              {into.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </label>
        </div>
      )}
    </div>
  );
}

/** The next twelve months with every event in its place. */
export function EventYear({ events, onPick }: { events: LiveEvent[]; onPick: (id: string) => void }) {
  const now = today();
  const from = `${now.slice(0, 8)}01`;
  const start = new Date(`${from}T12:00:00`);
  const end = new Date(start.getFullYear() + 1, start.getMonth(), 1, 12);
  const at = (day: string) => Math.max(0, Math.min(100, ((new Date(`${day}T12:00:00`).getTime() - start.getTime()) / (end.getTime() - start.getTime())) * 100));
  const rows = events.flatMap((e) => {
    const d = upcoming(e.dates, now);
    return d ? [{ e, a: d.from ? at(d.from) : 0, b: d.until ? at(addDays(d.until, 1)) : 100, when: whenText(e.dates, now) }] : [];
  });
  const shown = rows.filter((r) => r.a < 100);
  if (!shown.length) return null;
  return (
    <div className="live-year" role="group" aria-label="The next twelve months">
      <div className="live-months" aria-hidden>
        {Array.from({ length: 12 }, (_, i) => (
          <span key={i}>{new Date(start.getFullYear(), start.getMonth() + i, 1).toLocaleDateString(undefined, { month: "short" })}</span>
        ))}
      </div>
      {shown.map(({ e, a, b, when }) => (
        <div key={e.id} className="live-year-row">
          <span className="live-now" style={{ left: `${at(now)}%` }} />
          <button type="button" style={{ left: `${a}%`, width: `${Math.max(0.6, b - a)}%`, ...(e.banner.color ? { background: e.banner.color, color: "#fff" } : {}) }} title={`${e.name}: ${when ?? "always"}`} onClick={() => onPick(e.id)}>
            {e.name}
          </button>
        </div>
      ))}
    </div>
  );
}
