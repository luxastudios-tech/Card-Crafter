// Everything about one stop: when it opens, what happens there, what it gives.
import { BackgroundPicker } from "../table/BackgroundPicker";
import type { Asset, Card, Deck, SetupSnapshot } from "../api/types";
import { Link } from "react-router-dom";
import { ImageSelect } from "../components/ImageSelect";
import { Fold } from "../frontend/BlockEditor";
import { RewardsEditor } from "../progression/RewardsEditor";
import { currencies, newId } from "../progression/goals";
import { Check, ColorInput, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { rulesFor } from "../setup/formats";
import { PriceField } from "./PriceField";
import { STOP_TYPES, mergeRewards, newKind, stopType } from "./model";
import type { After, Campaign, CampaignRules, Shop, Stop, StopKind, StopType } from "./types";

export interface InspectorProps {
  campaign: Campaign;
  stop: Stop;
  rules: CampaignRules;
  snap: SetupSnapshot;
  cards: Card[];
  decks: Deck[];
  images: Asset[];
  problems: string[];
  disabled?: boolean;
  onChange: (s: Stop) => void;
  onlyCards: string[];
  onOnlyCards: (ids: string[]) => void;
  onDesign: () => void;
  onPlay: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
  /** Make a shop for this stop and open it. */
  onNewShop: () => void;
  onEditShop: (s: Shop) => void;
}

export function DeckSelect({ label, value, decks, empty, onChange, disabled }: { label: string; value: string | undefined; decks: Deck[]; empty: string; onChange: (id: string | undefined) => void; disabled?: boolean }) {
  return (
    <label>
      {label}
      <select value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)}>
        <option value="">{empty}</option>
        {value && !decks.some((d) => d.id === value) && <option value={value}>A missing deck</option>}
        {decks
          .filter((d) => d.kind !== "secondary")
          .map((d) => (
            <option key={d.id} value={d.id}>
              {d.name}
            </option>
          ))}
      </select>
    </label>
  );
}

/** Which secondary deck a picked deck brings, or that it lacks one; nothing in games without the rule. */
export function BringsSecond({ deck, decks, snap }: { deck: string | undefined; decks: Deck[]; snap: SetupSnapshot }) {
  const d = decks.find((x) => x.id === deck);
  const rule = d && rulesFor(snap.rules, d.formatId).deck.secondary;
  if (!d || !rule) return null;
  const label = rule.label || "Secondary";
  const second = decks.find((x) => x.id === d.secondaryId);
  if (second)
    return (
      <p className="small muted">
        “{d.name}” brings its {label}: {second.name}.
      </p>
    );
  return (
    <p className={rule.required ? "small danger-text" : "small muted"}>
      “{d.name}” has no {label}. Pair one with it in the Deck Builder.
    </p>
  );
}

/** The saved board a fight starts from; nothing to see in a game without scenarios. */
export function BoardSelect({ value, snap, onChange, disabled }: { value: string | undefined; snap: SetupSnapshot; onChange: (id: string | undefined) => void; disabled?: boolean }) {
  if (!value && !snap.scenarios.length) return null;
  return (
    <label>
      Starts from
      <select value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value || undefined)}>
        <option value="">A fresh deal</option>
        {value && !snap.scenarios.some((s) => s.id === value) && <option value={value}>A missing scenario</option>}
        {snap.scenarios.map((s) => (
          <option key={s.id} value={s.id}>
            {s.name}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Where a card goes, and whether anything else gives it. */
export function CardFate({ cardId, stays, canStay, onStays, onlyCards, onOnlyCards, disabled }: { cardId: string; stays: boolean; canStay: boolean; onStays: (on: boolean) => void; onlyCards: string[]; onOnlyCards: (ids: string[]) => void; disabled?: boolean }) {
  return (
    <>
      {canStay && <Check label="Stays in this campaign" checked={stays} disabled={disabled} onChange={onStays} />}
      <Check label="Found only in campaigns" checked={onlyCards.includes(cardId)} disabled={disabled} onChange={(on) => onOnlyCards(on ? [...onlyCards, cardId] : onlyCards.filter((x) => x !== cardId))} />
    </>
  );
}

/** Where else players find a pack given here. */
function PackFate({ packId, snap }: { packId: string; snap: SetupSnapshot }) {
  const pack = snap.rules.packs?.packs?.find((x) => x.id === packId);
  if (!pack) return null;
  return (
    <span className="small muted">
      {pack.campaignOnly ? "Found only in campaigns." : "Also in Open packs and shops."} <Link to="/packs">Change under Card packs</Link>
    </span>
  );
}

export function StopInspector(p: InspectorProps) {
  const { stop: s, campaign, rules, snap, disabled, decks, images } = p;
  const set = (patch: Partial<Stop>) => p.onChange({ ...s, ...patch });
  const does = s.does;
  const setDoes = (patch: object) => set({ does: { ...does, ...patch } as StopKind });
  const others = (campaign.stops ?? []).filter((x) => x.id !== s.id);
  const after = s.after ?? [];
  const money = currencies(snap.rules);
  const ownDeck = !!campaign.ownDeck;
  const rewards = s.rewards ?? [];
  const setAfter = (i: number, a: After) => set({ after: after.map((x, j) => (j === i ? a : x)) });
  const shop = does.type === "shop" ? rules.shops?.find((x) => x.id === does.shop) : undefined;
  return (
    <div className="panel stack camp-inspector" role="group" aria-label={`Editing ${s.name || "a stop"}`}>
      <div className="row wrap">
        <label>
          Name
          <input aria-label="Stop name" value={s.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
        </label>
        <label>
          What happens here
          <select value={does.type} disabled={disabled} onChange={(e) => set({ does: newKind(e.target.value as StopType), screen: undefined })}>
            {STOP_TYPES.map((t) => (
              <option key={t.type} value={t.type}>
                {t.label}
              </option>
            ))}
          </select>
        </label>
      </div>
      <p className="small muted">{stopType(does.type).about}</p>
      {p.problems.map((t) => (
        <p key={t} className="small danger-text">
          {t}
        </p>
      ))}
      <div className="row wrap">
        <button type="button" className="primary" onClick={p.onDesign} disabled={does.type === "shop" && !shop}>
          Design its screen
        </button>
        <button type="button" onClick={p.onPlay}>
          Play from here
        </button>
      </div>

      {does.type === "battle" && (
        <>
          <h4>The battle</h4>
          <div className="row wrap">
            <label>
              Opponent
              <select value={does.opponent ?? (does.easy ? "easy" : "")} disabled={disabled} onChange={(e) => setDoes(e.target.value === "easy" || !e.target.value ? { opponent: undefined, easy: e.target.value === "easy" || undefined } : { opponent: e.target.value, easy: undefined })}>
                <option value="">The computer (Normal)</option>
                <option value="easy">The computer (Easy)</option>
                {snap.aiOpponents.map((o) => (
                  <option key={o.id} value={o.id}>
                    {o.name}
                  </option>
                ))}
              </select>
            </label>
            <DeckSelect label="Plays this deck" value={does.deck || undefined} decks={decks} empty="Choose a deck…" disabled={disabled} onChange={(id) => setDoes({ deck: id ?? "" })} />
          </div>
          <BringsSecond deck={does.deck} decks={decks} snap={snap} />
          <p className="small muted">Make opponents with their own way of playing, a face, lines to say and a handicap under AI Opponents.</p>
          <div className="row wrap">
            <DeckSelect label="The player uses" value={does.playerDeck} decks={decks} empty={ownDeck ? "Their campaign deck" : "A deck of their own"} disabled={disabled} onChange={(id) => setDoes({ playerDeck: id })} />
            <label>
              Who begins
              <select value={(!does.scenario && does.first) || ""} disabled={disabled || !!does.scenario} title={does.scenario ? "The scenario says whose turn it is" : undefined} onChange={(e) => setDoes({ first: e.target.value || undefined })}>
                <option value="">As the game&apos;s rules say</option>
                <option value="player">The player</option>
                <option value="opponent">The opponent</option>
              </select>
            </label>
            <BoardSelect value={does.scenario} snap={snap} disabled={disabled} onChange={(scenario) => setDoes({ scenario })} />
          </div>
          <BringsSecond deck={does.playerDeck} decks={decks} snap={snap} />
          <Check
            label="Trying again after a loss costs something"
            checked={!!does.retry}
            disabled={disabled || (!does.retry && !money.length)}
            onChange={(on) => setDoes({ retry: on ? { ...(money[0]?.id ? { currency: money[0].id } : {}), amount: 10 } : undefined })}
          />
          {does.retry && <PriceField label="Costs" value={does.retry} rules={snap.rules} min={1} disabled={disabled} onChange={(retry) => setDoes({ retry })} />}
          {!money.length && <p className="small muted">The game has no currency yet. Add one under Rewards.</p>}
          {(does.everyWin ?? []).map((w, i) => (
            <div key={i} className="row wrap" role="group" aria-label={`Every win pays ${i + 1}`}>
              <PriceField label="Every win pays" value={w} rules={snap.rules} min={1} disabled={disabled} onChange={(x) => setDoes({ everyWin: does.everyWin!.map((y, j) => (j === i ? x : y)) })} />
              <button type="button" className="small danger" disabled={disabled} aria-label={`Remove payment ${i + 1}`} onClick={() => setDoes({ everyWin: does.everyWin!.length > 1 ? does.everyWin!.filter((_, j) => j !== i) : undefined })}>
                Remove
              </button>
            </div>
          ))}
          <div>
            <button type="button" className="small" disabled={disabled || !money.length || (does.everyWin?.length ?? 0) >= 10} onClick={() => setDoes({ everyWin: [...(does.everyWin ?? []), { ...(money[0].id ? { currency: money[0].id } : {}), amount: 5 }] })}>
              Pay something for every win
            </button>
          </div>
          <BackgroundPicker value={does.tableBackground} images={images} usual="The campaign's" disabled={disabled} onChange={(tableBackground) => setDoes({ tableBackground })} />
        </>
      )}

      {does.type === "conversation" && (
        <>
          <h4>What is said</h4>
          <ol className="camp-lines" aria-label="Lines">
            {does.lines.map((l, i) => {
              const edit = (patch: object) => setDoes({ lines: does.lines.map((x, j) => (j === i ? { ...x, ...patch } : x)) });
              return (
                <li key={i} className="stack tight">
                  <div className="row wrap">
                    <label>
                      Who speaks
                      <input aria-label={`Line ${i + 1}: who speaks`} value={l.speaker ?? ""} maxLength={60} placeholder="Nobody (a narrator)" disabled={disabled} onChange={(e) => edit({ speaker: e.target.value || undefined })} />
                    </label>
                    <MoveButtons index={i} length={does.lines.length} label={`line ${i + 1}`} disabled={disabled} onMove={(a, b) => setDoes({ lines: moveItem(does.lines, a, b) })} />
                    <button type="button" className="small danger" disabled={disabled} aria-label={`Remove line ${i + 1}`} onClick={() => setDoes({ lines: does.lines.filter((_, j) => j !== i) })}>
                      Remove
                    </button>
                  </div>
                  <textarea aria-label={`Line ${i + 1}: text`} rows={2} maxLength={1000} value={l.text} disabled={disabled} onChange={(e) => edit({ text: e.target.value })} />
                  <div className="row wrap">
                    <label>
                      Portrait
                      <ImageSelect label={`Line ${i + 1}: portrait`} kind="artwork" value={l.portraitAssetId ?? null} images={images} disabled={disabled} onChange={(id) => edit({ portraitAssetId: id ?? undefined })} />
                    </label>
                    {l.portraitAssetId && <Check label="On the right" checked={!!l.right} disabled={disabled} onChange={(on) => edit({ right: on || undefined })} />}
                  </div>
                </li>
              );
            })}
          </ol>
          <div>
            <button
              type="button"
              className="small"
              disabled={disabled || does.lines.length >= 200}
              onClick={() => {
                // Two people talking usually take turns.
                const prev = does.lines[does.lines.length - 2] ?? does.lines[does.lines.length - 1];
                setDoes({ lines: [...does.lines, { ...(prev ? { speaker: prev.speaker, portraitAssetId: prev.portraitAssetId, right: prev.right } : {}), text: "" }] });
              }}
            >
              Add a line
            </button>
          </div>
        </>
      )}

      {does.type === "shop" && (
        <>
          <h4>The shop</h4>
          <div className="row wrap">
            <label>
              Shop
              <select value={does.shop} disabled={disabled} onChange={(e) => setDoes({ shop: e.target.value })}>
                <option value="">Choose a shop…</option>
                {(rules.shops ?? [])
                  .filter((x) => x.campaign === campaign.id)
                  .map((x) => (
                    <option key={x.id} value={x.id}>
                      {x.name}
                    </option>
                  ))}
              </select>
            </label>
            {shop && (
              <button type="button" onClick={() => p.onEditShop(shop)}>
                What it sells ({shop.items?.length ?? 0})
              </button>
            )}
            <button type="button" disabled={disabled} onClick={p.onNewShop}>
              New shop
            </button>
          </div>
          <p className="small muted">Several stops can lead to the same shop.</p>
        </>
      )}

      {does.type === "choice" && (
        <>
          <h4>The options</h4>
          <ol className="camp-lines" aria-label="Options">
            {does.options.map((o, i) => {
              const edit = (patch: object) => setDoes({ options: does.options.map((x) => (x.id === o.id ? { ...x, ...patch } : x)) });
              const leads = others.filter((x) => x.after?.some((a) => a.stop === s.id && a.option === o.id)).map((x) => x.name);
              return (
                <li key={o.id} className="stack tight">
                  <div className="row wrap">
                    <label>
                      Option
                      <input aria-label={`Option ${i + 1}`} value={o.label} maxLength={60} disabled={disabled} onChange={(e) => edit({ label: e.target.value })} />
                    </label>
                    <button
                      type="button"
                      className="small danger"
                      disabled={disabled || leads.length > 0}
                      title={leads.length ? "A path waits for it; change that path first" : undefined}
                      aria-label={`Remove option ${i + 1}`}
                      onClick={() => setDoes({ options: does.options.filter((x) => x.id !== o.id) })}
                    >
                      Remove
                    </button>
                  </div>
                  <input aria-label={`Option ${i + 1}: more about it`} placeholder="More about it" value={o.text ?? ""} maxLength={300} disabled={disabled} onChange={(e) => edit({ text: e.target.value || undefined })} />
                  <span className="small muted">{leads.length ? `Opens ${leads.join(", ")}` : "No path waits for this option yet. Set that at the stop it should open."}</span>
                </li>
              );
            })}
          </ol>
          <div>
            <button type="button" className="small" disabled={disabled || does.options.length >= 6} onClick={() => setDoes({ options: [...does.options, { id: newId(), label: `Option ${does.options.length + 1}` }] })}>
              Add an option
            </button>
          </div>
        </>
      )}

      <h4>{does.type === "reward" ? "What it gives" : "Reward the first time"}</h4>
      <RewardsEditor
        campaign
        value={rewards.map((r) => r.reward)}
        snap={snap}
        cards={p.cards}
        disabled={disabled}
        quiet={(r) => ownDeck && r.type === "card"}
        onChange={(next) => set({ rewards: mergeRewards(rewards, next) })}
        extra={(i, r) =>
          r.type === "packs" ? (
            <PackFate packId={r.packId} snap={snap} />
          ) : r.type === "card" && (
            <CardFate
              cardId={r.cardId}
              stays={!!rewards[i]?.stays}
              canStay={ownDeck}
              onStays={(on) => set({ rewards: rewards.map((x, j) => (j === i ? { reward: x.reward, ...(on ? { stays: true } : {}) } : x)) })}
              onlyCards={p.onlyCards}
              onOnlyCards={p.onOnlyCards}
              disabled={disabled}
            />
          )
        }
      />
      {does.type === "reward" && rewards.length > 1 && (
        <div className="row wrap">
          <Check label="The player picks from these" checked={does.pick !== undefined} disabled={disabled} onChange={(on) => setDoes({ pick: on ? 1 : undefined })} />
          {does.pick !== undefined && <NumberInput label="How many" value={does.pick} min={1} max={rewards.length} disabled={disabled} onChange={(v) => setDoes({ pick: Math.max(1, Math.min(rewards.length, Math.round(v ?? 1))) })} />}
        </div>
      )}

      <Fold title="When it opens" start>
        {after.length === 0 && <p className="small">From the start.</p>}
        {after.map((a, i) => {
          const from = others.find((x) => x.id === a.stop);
          const options = from?.does.type === "choice" ? from.does.options : null;
          return (
            <div key={i} className="row wrap" role="group" aria-label={`Condition ${i + 1}`}>
              <span>{i === 0 ? "After" : s.needsAll ? "and" : "or"}</span>
              <strong>{from?.name ?? "a missing stop"}</strong>
              {options && (
                <select
                  aria-label={`Condition ${i + 1}: which option`}
                  value={a.option ?? ""}
                  disabled={disabled}
                  onChange={(e) => setAfter(i, { stop: a.stop, ...(e.target.value ? { option: e.target.value } : {}) })}
                >
                  <option value="">whatever is chosen</option>
                  {options.map((o) => (
                    <option key={o.id} value={o.id}>
                      when &quot;{o.label}&quot; is chosen
                    </option>
                  ))}
                </select>
              )}
              <button type="button" className="small danger" disabled={disabled} aria-label={`Remove condition ${i + 1}`} onClick={() => set({ after: after.filter((_, j) => j !== i) })}>
                Remove
              </button>
            </div>
          );
        })}
        <div className="row wrap">
          <label>
            Add a condition
            <select value="" disabled={disabled} onChange={(e) => e.target.value && set({ after: [...after, { stop: e.target.value }] })}>
              <option value="">After which stop…</option>
              {others
                .filter((x) => !after.some((a) => a.stop === x.id && !a.option))
                .map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.name}
                  </option>
                ))}
            </select>
          </label>
          {after.length > 1 && <Check label="All of them are needed" checked={!!s.needsAll} disabled={disabled} onChange={(on) => set({ needsAll: on || undefined })} />}
          {after.length > 0 && <Check label="Not on the map until it opens" checked={!!s.secret} disabled={disabled} onChange={(on) => set({ secret: on || undefined })} />}
        </div>

      </Fold>

      <Fold title="How it looks on the map">
        <div className="row wrap">
          <label>
            Picture
            <ImageSelect label="Stop picture" kind="icons" value={s.iconAssetId ?? null} images={images} emptyLabel="Its symbol" disabled={disabled} onChange={(id) => set({ iconAssetId: id ?? undefined })} />
          </label>
          <ColorInput label="Color" value={s.color ?? ""} disabled={disabled} onChange={(v) => set({ color: v || undefined })} />
          <label>
            Size
            <input type="range" min={4} max={30} value={s.size} disabled={disabled} onChange={(e) => set({ size: Number(e.target.value) })} />
          </label>
        </div>
      </Fold>
      <div className="row wrap">
        <button type="button" disabled={disabled} onClick={p.onDuplicate}>
          Duplicate
        </button>
        <button type="button" className="danger" disabled={disabled} onClick={p.onDelete}>
          Delete stop
        </button>
      </div>
    </div>
  );
}
