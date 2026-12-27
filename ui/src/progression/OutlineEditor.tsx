// How an outline looks: its shape, second color and size, with a face to try it on.
import { Check, ColorInput } from "../setup/controls";
import type { Look, Outline, OutlineShape } from "./goalTypes";
import { OUTLINE_SHAPES, outlineOf } from "./goals";
import { OutlineArt } from "./outlineArt";

export function OutlineEditor({ look, onChange, disabled }: { look: Look; onChange: (o: Partial<Outline>) => void; disabled?: boolean }) {
  const o = outlineOf(look);
  const set = (patch: Partial<Outline>) => onChange({ ...look.outline, ...patch });
  const slider = (label: string, key: "width" | "scale", min: number, max: number) => (
    <label>
      {label}
      <input type="range" min={min} max={max} value={o[key]} disabled={disabled} onChange={(e) => set({ [key]: Number(e.target.value) })} />
    </label>
  );
  return (
    <div className="outline-editor">
      <span className="look-avatar look-face" role="img" aria-label={`${look.name} around an avatar`}>
        <OutlineArt look={look} />
      </span>
      <div className="stack">
        {look.assetId ? (
          <>
            {slider("Picture size", "scale", 100, 200)}
            <p className="small muted">Use a square PNG or WebP with a see-through middle. Make it larger or smaller until its opening fits the avatar.</p>
          </>
        ) : (
          <>
            <div className="outline-shapes" role="group" aria-label="Shape">
              {OUTLINE_SHAPES.map((s) => (
                <button key={s.shape} type="button" aria-pressed={o.shape === s.shape} disabled={disabled} onClick={() => set({ shape: s.shape as OutlineShape })}>
                  <span className="look-avatar look-face">
                    <OutlineArt look={{ color: look.color, outline: { ...look.outline, shape: s.shape, glow: false, motion: "none" } }} />
                  </span>
                  {s.name}
                </button>
              ))}
            </div>
            <div className="row wrap">
              {o.shape !== "solid" && <ColorInput label="Second color" value={o.color2} disabled={disabled} onChange={(color2) => set({ color2 })} />}
              {slider("Thickness", "width", 2, 16)}
            </div>
          </>
        )}
        <div className="row wrap">
          <label>
            Movement
            <select value={o.motion} disabled={disabled} onChange={(e) => set({ motion: e.target.value as Outline["motion"] })}>
              <option value="none">Stands still</option>
              <option value="spin">Turns slowly</option>
              <option value="pulse">Pulses with light</option>
            </select>
          </label>
          <Check label="Glows" checked={o.glow} disabled={disabled} onChange={(glow) => set({ glow })} />
        </div>
      </div>
    </div>
  );
}
