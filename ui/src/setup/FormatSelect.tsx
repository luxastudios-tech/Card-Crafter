import type { GameRules } from "../api/types";
import { hasFormats, mainFormatName } from "./formats";

/** Pick one of the game's formats ("" is the main one). Nothing in a game without formats. */
export function FormatSelect({ rules, value, onChange, label = "Format", disabled }: { rules: GameRules; value: string; onChange: (id: string) => void; label?: string; disabled?: boolean }) {
  if (!hasFormats(rules) && !value) return null;
  const about = rules.formats?.find((f) => f.id === value)?.description;
  const known = !value || rules.formats?.some((f) => f.id === value);
  return (
    <label title={about || undefined}>
      {label}
      <select aria-label={label} value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        <option value="">{mainFormatName(rules)}</option>
        {!known && <option value={value}>A format that is gone</option>}
        {(rules.formats ?? []).map((f) => (
          <option key={f.id} value={f.id}>
            {f.name}
          </option>
        ))}
      </select>
    </label>
  );
}
