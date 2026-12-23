// "Ability library…": search ready-made abilities and fill in the blanks.
import { useMemo, useState } from "react";
import type { Ability, SetupSnapshot } from "../api/types";
import { Modal } from "../components/ui";
import { ABILITY_LIBRARY, blankOptions, clampValues, missingBlanks, searchLibrary, startValues, type LibraryAbility, type Values } from "./abilityLibrary";
import { Num, Pick, type Option } from "./controls";
import { describeAbility, type DescribeContext } from "./describe";

export function LibraryDialog({ snap, ctx, cards, onAdd, onClose }: { snap: SetupSnapshot; ctx: DescribeContext; cards: Option[]; onAdd: (a: Omit<Ability, "id">) => void; onClose: () => void }) {
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<LibraryAbility | null>(null);
  const [values, setValues] = useState<Values>({});
  const found = useMemo(() => searchLibrary(query).filter((a) => a.fits?.(snap) ?? true), [query, snap]);
  const groups = query.trim() ? [{ name: "", list: found }] : [...new Set(ABILITY_LIBRARY.map((a) => a.group))].map((name) => ({ name: name as string, list: found.filter((a) => a.group === name) }));
  const choose = (a: LibraryAbility) => {
    setPicked(a);
    setValues(startValues(a, snap, cards));
  };
  const missing = picked ? missingBlanks(picked, values) : [];
  const built = picked && !missing.length ? picked.build(clampValues(picked, values), snap) : null;
  return (
    <Modal title="Ability library" onClose={onClose}>
      <label>
        Search
        <input type="search" value={query} placeholder="burn, search your deck, boost your team…" onChange={(e) => setQuery(e.target.value)} />
      </label>
      <div className="ability-library">
        <div className="ability-library-list" aria-label="Ready-made abilities" role="group">
          {found.length === 0 && <p className="muted">Nothing matches. Try a shorter word.</p>}
          {groups.map((g) => (
            <div key={g.name}>
              {g.name && <h4>{g.name}</h4>}
              {g.list.map((a) => (
                <button key={a.id} type="button" aria-pressed={picked?.id === a.id} onClick={() => choose(a)}>
                  <strong>{a.name}</strong>
                  <span className="small muted">{a.about}</span>
                </button>
              ))}
            </div>
          ))}
        </div>
        <div className="stack" aria-live="polite">
          {!picked && <p className="muted">Pick an ability, then fill in the blanks. You can change anything about it afterwards.</p>}
          {picked && (
            <>
              <h3>{picked.name}</h3>
              <div className="row wrap">
                {picked.blanks.map((b) => {
                  const set = (v: string | number) => setValues({ ...values, [b.key]: v });
                  return b.kind === "number" ? (
                    <Num key={b.key} label={b.label} value={Number(values[b.key] ?? 0)} min={b.min} max={b.max} onChange={(n) => set(Math.round(n))} />
                  ) : (
                    <Pick key={b.key} label={b.label} value={String(values[b.key] ?? "")} empty={b.empty} options={blankOptions(b, snap, cards)} onChange={set} />
                  );
                })}
              </div>
              {built ? (
                <p className="ability-preview" aria-label="Library preview">
                  {describeAbility({ id: "library", ...built }, ctx)}
                </p>
              ) : (
                <p className="notice notice-warning small">Your game has nothing to pick for: {missing.join(", ")}. Add one in Game setup first.</p>
              )}
            </>
          )}
        </div>
      </div>
      <div className="modal-actions">
        <button type="button" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="primary" disabled={!built} onClick={() => built && onAdd(built)}>
          Add to card
        </button>
      </div>
    </Modal>
  );
}
