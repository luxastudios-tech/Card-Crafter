// Card configuration: living artwork. More pictures on top of the one in an
// image field, each drifting by its own amount while the card is enlarged.
import { useState } from "react";
import { assetUrl } from "../api/client";
import { CARD_LIVING_KEY, type Asset, type CardTypeData, type LivingArt } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { MAX_LIVING_LAYERS, livingOf } from "../render/living";

function MoveInput({ label, value, disabled, onChange }: { label: string; value: number; disabled: boolean; onChange: (n: number) => void }) {
  return (
    <label className="inline">
      Movement
      <input type="range" aria-label={label} min={-100} max={100} step={5} value={value} disabled={disabled} onChange={(e) => onChange(Number(e.target.value))} />
      <span className="muted small">{value}</span>
    </label>
  );
}

/**
 * The layers of every picture in `values` (a card's, its back side's or a
 * version's). Shows nothing where there is no picture to put layers on.
 */
export function LivingArtSection({ fields, values, assets, disabled, prefix = "", onChange }: { fields: CardTypeData["fields"]; values: Record<string, unknown>; assets: Asset[]; disabled: boolean; /** Put before every label, to tell sides apart. */ prefix?: string; onChange: (values: Record<string, unknown>) => void }) {
  const [opened, setOpened] = useState(false);
  const pictures = fields.filter((f) => f.kind === "image" && values[f.id]);
  if (!pictures.length) return null;
  const living = livingOf(values);
  if (!opened && !pictures.some((f) => living[f.id]?.layers.length))
    return (
      <div>
        <button type="button" className="link" aria-label={`${prefix}Add living artwork`} disabled={disabled} onClick={() => setOpened(true)}>
          Add living artwork…
        </button>
      </div>
    );
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  const set = (field: string, art: LivingArt) => {
    const all = { ...living };
    if (art.layers.length) all[field] = art;
    else delete all[field];
    const next = { ...values };
    if (Object.keys(all).length) next[CARD_LIVING_KEY] = all;
    else delete next[CARD_LIVING_KEY];
    onChange(next);
  };
  return (
    <fieldset className="stack living-section" aria-label={`${prefix}Living artwork`}>
      <legend>Living artwork</legend>
      <p className="muted small">
        Give a picture depth: put up to {MAX_LIVING_LAYERS} pictures with see-through parts on top of it. While the card is shown large, each layer drifts with the pointer by its own amount. On small cards, in print and in saved images they lie still.
      </p>
      {pictures.map((f) => {
        const art: LivingArt = living[f.id] ?? { move: 0, layers: [] };
        const setLayer = (i: number, patch: Partial<LivingArt["layers"][number]>) => set(f.id, { ...art, layers: art.layers.map((l, j) => (j === i ? { ...l, ...patch } : l)) });
        const swap = (i: number, j: number) => {
          const layers = [...art.layers];
          [layers[i], layers[j]] = [layers[j], layers[i]];
          set(f.id, { ...art, layers });
        };
        const name = `${prefix}${f.label}`;
        const front = art.layers.at(-1)?.move ?? 0;
        return (
          <div key={f.id} className="stack tight" role="group" aria-label={`Layers of ${name}`}>
            <strong>{f.label}</strong>
            {art.layers.length > 0 && (
              <div className="living-row">
                <span className="grow">Back: the picture itself</span>
                <MoveInput label={`Movement of ${name}`} value={art.move} disabled={disabled} onChange={(move) => set(f.id, { ...art, move })} />
              </div>
            )}
            {art.layers.map((l, i) => (
              <div key={i} className="living-row">
                <img src={assetUrl(l.assetId)} alt="" />
                <span className="grow">
                  <ImageSelect label={`${name}, layer ${i + 1}`} kind="artwork" value={l.assetId} images={images} disabled={disabled} emptyLabel="Remove this layer" onChange={(id) => (id ? setLayer(i, { assetId: id }) : set(f.id, { ...art, layers: art.layers.filter((_, j) => j !== i) }))} />
                </span>
                <MoveInput label={`Movement of ${name}, layer ${i + 1}`} value={l.move} disabled={disabled} onChange={(move) => setLayer(i, { move })} />
                <button type="button" className="icon" aria-label={`Bring ${name}, layer ${i + 1} forward`} disabled={disabled || i === art.layers.length - 1} onClick={() => swap(i, i + 1)}>
                  ↑
                </button>
                <button type="button" className="icon" aria-label={`Send ${name}, layer ${i + 1} backward`} disabled={disabled || i === 0} onClick={() => swap(i, i - 1)}>
                  ↓
                </button>
                <button type="button" className="link" aria-label={`Remove ${name}, layer ${i + 1}`} disabled={disabled} onClick={() => set(f.id, { ...art, layers: art.layers.filter((_, j) => j !== i) })}>
                  Remove
                </button>
              </div>
            ))}
            {art.layers.length < MAX_LIVING_LAYERS && (
              <div className="living-row">
                <span className="grow">
                  <ImageSelect
                    label={`Add a layer to ${name}`}
                    kind="artwork"
                    value={null}
                    images={images}
                    disabled={disabled}
                    emptyLabel="Add a layer on top…"
                    // Nearer layers move more, so a new one starts there.
                    onChange={(id) => id && set(f.id, { move: art.layers.length ? art.move : -30, layers: [...art.layers, { assetId: id, move: Math.min(100, Math.max(0, front) + 40) }] })}
                  />
                </span>
              </div>
            )}
          </div>
        );
      })}
      <p className="muted small">Layers fill the same space as the picture, so save them from your drawing program at the same size. Below zero, a layer moves away from the pointer.</p>
    </fieldset>
  );
}
