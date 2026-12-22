// Dress a deck: its box, sleeves, card back and playmat. The studio uses it
// for premade decks, Homebrew Player for the player's decks.
import type { GameRules } from "../api/types";
import { STYLE_SLOTS, cleanStyle } from "./goals";
import type { DeckStyle } from "./goalTypes";
import { BackArt, DeckBoxArt, dressOf, matStyle } from "./lookArt";

/** The deck as it looks at the table: mat, box and a card in its sleeve. */
export function DeckStylePreview({ rules, style, name }: { rules: GameRules; style: DeckStyle; name: string }) {
  const d = dressOf(rules, style);
  return (
    <div className="deck-dress" style={d?.mat ? matStyle(d.mat) : undefined} role="img" aria-label={`How ${name} looks`}>
      {d?.box && <DeckBoxArt look={d.box} size={84} />}
      <span className="deck-dress-pile">
        {[0, 1, 2].map((i) => (
          <BackArt key={i} back={d?.back ?? rules.table?.cardBackAssetId} sleeve={d?.sleeve} label="" />
        ))}
      </span>
    </div>
  );
}

/** `owned`: looks that can be chosen; missing: all of them. */
export function DeckStyleEditor({ rules, name, value, owned, onChange, disabled }: { rules: GameRules; name: string; value: DeckStyle; owned?: Set<string>; onChange: (s: DeckStyle) => void; disabled?: boolean }) {
  const looks = rules.progression?.looks ?? [];
  return (
    <div className="stack" role="group" aria-label={`Look of ${name}`}>
      <DeckStylePreview rules={rules} style={value} name={name} />
      <div className="row wrap">
        {STYLE_SLOTS.filter((s) => looks.some((l) => l.kind === s.kind)).map(({ slot, kind, label }) => (
          <label key={slot}>
            {label}
            <select value={value[slot] ?? ""} disabled={disabled} onChange={(e) => onChange(cleanStyle({ ...value, [slot]: e.target.value }))}>
              <option value="">The game&apos;s own</option>
              {looks
                .filter((l) => l.kind === kind)
                .map((l) => {
                  const have = !owned || owned.has(l.id) || value[slot] === l.id;
                  return (
                    <option key={l.id} value={l.id} disabled={!have}>
                      {l.name}
                      {have ? "" : " (locked)"}
                    </option>
                  );
                })}
            </select>
          </label>
        ))}
      </div>
    </div>
  );
}

