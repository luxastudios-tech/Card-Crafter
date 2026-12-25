// Card configuration: the card's back side (double-sided cards). The form is
// built from the back's card type, like the front's.
import { CARD_AUTO_TEXT_KEY, type Asset, type CardBackSide, type FieldKind, type SetupSnapshot } from "../api/types";
import { AutoTextSwitch, isAutoText } from "./AutoTextFields";
import { LivingArtSection } from "./LivingArtSection";
import { FieldInput, fieldProblem } from "./FieldInput";
import { CardFindings } from "../effects/checker";
import { backTypeId } from "../render/back";

/** Field kinds the engine reads only on an other side, so a "more information" back leaves them out. */
const PLAY_ONLY: FieldKind[] = ["abilities", "requirements", "xValue"];

export function backProblems(back: CardBackSide, frontType: string, snap: SetupSnapshot): Record<string, string> {
  const out: Record<string, string> = {};
  const ty = snap.cardTypes.find((t) => t.id === backTypeId(back, frontType));
  for (const f of ty?.data.fields ?? []) {
    const v = back.values?.[f.id];
    const empty = v === undefined || v === null || v === "" || (Array.isArray(v) && v.length === 0);
    // A "more information" back shows the front's value where it has none.
    if (empty && back.mode !== "face") continue;
    const p = fieldProblem(f, v);
    if (p) out[f.id] = p;
  }
  return out;
}

export function BackSideSection({
  snap,
  assets,
  back,
  frontType,
  frontName,
  frontValues,
  onChange,
  disabled,
  touched,
}: {
  snap: SetupSnapshot;
  assets: Asset[];
  back: CardBackSide;
  frontType: string;
  frontName: string;
  /** Copied onto an other side that has no values yet, as a starting point. */
  frontValues: Record<string, unknown>;
  onChange: (patch: Partial<CardBackSide>) => void;
  disabled: boolean;
  touched: boolean;
}) {
  const face = back.mode === "face";
  const typeId = backTypeId(back, frontType);
  const ty = snap.cardTypes.find((t) => t.id === typeId);
  const fields = (ty?.data.fields ?? []).filter((f) => face || !PLAY_ONLY.includes(f.kind));
  const problems = backProblems(back, frontType, snap);
  const setValue = (id: string, v: unknown) => {
    const values = { ...(back.values ?? {}) };
    if (v === undefined || v === null || v === "" || (Array.isArray(v) && v.length === 0 && !face)) delete values[id];
    else values[id] = v;
    onChange({ values });
  };
  return (
    <fieldset className="stack back-side-section" aria-label="Back side">
      <legend>Back side</legend>
      <div className="grid-2">
        <label>
          The back side is
          <select
            aria-label="The back side is"
            value={face ? "face" : "info"}
            disabled={disabled}
            onChange={(e) => {
              if (e.target.value !== "face") {
                // Its abilities are not used any more, so a text written from them stops following them.
                const { [CARD_AUTO_TEXT_KEY]: _, ...values } = back.values ?? {};
                return onChange({ mode: "info", cardTypeId: undefined, staysFlipped: undefined, values });
              }
              // An other side is a card of its own: start from the front's values.
              const start = Object.fromEntries(Object.entries(frontValues).filter(([k]) => !k.startsWith("$")));
              onChange({ mode: "face", values: { ...start, ...(back.values ?? {}) } });
            }}
          >
            <option value="info">More information about this card</option>
            <option value="face">Its other side</option>
          </select>
        </label>
        {face && (
          <label>
            Card type of the other side
            <select aria-label="Card type of the other side" value={back.cardTypeId ?? ""} disabled={disabled} onChange={(e) => onChange({ cardTypeId: e.target.value || undefined, values: {} })}>
              <option value="">Same as the front</option>
              {snap.cardTypes.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>
        )}
      </div>
      <p className="muted small">
        {face
          ? "In a match, an effect such as Flip a card turns it over. While flipped it is this card: its name, values, keywords and abilities. Damage, counters and its state stay. It is played front up, and turns front up again when it changes zone."
          : "Shown when the card is enlarged and on its back; it never changes how the card plays. Empty fields show the front's value."}
      </p>
      <div className="grid-2">
        <label>
          Name on the back
          <input aria-label="Name on the back" value={back.name ?? ""} maxLength={60} placeholder={frontName || "Same as the front"} disabled={disabled} onChange={(e) => onChange({ name: e.target.value })} />
        </label>
        <label>
          On small cards, show
          <select aria-label="On small cards, show" value={back.smallView ?? "backSide"} disabled={disabled} onChange={(e) => onChange({ smallView: e.target.value === "cardBack" ? "cardBack" : undefined })}>
            <option value="backSide">The back side</option>
            <option value="cardBack">The game's card back until enlarged</option>
          </select>
        </label>
      </div>
      {face && (
        <label className="check">
          <input type="checkbox" checked={!!back.staysFlipped} disabled={disabled} onChange={(e) => onChange({ staysFlipped: e.target.checked || undefined })} />
          Stays flipped when it moves to another zone
        </label>
      )}
      <div className="field-grid">
        {fields.map((f) => (
          <div key={f.id} className={`field ${f.kind === "longText" || f.kind === "keywords" || f.kind === "requirements" || f.kind === "abilities" ? "wide" : ""}`}>
            <span className="field-label">
              {f.label}
              {f.required && face && <span aria-hidden> *</span>}
            </span>
            <FieldInput field={f} label={`Back: ${f.label}`} value={back.values?.[f.id]} snap={snap} assets={assets} disabled={disabled || (face && isAutoText(f, back.values ?? {}))} onChange={(v) => setValue(f.id, v)} />
            {face && <AutoTextSwitch field={f} type={ty} values={back.values ?? {}} label={`Back: ${f.label}`} disabled={disabled} onChange={(values) => onChange({ values })} />}
            {problems[f.id] && touched && <small className="error">{problems[f.id]}</small>}
          </div>
        ))}
      </div>
      <LivingArtSection fields={fields} values={back.values ?? {}} assets={assets} disabled={disabled} prefix="Back: " onChange={(values) => onChange({ values })} />
      <CardFindings />
    </fieldset>
  );
}
