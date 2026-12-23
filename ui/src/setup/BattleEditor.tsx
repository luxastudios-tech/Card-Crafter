// Game rules > Table > Battle screen: enlarging cards on hover, element
// icons on cards, how resources and element pools look, and per zone how
// drawn cards travel to the hand. Stored in `rules.table`.
import type { AmountLook, AmountStyle, Asset, DrawMotion, HoverZoom, SetupSnapshot, TableLayout, VisualSlot, ZoneLayout } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { SlotPicker } from "../vfx/components";
import { ColorInput } from "./controls";
import { DEFAULT_HOVER_ZOOM } from "../table/battle";

export const MOTION_LABELS: Record<DrawMotion, string> = { slide: "Slide to the hand", flip: "Slide and turn over", fade: "Fade in", none: "No movement" };
const STYLE_LABELS: Record<AmountStyle, string> = { number: "Name and number", bar: "Bar", pips: "Pips (one per point)", hidden: "Hidden" };

const num = (v: string, min: number, max: number, fallback: number) => {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(max, Math.max(min, n)) : fallback;
};

export function BattleSettings({ table, snap, assets, disabled, set }: { table: TableLayout; snap: Pick<SetupSnapshot, "resources" | "elements">; assets: Asset[]; disabled?: boolean; set: (patch: Partial<TableLayout>) => void }) {
  const zoom = table.hoverZoom ?? DEFAULT_HOVER_ZOOM;
  const setZoom = (patch: Partial<HoverZoom>) => set({ hoverZoom: { ...zoom, ...patch } });
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  const setAmount = (id: string, patch: Partial<AmountLook>) => set({ amounts: { ...(table.amounts ?? {}), [id]: { ...(table.amounts?.[id] ?? {}), ...patch } } });
  const rows = [
    ...snap.resources.map((r) => ({ id: r.id, name: r.name, kind: "Resource", color: r.data.color, max: r.data.maxValue })),
    ...snap.elements.map((e) => ({ id: e.id, name: e.name, kind: "Element pool", color: e.data.color, max: e.data.pool?.max ?? null })),
  ];
  return (
    <section className="stack" aria-label="Battle screen">
      <h3>Battle screen</h3>
      <h4>Enlarge on hover</h4>
      <p className="muted small">A card the pointer rests on is drawn large so it is easy to read. Players turn it on or off with <strong>Enlarge on hover</strong> at the table; these settings say how it looks.</p>
      <div className="row wrap">
        <label>
          After (seconds)
          <input type="number" className="narrow" aria-label="Enlarge after (seconds)" min={0} max={10} step={0.1} value={zoom.delay} disabled={disabled} onChange={(e) => setZoom({ delay: num(e.target.value, 0, 10, zoom.delay) })} />
        </label>
        <label>
          Size (% of the window's height)
          <input type="number" className="narrow" aria-label="Enlarged card size" min={20} max={95} step={1} value={zoom.size} disabled={disabled} onChange={(e) => setZoom({ size: num(e.target.value, 20, 95, zoom.size) })} />
        </label>
        <label className="check">
          <input type="checkbox" checked={!!zoom.allZones} disabled={disabled} onChange={(e) => setZoom({ allZones: e.target.checked })} />
          Every face-up card, not only cards in hand
        </label>
      </div>
      <label className="check">
        <input type="checkbox" checked={!!table.showElements} disabled={disabled} onChange={(e) => set({ showElements: e.target.checked || undefined })} />
        Show element icons on cards on the table
      </label>
      <label className="check">
        <input type="checkbox" checked={!!table.centerPopups} disabled={disabled} onChange={(e) => set({ centerPopups: e.target.checked || undefined })} />
        Show choices, "may respond" prompts and the match result in a pop-up in the middle of the screen
      </label>
      <label className="check" title="You can always ask for a suggestion while testing; this adds the button to the published game">
        <input type="checkbox" checked={!!table.coach} disabled={disabled} onChange={(e) => set({ coach: e.target.checked || undefined })} />
        Let players of the published game ask the computer to suggest a move
      </label>
      <label className="check" title="Adds a Replays screen to the published game, with the last 20 matches and the ones the player keeps">
        <input type="checkbox" checked={!!table.replays} disabled={disabled} onChange={(e) => set({ replays: e.target.checked || undefined })} />
        Let players of the published game watch their last matches again
      </label>
      {rows.length > 0 && (
        <table className="table compact" aria-label="How amounts look">
          <thead>
            <tr>
              <th>Resource or element</th>
              <th>Shown as</th>
              <th>Color</th>
              <th>Icon</th>
              <th>Full bar</th>
              <th>Name</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const a = table.amounts?.[r.id] ?? {};
              const style = a.style ?? "number";
              return (
                <tr key={r.id}>
                  <td>
                    {r.name} <span className="muted small">({r.kind.toLowerCase()})</span>
                  </td>
                  <td>
                    <select aria-label={`How ${r.name} is shown`} value={style} disabled={disabled} onChange={(e) => setAmount(r.id, { style: e.target.value as AmountStyle })}>
                      {Object.entries(STYLE_LABELS).map(([k, l]) => (
                        <option key={k} value={k}>
                          {l}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <ColorInput label={`Color of ${r.name}`} value={a.color ?? ""} disabled={disabled || style === "hidden"} onChange={(color) => setAmount(r.id, { color: color || undefined })} />
                  </td>
                  <td>
                    <ImageSelect label={`Icon of ${r.name}`} kind="icons" value={a.iconAssetId ?? null} images={images} disabled={disabled || style === "hidden"} emptyLabel="Its own icon" optionLabel={(x) => `${x.originalFilename} (${x.kind})`} onChange={(id) => setAmount(r.id, { iconAssetId: id ?? undefined })} />
                  </td>
                  <td>
                    <input
                      type="number"
                      className="narrow"
                      aria-label={`Full bar of ${r.name}`}
                      min={1}
                      max={1000}
                      placeholder={r.max !== null ? String(r.max) : "auto"}
                      value={a.max ?? ""}
                      disabled={disabled || (style !== "bar" && style !== "pips")}
                      onChange={(e) => setAmount(r.id, { max: e.target.value === "" ? undefined : num(e.target.value, 1, 1000, 10) })}
                    />
                  </td>
                  <td>
                    <label className="check">
                      <input type="checkbox" aria-label={`Hide the name of ${r.name}`} checked={!!a.hideName} disabled={disabled || style === "hidden"} onChange={(e) => setAmount(r.id, { hideName: e.target.checked || undefined })} />
                      Hide
                    </label>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      <p className="muted small">A bar fills up to "Full bar" (empty: the resource's maximum, else its starting amount). Hidden amounts still count in the game; the developer view shows them dimmed.</p>
    </section>
  );
}

/** How cards drawn from one zone travel to the hand, and an optional effect where they land. */
export function ZoneDrawSettings({ name, zl, snap, disabled, onChange }: { name: string; zl: ZoneLayout | undefined; snap: SetupSnapshot; disabled?: boolean; onChange: (patch: Partial<ZoneLayout>) => void }) {
  return (
    <div className="stack tight">
      <select aria-label={`How cards drawn from ${name} move`} value={zl?.drawMotion ?? "slide"} disabled={disabled} onChange={(e) => onChange({ drawMotion: e.target.value as DrawMotion })}>
        {Object.entries(MOTION_LABELS).map(([k, l]) => (
          <option key={k} value={k}>
            {l}
          </option>
        ))}
      </select>
      <SlotPicker compact label={`Effect on arrival (${name})`} value={zl?.drawEffect} snap={snap} disabled={disabled} onChange={(s: VisualSlot | undefined) => onChange({ drawEffect: s })} />
    </div>
  );
}

/** The hand's spread, for zones held in a hand. */
export function SpreadField({ name, zl, disabled, onChange }: { name: string; zl: ZoneLayout | undefined; disabled?: boolean; onChange: (spread: number | undefined) => void }) {
  return (
    <label className="small">
      Spread (°)
      <input type="number" className="narrow" aria-label={`Spread of ${name}`} min={0} max={120} step={1} value={zl?.spread ?? 30} disabled={disabled} onChange={(e) => onChange(num(e.target.value, 0, 120, 30))} />
    </label>
  );
}
