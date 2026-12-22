// Rules editor sections for how a match starts (mulligans, a bonus for
// players going later, opening deals) and the game's own words for card
// states.
import type { GameRules, GameTerms, OpeningDeal, SetupRules, SetupSnapshot } from "../api/types";
import { Check, NumberInput } from "./controls";

/** Drop empty optional setup settings so an untouched rule set stays unchanged. */
function tidySetup(s: SetupRules): SetupRules {
  const out: SetupRules = { ...s };
  if (!out.mulligan) delete out.mulligan;
  else {
    const m = { ...out.mulligan };
    if (!m.fewerEachTime) delete m.fewerEachTime;
    if (!m.freeFirst) delete m.freeFirst;
    if (m.style !== "bottom") delete m.style;
    out.mulligan = m;
  }
  if (!out.laterPlayerCards) delete out.laterPlayerCards;
  if (!out.laterPlayerResources || Object.keys(out.laterPlayerResources).length === 0) delete out.laterPlayerResources;
  if (!out.openingDeals?.length) delete out.openingDeals;
  return out;
}

export function MatchStartEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (setup: SetupRules) => void }) {
  const s = rules.setup;
  const set = (patch: Partial<SetupRules>) => onChange(tidySetup({ ...s, ...patch }));
  const m = s.mulligan;
  const deals = s.openingDeals ?? [];
  const bonus = s.laterPlayerResources ?? {};
  const setDeal = (i: number, d: OpeningDeal) => set({ openingDeals: deals.map((x, j) => (j === i ? d : x)) });
  const dealZones = rules.zones.filter((z) => z.role !== "deck" && z.role !== "hand");
  const hand = s.startingHand;

  let mulliganSummary = "";
  if (m) {
    const sizes: number[] = [];
    for (let n = 1; n <= Math.min(m.max, 10); n++) {
      const counted = m.freeFirst ? n - 1 : n;
      sizes.push(Math.max(0, hand - counted * (m.fewerEachTime ?? 0)));
    }
    mulliganSummary =
      m.style === "bottom"
        ? `A player may mulligan up to ${m.max} time${m.max === 1 ? "" : "s"}, drawing a full hand of ${hand} each time; when they keep, they put one card on the bottom of their deck for each mulligan taken.`
        : `A player may mulligan up to ${m.max} time${m.max === 1 ? "" : "s"}, drawing ${sizes.join(", then ")} card${sizes.length === 1 && sizes[0] === 1 ? "" : "s"}.`;
  }

  return (
    <div className="stack" data-testid="match-start">
      <fieldset>
        <legend>Mulligans</legend>
        <Check
          label="Players may mulligan (shuffle their opening hand back and draw a new one)"
          checked={!!m}
          disabled={disabled}
          onChange={(on) => set({ mulligan: on ? { max: 1 } : undefined })}
        />
        {m && (
          <div className="stack indent">
            <div className="row wrap">
              <NumberInput label="Most mulligans per player" value={m.max} min={1} max={10} disabled={disabled} onChange={(v) => set({ mulligan: { ...m, max: v ?? 0 } })} />
              <label>
                Style
                <select aria-label="Mulligan style" value={m.style ?? "shuffle"} disabled={disabled} onChange={(e) => set({ mulligan: { ...m, style: e.target.value as "shuffle" | "bottom" } })}>
                  <option value="shuffle">Draw a new hand (fewer cards if set)</option>
                  <option value="bottom">Draw a full hand, then put cards on the bottom</option>
                </select>
              </label>
              {m.style !== "bottom" && <NumberInput label="Cards fewer each time" value={m.fewerEachTime ?? 0} min={0} max={10} disabled={disabled} onChange={(v) => set({ mulligan: { ...m, fewerEachTime: v ?? 0 } })} />}
              {m.style !== "bottom" && (m.fewerEachTime ?? 0) > 0 && <Check label="The first mulligan is free (full hand)" checked={!!m.freeFirst} disabled={disabled} onChange={(freeFirst) => set({ mulligan: { ...m, freeFirst } })} />}
            </div>
            <p className="muted small">{mulliganSummary} Players decide in turn order, starting with the first player, before the first turn.</p>
          </div>
        )}
      </fieldset>

      <fieldset>
        <legend>Making up for going second</legend>
        <div className="row wrap">
          <NumberInput label="Extra cards in the opening hand" value={s.laterPlayerCards ?? 0} min={0} max={20} disabled={disabled} onChange={(v) => set({ laterPlayerCards: v ?? 0 })} />
          {snap.resources.map((r) => (
            <NumberInput
              key={r.id}
              label={`Extra starting ${r.name}`}
              value={bonus[r.id] ?? 0}
              disabled={disabled}
              onChange={(v) => {
                const next = { ...bonus };
                if (!v) delete next[r.id];
                else next[r.id] = v;
                set({ laterPlayerResources: next });
              }}
            />
          ))}
        </div>
        <p className="muted small">Every player who does not go first gets these. Leave them at 0 for no bonus.</p>
      </fieldset>

      <fieldset>
        <legend>Opening deals</legend>
        <p className="muted small">Cards moved from each deck before the first turn (prize cards, life cards, shields).</p>
        {deals.map((d, i) => (
          <div className="row wrap" key={i} data-testid="opening-deal">
            <NumberInput label="Cards" value={d.count} min={1} max={100} disabled={disabled} onChange={(v) => setDeal(i, { ...d, count: v ?? 0 })} />
            <label>
              Go to
              <select aria-label="Opening deal zone" value={d.zone} disabled={disabled} onChange={(e) => setDeal(i, { ...d, zone: e.target.value })}>
                {!dealZones.some((z) => z.id === d.zone) && <option value={d.zone}>{d.zone || "Choose…"}</option>}
                {dealZones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
            <Check label="Face down" checked={!!d.faceDown} disabled={disabled} onChange={(faceDown) => setDeal(i, { ...d, faceDown: faceDown || undefined })} />
            <button type="button" className="link danger-text" disabled={disabled} onClick={() => set({ openingDeals: deals.filter((_, j) => j !== i) })}>
              Remove
            </button>
          </div>
        ))}
        <div>
          <button type="button" disabled={disabled || deals.length >= 10 || dealZones.length === 0} onClick={() => set({ openingDeals: [...deals, { zone: dealZones[0]?.id ?? "", count: 1 }] })}>
            Add opening deal
          </button>
        </div>
        {dealZones.length === 0 && <p className="muted small">Add a zone that is not the deck or the hand to deal cards into it.</p>}
      </fieldset>
    </div>
  );
}

const TERMS: { key: keyof GameTerms; label: string; placeholder: string }[] = [
  { key: "tapped", label: "Tapped", placeholder: "e.g. Exhausted" },
  { key: "untapped", label: "Untapped", placeholder: "e.g. Ready" },
  { key: "faceDown", label: "Face down", placeholder: "e.g. Set" },
  { key: "faceUp", label: "Face up", placeholder: "e.g. Revealed" },
  { key: "cardSet", label: "Set", placeholder: "e.g. Expansion" },
  { key: "colorless", label: "Colorless", placeholder: "e.g. Neutral" },
];

export function TermsEditor({ terms, disabled, onChange }: { terms: GameTerms | undefined; disabled?: boolean; onChange: (t: GameTerms | undefined) => void }) {
  const t = terms ?? {};
  const set = (key: keyof GameTerms, value: string) => {
    const next: GameTerms = { ...t, [key]: value };
    if (!value) delete next[key];
    onChange(Object.keys(next).length ? next : undefined);
  };
  return (
    <fieldset data-testid="game-terms">
      <legend>Your game&apos;s words</legend>
      <p className="muted small">What your game calls the engine&apos;s card states, a set of cards, and points of no element. The match log, the table and the studio use these words. Leave a box empty to keep the usual word.</p>
      <div className="row wrap">
        {TERMS.map((x) => (
          <label key={x.key}>
            {x.label}
            <input aria-label={`Word for ${x.label.toLowerCase()}`} value={t[x.key] ?? ""} maxLength={24} placeholder={x.placeholder} disabled={disabled} onChange={(e) => set(x.key, e.target.value)} />
          </label>
        ))}
      </div>
    </fieldset>
  );
}
