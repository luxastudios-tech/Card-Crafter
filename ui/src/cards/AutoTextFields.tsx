// The rules text of a card that is written from its abilities: the hook the
// card editor uses, the switch beside a text field, and the part of the app
// that keeps all such texts up to date.
import { useEffect, useMemo } from "react";
import { onGameChanged } from "../api/client";
import { CARD_AUTO_TEXT_KEY, type AutoText, type CardTypeData, type FieldDef, type SetupItem, type SetupSnapshot } from "../api/types";
import { useCardOptions } from "../effects/controls";
import type { DescribeContext } from "../effects/describe";
import { useEffectLibrary } from "../effects/library";
import { plainText } from "../render/markup";
import { useApp } from "../state/AppContext";
import { onOtherWindow } from "../studio/windows";
import { autoTextOf, fillBothSides, refreshTexts } from "./autoText";

type Values = Record<string, unknown>;

/** Writes the text into values that ask for it, as they are edited. */
export function useAutoText(snap: SetupSnapshot | null): (values: Values, typeId: string) => Values {
  const lib = useEffectLibrary();
  const cards = useCardOptions();
  return useMemo(() => {
    // Before the effects are known their names would be missing.
    if (!snap || lib.loading) return (values) => values;
    const ctx: DescribeContext = { snap, library: lib.effects, cardNames: Object.fromEntries(cards.map((c) => [c.value, c.label])) };
    return (values, typeId) => fillBothSides(values, typeId, ctx);
  }, [snap, lib.loading, lib.effects, cards]);
}

/** Whether this field's text is written from the abilities, so it can't be typed. */
export const isAutoText = (field: FieldDef, values: Values) => autoTextOf(values)?.field === field.id;

/** The switch below a long text field; nothing for a card type without abilities. */
export function AutoTextSwitch({ field, type, values, label, disabled, onChange }: { field: FieldDef; type: SetupItem<CardTypeData> | undefined; values: Values; label?: string; disabled?: boolean; onChange: (values: Values) => void }) {
  const fields = type?.data.fields ?? [];
  if (field.kind !== "longText" || !fields.some((f) => f.kind === "abilities")) return null;
  const a = autoTextOf(values);
  const on = a?.field === field.id;
  const set = (next: AutoText | undefined) => {
    const { [CARD_AUTO_TEXT_KEY]: _, ...rest } = values;
    onChange(next ? { ...rest, [CARD_AUTO_TEXT_KEY]: next } : rest);
  };
  const typed = typeof values[field.id] === "string" && plainText(values[field.id] as string).trim() !== "";
  return (
    <div className="auto-text">
      <label className="check" title="The text changes by itself when an ability changes, or something it names is renamed.">
        <input type="checkbox" aria-label={`${label ?? field.label}: write it from the abilities`} checked={on} disabled={disabled} onChange={(e) => set(e.target.checked ? { field: field.id } : undefined)} />
        Write this from the abilities{!on && typed ? " (replaces the text above)" : ""}
      </label>
      {on && fields.some((f) => f.kind === "keywords") && (
        <label className="check">
          <input type="checkbox" checked={!!a.keywords} disabled={disabled} onChange={(e) => set({ field: field.id, ...(e.target.checked ? { keywords: true } : {}) })} />
          Keywords first
        </label>
      )}
      {on && <small className="muted">Give an ability its own text to word it yourself.</small>}
    </div>
  );
}

/** Changes often come in bursts. */
const WAIT_MS = 200;

/** Keeps the texts up to date after changes anywhere in the game. */
export function AutoTextKeeper() {
  const { project } = useApp();
  const id = project && !project.readOnly ? project.summary.id : undefined;
  useEffect(() => {
    if (!id) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let busy = false;
    let again = false;
    let live = true;
    const run = async () => {
      if (busy) {
        again = true;
        return;
      }
      busy = true;
      // A text that stays old for now is tried again with the next change.
      await refreshTexts().catch(() => undefined);
      busy = false;
      if (again && live) {
        again = false;
        void run();
      }
    };
    const soon = () => {
      clearTimeout(timer);
      timer = setTimeout(() => void run(), WAIT_MS);
    };
    soon();
    const stop = onGameChanged(soon);
    const stopOther = onOtherWindow((c) => c === "data" && soon());
    return () => {
      live = false;
      stop();
      stopOther();
      clearTimeout(timer);
    };
  }, [id]);
  return null;
}
