// Editors for parts of the front end: button actions, button looks, menu
// items, and pickers for fonts and cards.
import { useState } from "react";
import type { Asset, ButtonStyle, Card, FrontAction, FrontEnd, MenuItem, PlayMode, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { useGameStyle } from "../render/gameStyle";
import { shopPacks } from "../packs/pay";
import { Check, ColorInput, StyleFontOptions } from "../setup/controls";
import { NumberField } from "../routes/TableDesigner";
import { ButtonMotionEditor } from "./MotionEditors";
import { ACTION_LABELS, actionAvailable } from "./model";

/** An empty color field means "not set". */
export const col = (v: string) => (v ? v : undefined);

export function ActionEditor({ value, onChange, front, snap, label = "Does" }: { value: FrontAction; onChange: (a: FrontAction) => void; front: FrontEnd; snap: SetupSnapshot; label?: string }) {
  const screens = front.screens ?? [];
  const campaigns = snap.rules.campaigns?.list ?? [];
  const runs = snap.rules.campaigns?.runs ?? [];
  const openShops = (snap.rules.campaigns?.shops ?? []).filter((s) => !s.campaign);
  return (
    <div className="stack" role="group" aria-label={label}>
      <label>
        {label}
        <select
          aria-label={label}
          value={value.type}
          onChange={(e) => {
            const t = e.target.value as FrontAction["type"];
            if (t === "screen") onChange({ type: "screen", screenId: screens[0]?.id ?? "" });
            else if (t === "play") onChange({ type: "play" });
            else if (t === "shop") onChange({ type: "shop", shop: openShops[0]?.id ?? "" });
            else onChange({ type: t } as FrontAction);
          }}
        >
          {(Object.keys(ACTION_LABELS) as FrontAction["type"][])
            .filter((t) => (t !== "packs" || snap.rules.packs?.enabled || value.type === "packs") && ((t !== "limited" && t !== "puzzles" && t !== "tutorial" && t !== "replays") || actionAvailable({ type: t }, snap) || value.type === t) && (t !== "campaign" || campaigns.length > 0 || value.type === "campaign") && (t !== "run" || runs.length > 0 || value.type === "run") && (t !== "shop" || openShops.length > 0 || value.type === "shop") && ((t !== "events" && t !== "gifts" && t !== "tracks" && t !== "unlocks") || actionAvailable({ type: t }, snap) || value.type === t))
            .map((t) => (
              <option key={t} value={t}>
                {ACTION_LABELS[t]}
              </option>
            ))}
        </select>
      </label>
      {value.type === "screen" && (
        <label>
          Screen
          <select aria-label={`${label}: screen`} value={value.screenId} onChange={(e) => onChange({ type: "screen", screenId: e.target.value })}>
            {screens.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {value.type === "play" && (
        <>
          <label>
            Other side played by
            <select aria-label={`${label}: who plays`} value={value.mode ?? "choose"} onChange={(e) => onChange({ type: "play", mode: e.target.value as PlayMode, opponent: e.target.value === "computer" ? value.opponent : undefined })}>
              <option value="choose">The player chooses</option>
              <option value="computer">The computer</option>
              <option value="hotseat">A second player on this device</option>
            </select>
          </label>
          {value.mode === "computer" && (
            <label>
              Computer opponent
              <select aria-label={`${label}: opponent`} value={value.opponent ?? ""} onChange={(e) => onChange({ ...value, opponent: e.target.value || undefined })}>
                <option value="">Built-in (Normal)</option>
                {snap.aiOpponents.map((o) => (
                  <option key={o.id} value={o.id}>
                    {o.name}
                  </option>
                ))}
              </select>
            </label>
          )}
        </>
      )}
      {value.type === "run" && runs.length > 1 && (
        <label>
          Run
          <select aria-label={`${label}: run`} value={value.run ?? ""} onChange={(e) => onChange({ type: "run", ...(e.target.value ? { run: e.target.value } : {}) })}>
            <option value="">The player chooses</option>
            {runs.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {value.type === "campaign" && campaigns.length > 1 && (
        <label>
          Campaign
          <select aria-label={`${label}: campaign`} value={value.campaign ?? ""} onChange={(e) => onChange({ type: "campaign", ...(e.target.value ? { campaign: e.target.value } : {}) })}>
            <option value="">The player chooses</option>
            {campaigns.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {value.type === "shop" && (
        <label>
          Shop
          <select aria-label={`${label}: shop`} value={value.shop} onChange={(e) => onChange({ type: "shop", shop: e.target.value })}>
            {!openShops.some((s) => s.id === value.shop) && <option value={value.shop}>A missing shop</option>}
            {openShops.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {value.type === "packs" && <PackChoice value={value.packs} snap={snap} label={label} onChange={(packs) => onChange({ type: "packs", ...(packs ? { packs } : {}) })} />}
      {value.type === "packs" && !snap.rules.packs?.enabled && <p className="small danger-text">This game has no card packs, so players will not see this.</p>}
      {(value.type === "goals" || value.type === "looks" || value.type === "tournaments") && !actionAvailable(value, snap) && <p className="small danger-text">This game has none yet (the Rewards tab), so players will not see this.</p>}
      {value.type === "limited" && !actionAvailable(value, snap) && <p className="small danger-text">This game has no sealed or draft events (Card packs, Sealed and draft), so players will not see this.</p>}
      {value.type === "tutorial" && !actionAvailable(value, snap) && <p className="small danger-text">This game has no tutorial (Scenarios), so players will not see this.</p>}
      {value.type === "puzzles" && !actionAvailable(value, snap) && <p className="small danger-text">This game has no puzzles (Scenarios), so players will not see this.</p>}
      {value.type === "replays" && !actionAvailable(value, snap) && <p className="small danger-text">Watching matches again is off (Table designer, battle settings), so players will not see this.</p>}
    </div>
  );
}

/** Which packs a button opens: all there are, or some. */
function PackChoice({ value, snap, label, onChange }: { value: string[] | undefined; snap: SetupSnapshot; label: string; onChange: (ids: string[] | undefined) => void }) {
  const packs = shopPacks(snap.rules.packs);
  const hidden = (snap.rules.packs?.packs?.length ?? 0) - packs.length;
  if (packs.length < 2 && !value?.length) return null;
  return (
    <div className="stack tight">
      <label>
        Packs
        <select aria-label={`${label}: packs`} value={value?.length ? "some" : ""} onChange={(e) => onChange(e.target.value ? packs.slice(0, 1).map((p) => p.id) : undefined)}>
          <option value="">Every pack</option>
          <option value="some">Only some packs</option>
        </select>
      </label>
      {!!value?.length && packs.map((p) => <Check key={p.id} label={p.name} checked={value.includes(p.id)} disabled={value.length === 1 && value[0] === p.id} onChange={(on) => onChange(on ? [...value, p.id] : value.filter((x) => x !== p.id))} />)}
      {hidden > 0 && <p className="small muted">Packs marked Campaign only are opened inside campaigns, not here.</p>}
    </div>
  );
}

export function ButtonStyleEditor({ value, onChange, images, title = "Button look", theme }: { value: ButtonStyle | undefined; onChange: (s: ButtonStyle | undefined) => void; images: Asset[]; title?: string; /** The theme's own look. */ theme?: boolean }) {
  const s = value ?? {};
  const set = (patch: Partial<ButtonStyle>) => {
    const next: ButtonStyle = { ...s, ...patch };
    for (const k of Object.keys(next) as (keyof ButtonStyle)[]) if (next[k] === undefined || next[k] === "") delete next[k];
    onChange(Object.keys(next).length ? next : undefined);
  };
  return (
    <details className="stack" open={false}>
      <summary>{title}</summary>
      <div className="row wrap">
        <ColorInput label="Color" value={s.color ?? ""} onChange={(v) => set({ color: col(v) })} />
        <ColorInput label="Text color" value={s.textColor ?? ""} onChange={(v) => set({ textColor: col(v) })} />
        <ColorInput label="Outline" value={s.borderColor ?? ""} onChange={(v) => set({ borderColor: col(v) })} />
        <ColorInput label="Color when pointed at" value={s.hoverColor ?? ""} onChange={(v) => set({ hoverColor: col(v) })} />
      </div>
      <div className="row wrap">
        <NumberField label="Corner rounding" value={s.radius ?? 1} step={0.5} min={0} max={50} onChange={(v) => set({ radius: Math.min(50, Math.max(0, v)) })} />
        <NumberField label="Text size" value={s.textSize ?? 3} step={0.5} min={0.5} max={30} onChange={(v) => set({ textSize: Math.min(30, Math.max(0.5, v)) })} />
      </div>
      <ButtonMotionEditor value={s} onChange={set} theme={!!theme} />
      <label>
        Image
        <ImageSelect label={`${title}: image`} kind="other" value={s.imageAssetId ?? null} images={images} emptyLabel="None (use the color)" onChange={(id) => set({ imageAssetId: id ?? undefined })} />
      </label>
      {s.imageAssetId && (
        <>
          <label>
            Image when pointed at
            <ImageSelect label={`${title}: image when pointed at`} kind="other" value={s.hoverAssetId ?? null} images={images} emptyLabel="Same image" onChange={(id) => set({ hoverAssetId: id ?? undefined })} />
          </label>
          <label>
            Image when pressed
            <ImageSelect label={`${title}: image when pressed`} kind="other" value={s.pressedAssetId ?? null} images={images} emptyLabel="Same image" onChange={(id) => set({ pressedAssetId: id ?? undefined })} />
          </label>
        </>
      )}
    </details>
  );
}

export function MenuItemsEditor({ items, onChange, front, snap }: { items: MenuItem[]; onChange: (items: MenuItem[]) => void; front: FrontEnd; snap: SetupSnapshot }) {
  const set = (i: number, patch: Partial<MenuItem>) => onChange(items.map((x, j) => (j === i ? { ...x, ...patch } : x)));
  const move = (i: number, by: number) => {
    const j = i + by;
    if (j < 0 || j >= items.length) return;
    const next = [...items];
    [next[i], next[j]] = [next[j], next[i]];
    onChange(next);
  };
  return (
    <div className="stack" role="group" aria-label="Menu items">
      <ol className="plain-list stack">
        {items.map((it, i) => (
          <li key={i} className="panel stack front-menu-item">
            <label>
              Label
              <input aria-label={`Item ${i + 1} label`} maxLength={60} value={it.label} onChange={(e) => set(i, { label: e.target.value })} />
            </label>
            <ActionEditor label={`Item ${i + 1} does`} value={it.action} onChange={(action) => set(i, { action })} front={front} snap={snap} />
            <div className="row">
              <button type="button" className="small" onClick={() => move(i, -1)} disabled={i === 0} aria-label={`Move item ${i + 1} up`}>
                ↑
              </button>
              <button type="button" className="small" onClick={() => move(i, 1)} disabled={i === items.length - 1} aria-label={`Move item ${i + 1} down`}>
                ↓
              </button>
              <button type="button" className="small danger" onClick={() => onChange(items.filter((_, j) => j !== i))} aria-label={`Remove item ${i + 1}`}>
                Remove
              </button>
            </div>
          </li>
        ))}
      </ol>
      <button type="button" disabled={items.length >= 20} onClick={() => onChange([...items, { label: "New item", action: { type: "decks" } }])}>
        Add an item
      </button>
    </div>
  );
}

/** `named`: the style font used instead, if any. */
export function FontSelect({ label, value, named, assets, onChange }: { label: string; value: string | undefined; named?: string; assets: Asset[]; onChange: (id: string | undefined, named: string | undefined) => void }) {
  const styleFonts = useGameStyle()?.fonts ?? [];
  const style = styleFonts.find((f) => f.id === named);
  const fonts = assets.filter((a) => a.kind === "fonts");
  return (
    <label>
      {label}
      <select
        aria-label={label}
        value={style ? `style:${style.id}` : (value ?? "")}
        onChange={(e) => {
          const s = styleFonts.find((f) => `style:${f.id}` === e.target.value);
          if (s) onChange(s.assetId, s.id);
          else onChange(e.target.value || undefined, undefined);
        }}
      >
        <StyleFontOptions fonts={styleFonts} />
        <option value="">{fonts.length ? "None" : "None (import a font under Assets)"}</option>
        {fonts.map((a) => (
          <option key={a.id} value={a.id}>
            {a.originalFilename}
          </option>
        ))}
      </select>
    </label>
  );
}

export function CardPicker({ value, cards, onChange, max = 20 }: { value: string[]; cards: Card[]; onChange: (ids: string[]) => void; max?: number }) {
  const [q, setQ] = useState("");
  const shown = cards.filter((c) => !c.deletedAt && c.name.toLowerCase().includes(q.trim().toLowerCase())).slice(0, 200);
  return (
    <div className="stack" role="group" aria-label="Cards shown">
      <input aria-label="Find cards" placeholder="Find cards" value={q} onChange={(e) => setQ(e.target.value)} />
      <ul className="plain-list front-card-picker">
        {shown.map((c) => {
          const on = value.includes(c.id);
          return (
            <li key={c.id}>
              <label className="check">
                <input type="checkbox" checked={on} disabled={!on && value.length >= max} onChange={(e) => onChange(e.target.checked ? [...value, c.id] : value.filter((x) => x !== c.id))} />
                {c.name}
              </label>
            </li>
          );
        })}
      </ul>
      <span className="small muted">
        {value.length} of at most {max} chosen
      </span>
    </div>
  );
}
