// The names an ability can use besides its targets: numbers made by its
// steps, and what its card remembers. A context, because the pickers that
// offer them (values, filters, conditions) sit deep inside the builder.
import { createContext, useContext } from "react";
import type { MemoryTest } from "../api/types";
import { Pick, type Option } from "./controls";
import { keyWords } from "./stepKinds";

export interface AbilityNames {
  results: string[];
  memory: string[];
  /** The abilities belong to a match-wide state: there is no "this card". */
  state?: boolean;
  /** They belong to a boss, which has no card either; "you" is the boss. */
  boss?: boolean;
}

export const AbilityNamesContext = createContext<AbilityNames>({ results: [], memory: [] });
export const useAbilityNames = () => useContext(AbilityNamesContext);

export const nameOptions = (keys: string[]): Option[] => keys.map((k) => ({ value: k, label: keyWords(k) }));

/** "Only cards matching what this card remembers", offered once it remembers something. */
export function MemoryTestPick({ value, onChange, disabled }: { value: MemoryTest | undefined; onChange: (m: MemoryTest | undefined) => void; disabled?: boolean }) {
  const { memory } = useAbilityNames();
  if (!memory.length && !value) return null;
  return (
    <>
      <Pick label="Matches what this card remembers" value={value?.key ?? ""} empty="Any" options={nameOptions(memory)} disabled={disabled} onChange={(key) => onChange(key ? { ...value, key } : undefined)} />
      {value && (
        <label className="check" title="For a remembered card: every copy of it matches, not only that one">
          <input type="checkbox" checked={!!value.sameName} disabled={disabled} onChange={(e) => onChange(e.target.checked ? { key: value.key, sameName: true } : { key: value.key })} />
          Any copy of the remembered card
        </label>
      )}
    </>
  );
}
