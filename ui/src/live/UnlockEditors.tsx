// Editors for bonus codes and Unlock Packs, on the Events page.
import { useState } from "react";
import { Link } from "react-router-dom";
import { assetUrl } from "../api/client";
import type { Asset, Card, GameRules, SetupSnapshot } from "../api/types";
import type { ShopItem } from "../campaigns/types";
import { ImageSelect } from "../components/ImageSelect";
import { Notice } from "../components/ui";
import { PackArt } from "../packs/PackArt";
import { RewardsEditor } from "../progression/RewardsEditor";
import { currencies, newId, rewardText, usesOf } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { Check, ColorInput, NumberInput } from "../setup/controls";
import { DatesField, isOn, whenText } from "../shop/dates";
import { MAX_ITEMS } from "../shop/model";
import { withLive } from "./model";
import type { BonusCode, UnlockPack } from "./types";
import { OpeningUnlock } from "./UnlocksView";
import { MAX_CHANCES, MAX_CODES, MAX_DRAWS, MAX_UNLOCK_PACKS, MAX_WEIGHT, chanceOdds, codeProblem, newCode, newUnlockPack, oddsText, randomCode, sampleUnlock } from "./unlocks";

interface Props {
  snap: SetupSnapshot;
  cards: Card[];
  disabled?: boolean;
  onRules: (r: GameRules) => void;
}
const whole = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

export function CodeList({ snap, cards, disabled, onRules }: Props) {
  const rules = snap.rules;
  const codes = rules.live?.codes ?? [];
  const [at, setAt] = useState<string | null>(null);
  const code = codes.find((c) => c.id === at) ?? codes[0];
  const put = (list: BonusCode[]) => onRules(withLive(rules, { codes: list }));
  const words = (c: BonusCode) => (c.rewards?.length ? c.rewards.map((r) => rewardText(rules, r, (id) => cards.find((x) => x.id === id)?.name)).join(", ") : "Gives nothing yet");
  return (
    <div className="live-studio">
      <div className="stack tight">
        {codes.map((c) => (
          <button key={c.id} type="button" className="live-pick" aria-pressed={c.id === code?.id} onClick={() => setAt(c.id)}>
            {c.code || "No code"}
            <small>{c.off ? "Switched off" : codeProblem(codes, c) ? "Needs another word" : isOn(c.dates) ? words(c) : whenText(c.dates)}</small>
          </button>
        ))}
        <button
          type="button"
          className={codes.length ? undefined : "primary"}
          disabled={disabled || codes.length >= MAX_CODES}
          onClick={() => {
            const c = newCode();
            put([...codes, c]);
            setAt(c.id);
          }}
        >
          Add a bonus code
        </button>
      </div>
      {code ? (
        <CodeEditor key={code.id} code={code} problem={codeProblem(codes, code)} snap={snap} cards={cards} disabled={disabled} onChange={(c) => put(codes.map((x) => (x.id === c.id ? c : x)))} onDelete={() => put(codes.filter((x) => x.id !== code.id))} />
      ) : (
        <p className="muted">Players type a bonus code into your game and get what you put behind it: currency, cards, packs, a deck, a look or an Unlock Pack. Print one on a flyer, or tell it to people who follow your game.</p>
      )}
    </div>
  );
}

function CodeEditor({ code: c, problem, snap, cards, disabled, onChange, onDelete }: Omit<Props, "onRules"> & { code: BonusCode; problem: string | null; onChange: (c: BonusCode) => void; onDelete: () => void }) {
  const set = (patch: Partial<BonusCode>) => onChange({ ...c, ...patch });
  return (
    <section className="panel stack" aria-label={`Bonus code ${c.code ?? ""}`}>
      <div className="row wrap">
        <label className="grow">
          Code
          <input value={c.code ?? ""} maxLength={60} spellCheck={false} disabled={disabled} onChange={(e) => set({ code: e.target.value })} />
        </label>
        <button type="button" disabled={disabled} onClick={() => set({ code: randomCode() })}>
          Make one up
        </button>
        <Check label="Works" checked={!c.off} disabled={disabled} onChange={(on) => set({ off: !on || undefined })} />
        <button type="button" className="danger" disabled={disabled} onClick={onDelete}>
          Delete the code
        </button>
      </div>
      {problem ? <p className="small danger-text">{problem}</p> : <p className="small muted">Capitals, spaces and dashes make no difference. Each player can use it once. The game works offline, so it cannot limit how many players use a code. A long, made-up one is hard to guess.</p>}
      <label>
        What the player reads
        <input value={c.message ?? ""} maxLength={300} placeholder="The code worked!" disabled={disabled} onChange={(e) => set({ message: e.target.value })} />
      </label>
      <DatesField label="Only on some days" of={`the code ${c.code ?? ""}`} value={c.dates} canRepeat disabled={disabled} onChange={(dates) => set({ dates })} />
      <h3>What it gives</h3>
      <RewardsEditor value={c.rewards} snap={snap} cards={cards} disabled={disabled} onChange={(rewards) => set({ rewards })} />
    </section>
  );
}

export function UnlockPackList({ snap, cards, images, disabled, onRules }: Props & { images: Asset[] }) {
  const rules = snap.rules;
  const packs = rules.live?.unlockPacks ?? [];
  const [at, setAt] = useState<string | null>(null);
  const pack = packs.find((p) => p.id === at) ?? packs[0];
  const put = (list: UnlockPack[]) => onRules(withLive(rules, { unlockPacks: list }));
  const add = (p: UnlockPack) => {
    put([...packs, p]);
    setAt(p.id);
  };
  return (
    <div className="live-studio">
      <div className="stack tight">
        {packs.map((p) => (
          <button key={p.id} type="button" className="live-pick" aria-pressed={p.id === pack?.id} onClick={() => setAt(p.id)}>
            {p.name || "No name"}
            <small>
              {p.rewards?.length ?? 0} always{p.draws ? `, ${p.draws} of ${p.chances?.length ?? 0} by chance` : ""}
            </small>
          </button>
        ))}
        <button type="button" className={packs.length ? undefined : "primary"} disabled={disabled || packs.length >= MAX_UNLOCK_PACKS} onClick={() => add(newUnlockPack(packs.length))}>
          Add an Unlock Pack
        </button>
      </div>
      {pack ? (
        <PackEditor
          key={pack.id}
          pack={pack}
          snap={snap}
          cards={cards}
          images={images}
          disabled={disabled}
          onRules={onRules}
          onChange={(p) => put(packs.map((x) => (x.id === p.id ? p : x)))}
          onDuplicate={packs.length < MAX_UNLOCK_PACKS ? () => add({ ...structuredClone(pack), id: newId(), name: `${pack.name} (copy)`.slice(0, 60) }) : undefined}
          onDelete={() => put(packs.filter((x) => x.id !== pack.id))}
        />
      ) : (
        <p className="muted">An Unlock Pack is torn open like a pack of cards, but holds rewards: currency, whole decks, looks for the profile and the table, titles or cards. Sell it in a shop, put it behind a bonus code, or give it for quests, daily gifts and prizes.</p>
      )}
    </div>
  );
}

function PackEditor({ pack: p, snap, cards, images, disabled, onRules, onChange, onDelete, onDuplicate }: Props & { images: Asset[]; pack: UnlockPack; onChange: (p: UnlockPack) => void; onDelete: () => void; onDuplicate?: () => void }) {
  const [trying, setTrying] = useState<number | null>(null);
  const rules = snap.rules;
  const set = (patch: Partial<UnlockPack>) => onChange({ ...p, ...patch });
  const look = (patch: Partial<UnlockPack["look"]>) => set({ look: { ...p.look, ...patch } });
  const chances = p.chances ?? [];
  const draws = p.draws ?? 0;
  const odds = chanceOdds(chances, draws);
  const uses = usesOf(rules, { unlockPack: p.id });
  const empty = !p.rewards?.length && !(draws && chances.length);
  const setChances = (next: Reward[]) => set({ chances: next.map((r, i) => chances.find((c) => c.reward === r) ?? (next.length === chances.length ? { ...chances[i], reward: r } : { weight: 10, reward: r })) });
  return (
    <section className="panel stack" aria-label={`Unlock Pack ${p.name}`}>
      <div className="row wrap">
        <button type="button" disabled={empty} onClick={() => setTrying(0)}>
          Try opening it
        </button>
        <span className="spacer" />
        <button type="button" disabled={disabled || !onDuplicate} onClick={onDuplicate}>
          Duplicate
        </button>
        <button type="button" className="danger" disabled={disabled || uses.length > 0} onClick={onDelete}>
          Delete
        </button>
      </div>
      {uses.length > 0 ? <p className="small muted">Players get it from {uses.join(", ")}. Take it out there before you delete it.</p> : <Notice>Nothing gives or sells this pack yet. Sell it below, or choose it as a reward of a bonus code, a quest, a daily gift or a prize.</Notice>}
      <div className="row wrap" style={{ alignItems: "flex-start", gap: 24 }}>
        <PackArt look={p.look} name={p.name} imageUrl={p.look.imageAssetId && images.some((a) => a.id === p.look.imageAssetId) ? assetUrl(p.look.imageAssetId) : null} width={180} />
        <div className="stack" style={{ flex: 1, minWidth: 260 }}>
          <div className="row wrap">
            <label>
              Name
              <input value={p.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
            </label>
            <label>
              Tagline
              <input value={p.look.tagline ?? ""} maxLength={60} disabled={disabled} onChange={(e) => look({ tagline: e.target.value })} />
            </label>
          </div>
          <label>
            Description (shown to players)
            <input value={p.description ?? ""} maxLength={300} disabled={disabled} onChange={(e) => set({ description: e.target.value })} />
          </label>
          <div className="row wrap">
            <ColorInput label="Color" value={p.look.color} disabled={disabled} onChange={(color) => look({ color })} />
            <ColorInput label="Fades to" value={p.look.color2} disabled={disabled} onChange={(color2) => look({ color2 })} />
            <ColorInput label="Text color" value={p.look.textColor} disabled={disabled} onChange={(textColor) => look({ textColor })} />
          </div>
          <div className="row wrap">
            <label>
              Picture
              <ImageSelect label="Unlock Pack picture" value={p.look.imageAssetId ?? null} images={images} kind="artwork" disabled={disabled} onChange={(imageAssetId) => look({ imageAssetId })} />
            </label>
            <label>
              Picture fills
              <select value={p.look.imageFit} disabled={disabled} onChange={(e) => look({ imageFit: e.target.value as typeof p.look.imageFit })}>
                <option value="window">A framed window under the name</option>
                <option value="cover">The whole front</option>
                <option value="whole">It is the whole pack (no name or edges on top)</option>
              </select>
            </label>
            <Check label="Foil shine" checked={p.look.foil} disabled={disabled} onChange={(foil) => look({ foil })} />
          </div>
        </div>
      </div>
      <h3>Always in it</h3>
      <RewardsEditor value={p.rewards} snap={snap} cards={cards} noUnlockPacks disabled={disabled} onChange={(rewards) => set({ rewards })} />
      <h3>By chance</h3>
      <div className="row wrap">
        <NumberInput label="How many of these are in a pack" value={draws} min={0} max={MAX_DRAWS} disabled={disabled} onChange={(v) => set({ draws: whole(v, 0, MAX_DRAWS) })} />
        <p className="small muted">None comes twice in one pack. Decks, looks and titles a player has already are left out for that player.</p>
      </div>
      <RewardsEditor
        value={chances.map((c) => c.reward)}
        snap={snap}
        cards={cards}
        noUnlockPacks
        max={MAX_CHANCES}
        label="Chances"
        addLabel="Add something it may hold"
        disabled={disabled}
        onChange={setChances}
        extra={(i) => (
          <>
            <NumberInput label="Chance" value={chances[i].weight} min={1} max={MAX_WEIGHT} disabled={disabled} onChange={(v) => set({ chances: chances.map((c, k) => (k === i ? { ...c, weight: whole(v, 1, MAX_WEIGHT) } : c)) })} />
            <span className="small muted unlock-odds">{draws ? `in ${oddsText(odds[i])} of packs` : "never drawn"}</span>
          </>
        )}
      />
      {empty && <p className="small danger-text">There is nothing in it yet.</p>}
      <Selling pack={p} rules={rules} disabled={disabled} onRules={onRules} />
      {trying !== null && <OpeningUnlock key={trying} pack={p} snap={snap} cards={new Map(cards.map((c) => [c.id, c]))} open={async () => ({ packId: p.id, rewards: sampleUnlock(p), progress: null as never })} onDone={() => setTrying(null)} again={() => setTrying(trying + 1)} />}
    </section>
  );
}

/** Puts the pack into a shop, or says where it is sold. */
function Selling({ pack, rules, disabled, onRules }: { pack: UnlockPack; rules: GameRules; disabled?: boolean; onRules: (r: GameRules) => void }) {
  const camp = rules.campaigns ?? {};
  const shops = camp.shops ?? [];
  const money = currencies(rules);
  const sold = (s: (typeof shops)[number]) => (s.items ?? []).find((i) => i.sells.type === "unlockPack" && i.sells.packId === pack.id);
  const setItem = (shop: string, next: (items: ShopItem[]) => ShopItem[]) => onRules({ ...rules, campaigns: { ...camp, shops: shops.map((s) => (s.id === shop ? { ...s, items: next(s.items ?? []) } : s)) } });
  if (!shops.length || !money.length)
    return (
      <>
        <h3>Sell it</h3>
        <p className="small muted">{money.length ? "This game has no shop to sell it in yet." : "This game has no currency to sell it for yet."} <Link to="/shop">Go to Shop</Link></p>
      </>
    );
  return (
    <>
      <h3>Sell it</h3>
      {shops.map((s) => {
        const item = sold(s);
        const price = (patch: Partial<ShopItem["price"]>) => setItem(s.id, (items) => items.map((i) => (i.id === item!.id ? { ...i, price: { ...i.price, ...patch } } : i)));
        return (
          <div key={s.id} className="row wrap" role="group" aria-label={`Sold in ${s.name}`}>
            <Check label={`In ${s.name}`} checked={!!item} disabled={disabled || (!item && (s.items?.length ?? 0) >= MAX_ITEMS)} onChange={(on) => setItem(s.id, (items) => (on ? [...items, { id: newId(), sells: { type: "unlockPack", packId: pack.id, count: 1 }, price: { ...(money[0].id ? { currency: money[0].id } : {}), amount: 100 } }] : items.filter((i) => i !== item)))} />
            {item && (
              <>
                <NumberInput label="Price" value={item.price.amount} min={0} max={1000000} disabled={disabled} onChange={(v) => price({ amount: whole(v, 0, 1000000) })} />
                <label>
                  Paid in
                  <select value={item.price.currency ?? ""} disabled={disabled} onChange={(e) => price({ currency: e.target.value || undefined })}>
                    {!money.some((m) => m.id === (item.price.currency ?? "")) && <option value={item.price.currency ?? ""}>A missing currency</option>}
                    {money.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.name}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
          </div>
        );
      })}
    </>
  );
}
