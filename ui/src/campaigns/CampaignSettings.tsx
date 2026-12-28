// What holds for a whole campaign: its name, the look of its paths, and the
// deck players use in it.
import { BackgroundPicker } from "../table/BackgroundPicker";
import type { Asset, Card, Deck, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { CardSelect } from "../progression/RewardsEditor";
import { Check, ColorInput, NumberInput } from "../setup/controls";
import { BringsSecond, DeckSelect } from "./StopInspector";
import type { Campaign, CampaignDeck, PathStyle } from "./types";

const STYLES: { style: PathStyle; label: string }[] = [
  { style: "solid", label: "A line" },
  { style: "dashed", label: "Dashes" },
  { style: "dotted", label: "Dots" },
  { style: "hidden", label: "Not shown" },
];

export function CampaignSettings({ campaign: c, snap, cards, decks, images, disabled, onChange }: { campaign: Campaign; snap: SetupSnapshot; cards: Card[]; decks: Deck[]; images: Asset[]; disabled?: boolean; onChange: (c: Campaign) => void }) {
  const set = (patch: Partial<Campaign>) => onChange({ ...c, ...patch });
  const look = c.paths ?? { style: "solid" as const };
  const own = c.ownDeck;
  const setOwn = (patch: Partial<CampaignDeck>) => set({ ownDeck: { ...own, ...patch } });
  const extra = own?.cards ?? [];
  const rules = own?.rules ?? {};
  const setRules = (patch: object) => {
    const next = { ...rules, ...patch } as Record<string, unknown>;
    for (const k of Object.keys(next)) if (next[k] === undefined || next[k] === null) delete next[k];
    setOwn({ rules: Object.keys(next).length ? next : undefined });
  };
  const live = cards.filter((x) => !x.deletedAt);
  return (
    <div className="stack">
      <section className="panel stack" aria-label="About the campaign">
        <h3>About the campaign</h3>
        <div className="row wrap">
          <label>
            Name
            <input aria-label="Campaign name" value={c.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
          </label>
          <label>
            Picture in the list
            <ImageSelect label="Campaign picture" kind="artwork" value={c.imageAssetId ?? null} images={images} emptyLabel="The map" disabled={disabled} onChange={(id) => set({ imageAssetId: id ?? undefined })} />
          </label>
        </div>
        <label>
          Description
          <textarea rows={2} value={c.description ?? ""} maxLength={600} disabled={disabled} onChange={(e) => set({ description: e.target.value || undefined })} />
        </label>
        <BackgroundPicker value={c.tableBackground} images={images} usual="The game's table" disabled={disabled} onChange={(tableBackground) => set({ tableBackground })} />
        <div className="row wrap">
          <label>
            Paths between stops
            <select value={look.style} disabled={disabled} onChange={(e) => set({ paths: { ...look, style: e.target.value as PathStyle } })}>
              {STYLES.map((s) => (
                <option key={s.style} value={s.style}>
                  {s.label}
                </option>
              ))}
            </select>
          </label>
          {look.style !== "hidden" && (
            <>
              <ColorInput label="Path color" value={look.color ?? ""} disabled={disabled} onChange={(v) => set({ paths: { ...look, color: v || undefined } })} />
              <label>
                Path width
                <input type="range" min={0.2} max={3} step={0.1} value={look.width ?? 0.8} disabled={disabled} onChange={(e) => set({ paths: { ...look, width: Number(e.target.value) } })} />
              </label>
            </>
          )}
        </div>
      </section>
      <section className="panel stack" aria-label="The player's deck">
        <h3>The player&apos;s deck</h3>
        <Check label="This campaign has a deck of its own" checked={!!own} disabled={disabled} onChange={(on) => set({ ownDeck: on ? {} : undefined })} />
        <p className="small muted">
          {own
            ? "Players build a deck only for this campaign, from the cards they start with and those they find on the way. Their other cards stay outside."
            : "Players bring one of their own decks to each battle, unless the battle sets one."}
        </p>
        {own && (
          <>
            <div className="row wrap">
              <DeckSelect label="They start with the cards of" value={own.starterDeck} decks={decks} empty="No deck" disabled={disabled} onChange={(id) => setOwn({ starterDeck: id })} />
              <span className="small muted">Build it in the Deck Builder. It also is their first deck.</span>
            </div>
            <BringsSecond deck={own.starterDeck} decks={decks} snap={snap} />
            <h4>More cards from the start</h4>
            {extra.map((x, i) => (
              <div key={i} className="row wrap" role="group" aria-label={`Starting card ${i + 1}`}>
                <CardSelect label="Card" value={x.cardId} cards={live} disabled={disabled} onChange={(cardId) => cardId && setOwn({ cards: extra.map((y, j) => (j === i ? { ...y, cardId } : y)) })} />
                <NumberInput label="Copies" value={x.count} min={1} max={99} disabled={disabled} onChange={(v) => setOwn({ cards: extra.map((y, j) => (j === i ? { ...y, count: Math.max(1, Math.min(99, Math.round(v ?? 1))) } : y)) })} />
                <button type="button" className="small danger" disabled={disabled} aria-label={`Remove starting card ${i + 1}`} onClick={() => setOwn({ cards: extra.length > 1 ? extra.filter((_, j) => j !== i) : undefined })}>
                  Remove
                </button>
              </div>
            ))}
            <CardSelect label="Add a card" value="" cards={live} disabled={disabled} onChange={(cardId) => cardId && setOwn({ cards: [...extra, { cardId, count: 1 }] })} />
            <h4>Rules for this deck</h4>
            <div className="row wrap">
              <NumberInput label="Fewest cards" allowEmpty value={rules.minCards ?? null} min={1} max={500} disabled={disabled} onChange={(v) => setRules({ minCards: v || undefined })} />
              <NumberInput label="Most cards" allowEmpty value={rules.maxCards ?? null} min={1} max={500} disabled={disabled} onChange={(v) => setRules({ maxCards: v || undefined })} />
              <Check label="Keep the game's copy limits" checked={!!rules.keepCopyLimits} disabled={disabled} onChange={(on) => setRules({ keepCopyLimits: on || undefined })} />
            </div>
            <p className="small muted">Left empty, the game&apos;s own deck size counts.</p>
            <h4>Cards that can be added freely</h4>
            <div className="row wrap">
              {(rules.freeCards ?? []).map((id) => (
                <span key={id} className="badge">
                  {cards.find((x) => x.id === id)?.name ?? "A missing card"}{" "}
                  <button type="button" className="link" disabled={disabled} aria-label={`Remove ${cards.find((x) => x.id === id)?.name ?? "missing card"}`} onClick={() => setRules({ freeCards: rules.freeCards!.length > 1 ? rules.freeCards!.filter((x) => x !== id) : undefined })}>
                    ×
                  </button>
                </span>
              ))}
              <CardSelect label="Add a free card" value="" cards={live.filter((x) => !rules.freeCards?.includes(x.id))} disabled={disabled} onChange={(id) => id && setRules({ freeCards: [...(rules.freeCards ?? []), id] })} />
            </div>
          </>
        )}
      </section>
    </div>
  );
}
