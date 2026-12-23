// The top of the Rules tab: which format's rules are being changed, and the
// formats themselves (add, name, describe, delete).
import type { ReactNode } from "react";
import type { GameFormat, GameRules } from "../api/types";
import { hasFormats, mainFormatName, newFormatId, newFormatName, type FormatPart } from "./formats";

const MAX_FORMATS = 20;

export function FormatsBar({ rules, current, disabled, onPick, onChange }: { /** The game's rules, not seen through a format. */ rules: GameRules; current: string; disabled?: boolean; onPick: (id: string) => void; onChange: (r: GameRules) => void }) {
  const formats = rules.formats ?? [];
  const f = formats.find((x) => x.id === current);
  const setFormats = (list: GameFormat[]) => {
    const next: GameRules = { ...rules, formats: list };
    if (list.length === 0) {
      delete next.formats;
      delete next.mainFormat;
    }
    onChange(next);
  };
  const patch = (p: Partial<GameFormat>) => {
    if (!f) return;
    const next = { ...f, ...p };
    if (!next.description) delete next.description;
    setFormats(formats.map((x) => (x.id === f.id ? next : x)));
  };
  const add = () => {
    const id = newFormatId();
    setFormats([...formats, { id, name: newFormatName(rules) }]);
    onPick(id);
  };
  const addButton = (
    <button type="button" disabled={disabled || formats.length >= MAX_FORMATS} onClick={add}>
      Add format
    </button>
  );
  if (!hasFormats(rules))
    return (
      <div className="row wrap formats-bar" aria-label="Formats">
        <span className="muted small grow">These rules are the whole game. Add a format to offer another way to play it, such as a quick mode with small decks.</span>
        {addButton}
      </div>
    );
  return (
    <fieldset className="stack formats-bar" aria-label="Formats">
      <legend>Formats</legend>
      <div className="row wrap">
        <div className="segmented wrap" role="group" aria-label="Rules of">
          <button type="button" aria-pressed={!f} onClick={() => onPick("")}>
            {mainFormatName(rules)}
          </button>
          {formats.map((x) => (
            <button type="button" key={x.id} aria-pressed={x.id === current} onClick={() => onPick(x.id)}>
              {x.name.trim() || "Unnamed"}
            </button>
          ))}
        </div>
        {addButton}
      </div>
      {f ? (
        <>
          <div className="row wrap">
            <label>
              Format name
              <input value={f.name} maxLength={60} disabled={disabled} onChange={(e) => patch({ name: e.target.value })} />
            </label>
            <label className="grow">
              Description
              <input value={f.description ?? ""} maxLength={200} disabled={disabled} placeholder="e.g. Small decks and short matches" onChange={(e) => patch({ description: e.target.value })} />
            </label>
            <button
              type="button"
              className="link danger-text"
              disabled={disabled}
              onClick={() => {
                setFormats(formats.filter((x) => x.id !== f.id));
                onPick("");
              }}
            >
              Delete this format
            </button>
          </div>
          <p className="muted small">
            {f.name.trim() || "This format"} follows the {mainFormatName(rules)} rules, except for the parts below you give it. Zones, phases, combat and the rest are the same in every format. Decks are built for one format.
          </p>
        </>
      ) : (
        <div className="row wrap">
          <label>
            Name of the main format
            <input value={rules.mainFormat ?? ""} maxLength={60} disabled={disabled} placeholder="Standard" onChange={(e) => {
              const next: GameRules = { ...rules, mainFormat: e.target.value };
              if (!next.mainFormat) delete next.mainFormat;
              onChange(next);
            }} />
          </label>
          <p className="muted small grow">The rules below are the main format. The other formats follow them, except for the parts they set themselves.</p>
        </div>
      )}
    </fieldset>
  );
}

/** One part of a format's rules: the same as the main format's, or its own, with the settings to change. */
export function FormatPartSwitch({ rules, format, part, what, disabled, onChange, children }: { rules: GameRules; format: GameFormat; part: FormatPart; /** "how the match starts" */ what: string; disabled?: boolean; onChange: (r: GameRules) => void; children: ReactNode }) {
  const own = format[part] !== undefined;
  const main = mainFormatName(rules);
  return (
    <>
      <label className="check">
        <input
          type="checkbox"
          checked={own}
          disabled={disabled}
          onChange={(e) => {
            const next = { ...format };
            // Starts as a copy of the main rules, to change from there.
            if (e.target.checked) Object.assign(next, { [part]: structuredClone(rules[part]) });
            else delete next[part];
            onChange({ ...rules, formats: (rules.formats ?? []).map((f) => (f.id === format.id ? next : f)) });
          }}
        />
        {format.name.trim() || "This format"} has its own rules for {what}
      </label>
      {own ? children : <p className="muted small">The same as {main}, also when those rules change.</p>}
    </>
  );
}
