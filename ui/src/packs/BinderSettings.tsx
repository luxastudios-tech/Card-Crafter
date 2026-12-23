// Front End > Collection: whether players get binders, and how they look.
import type { Asset, BinderOptions } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { Check, ColorInput, NumberInput } from "../setup/controls";
import { DEFAULT_BINDER } from "./binder";

const side = (v: number | null | undefined) => Math.max(1, Math.min(5, Math.round(v ?? 1)));

export function BinderSettings({ value, images, onChange }: { value: Partial<BinderOptions> | undefined; images: Asset[]; onChange: (b: Partial<BinderOptions> | undefined) => void }) {
  const b = { ...DEFAULT_BINDER, ...value };
  const set = (p: Partial<BinderOptions>) => onChange({ ...value, ...p });
  return (
    <div className="stack" role="group" aria-label="Binders">
      <Check label="Players can flip through binders, one for each set" checked={!!value} onChange={(on) => onChange(on ? {} : undefined)} />
      {value && (
        <>
          <p className="small muted">Missing cards leave an empty pocket. Players can still switch to the list of all cards.</p>
          <div className="row wrap">
            <NumberInput label="Pockets across" value={b.columns} min={1} max={5} onChange={(v) => set({ columns: side(v) })} />
            <NumberInput label="Pockets down" value={b.rows} min={1} max={5} onChange={(v) => set({ rows: side(v) })} />
            <label>
              Cards in order of
              <select value={b.order ?? "name"} onChange={(e) => set({ order: e.target.value === "name" ? undefined : (e.target.value as BinderOptions["order"]) })}>
                <option value="name">Name</option>
                <option value="rarity">Rarity</option>
                <option value="cardType">Card type</option>
                <option value="element">Element</option>
              </select>
            </label>
          </div>
          <Check label="Every version of a card has a pocket of its own" checked={b.versions} onChange={(versions) => set({ versions })} />
          <Check label="Empty pockets say which card is missing" checked={b.names} onChange={(names) => set({ names })} />
          <div className="row wrap">
            <Check label="Covers in the color of each set" checked={!b.coverColor} onChange={(on) => set({ coverColor: on ? undefined : "#5b3a29" })} />
            {b.coverColor && <ColorInput label="Cover color" value={b.coverColor} onChange={(v) => set({ coverColor: v || undefined })} />}
            <ColorInput label="Page color" value={b.pageColor ?? "#efe8d8"} onChange={(v) => set({ pageColor: v || undefined })} />
            <label>
              Cover picture
              <ImageSelect label="Cover picture" kind="artwork" value={b.coverAssetId ?? null} images={images} emptyLabel="None" onChange={(id) => set({ coverAssetId: id ?? undefined })} />
            </label>
          </div>
        </>
      )}
    </div>
  );
}
