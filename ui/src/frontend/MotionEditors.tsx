// The Front End tab's editors for movement: screen changes, moving
// backgrounds, how blocks appear and keep moving, sprite sheets and copies.
import type { Asset, Block, ButtonStyle } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { NumberField } from "../routes/TableDesigner";
import { ColorInput } from "../setup/controls";
import { SCENERY_COLORS, anchorOf } from "./motion";
import type { Anchor, Backdrop, BackdropMotion, BlockMotion, EnterKind, HoverMotion, LoopKind, ParticleKind, Particles, PressMotion, Scatter, SceneryKind, SpriteSheet, Transition, TransitionKind } from "./motionTypes";

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const col = (v: string) => v || undefined;
/** The object without the keys that hold nothing. */
function clean<T extends object>(o: T): T {
  const out = { ...o };
  for (const k of Object.keys(out) as (keyof T)[]) if (out[k] === undefined) delete out[k];
  return out;
}

function Choice<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: Record<T, string>; onChange: (v: T) => void }) {
  return (
    <label>
      {label}
      <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value as T)}>
        {(Object.keys(options) as T[]).map((k) => (
          <option key={k} value={k}>
            {options[k]}
          </option>
        ))}
      </select>
    </label>
  );
}

const TRANSITIONS: Record<TransitionKind, string> = { none: "At once", fade: "Fade", slide: "Slide in from the side", slideUp: "Slide up", zoom: "Zoom", wipe: "Wipe across" };

/** `inherit`: what a screen without its own way uses; missing: this is the front end's way. */
export function TransitionEditor({ value, onChange, inherit }: { value: Transition | undefined; onChange: (t: Transition | undefined) => void; inherit?: string }) {
  const label = inherit ? "This screen opens" : "Screens change";
  return (
    <div className="row wrap" role="group" aria-label={label}>
      <label>
        {label}
        <select
          aria-label={label}
          value={value?.kind ?? (inherit ? "" : "none")}
          onChange={(e) => {
            const kind = e.target.value as TransitionKind | "";
            onChange(kind === "" || (!inherit && kind === "none") ? undefined : { kind, ms: value?.ms ?? 350 });
          }}
        >
          {inherit && <option value="">{inherit}</option>}
          {(Object.keys(TRANSITIONS) as TransitionKind[]).map((k) => (
            <option key={k} value={k}>
              {TRANSITIONS[k]}
            </option>
          ))}
        </select>
      </label>
      {value && value.kind !== "none" && <NumberField label="Milliseconds" value={value.ms} step={50} min={50} max={3000} onChange={(ms) => onChange({ ...value, ms: Math.round(clamp(ms, 50, 3000)) })} />}
    </div>
  );
}

const BACK: Record<BackdropMotion, string> = { none: "Stands still", zoom: "Slowly closer and back", pan: "Slowly side to side", rise: "Slowly up and down", scrollLeft: "Runs by to the left", scrollRight: "Runs by to the right" };
const PARTICLES: Record<ParticleKind, string> = { snow: "Snow", rain: "Rain", embers: "Embers", leaves: "Falling leaves", petals: "Petals", fireflies: "Fireflies", bubbles: "Bubbles", stars: "Twinkling stars" };

/** Movement behind the blocks. `own`: for one screen, which can also use the theme's. */
export function BackdropEditor({ value, onChange, images, own, hasPicture }: { value: Backdrop | undefined; onChange: (b: Backdrop | undefined) => void; images: Asset[]; own?: boolean; hasPicture: boolean }) {
  const b = value ?? { seconds: 40 };
  const set = (patch: Partial<Backdrop>) => {
    const next = clean({ ...b, ...patch });
    if (next.motion === "none") delete next.motion;
    onChange(!next.motion && !next.particles && !own ? undefined : next);
  };
  const p = b.particles;
  const setP = (patch: Partial<Particles>) => {
    const next = clean({ ...(p ?? { kind: "snow" as const, count: 40 }), ...patch });
    if (next.size === 100) delete next.size;
    if (next.speed === 100) delete next.speed;
    set({ particles: next });
  };
  return (
    <div className="stack" role="group" aria-label="Background movement">
      {own && (
        <label className="check">
          <input type="checkbox" checked={!!value} onChange={(e) => onChange(e.target.checked ? { seconds: 40 } : undefined)} />
          This screen has its own background movement
        </label>
      )}
      {(!own || value) && (
        <>
          <div className="row wrap">
            <Choice label="Background picture" value={b.motion ?? "none"} options={BACK} onChange={(motion) => set({ motion })} />
            {b.motion && <NumberField label="Seconds for one round" value={b.seconds} min={2} max={300} onChange={(v) => set({ seconds: clamp(v, 2, 300) })} />}
          </div>
          {b.motion && !hasPicture && <p className="small muted">Choose a background picture to see it move.</p>}
          <div className="row wrap">
            <label>
              In the air
              <select aria-label="In the air" value={p?.kind ?? ""} onChange={(e) => (e.target.value ? setP({ kind: e.target.value as ParticleKind }) : set({ particles: undefined }))}>
                <option value="">Nothing</option>
                {(Object.keys(PARTICLES) as ParticleKind[]).map((k) => (
                  <option key={k} value={k}>
                    {PARTICLES[k]}
                  </option>
                ))}
              </select>
            </label>
            {p && (
              <>
                <NumberField label="How many" value={p.count} min={1} max={200} onChange={(v) => setP({ count: Math.round(clamp(v, 1, 200)) })} />
                <NumberField label="Size %" value={p.size ?? 100} step={10} min={10} max={500} onChange={(v) => setP({ size: Math.round(clamp(v, 10, 500)) })} />
                <NumberField label="Speed %" value={p.speed ?? 100} step={10} min={10} max={500} onChange={(v) => setP({ speed: Math.round(clamp(v, 10, 500)) })} />
              </>
            )}
          </div>
          {p && (
            <div className="row wrap">
              <ColorInput label="Color in the air" value={p.color ?? ""} onChange={(v) => setP({ color: col(v) })} />
              <label>
                Picture for each one
                <ImageSelect label="Particle picture" kind="other" value={p.assetId ?? null} images={images} emptyLabel="None (Homebrew draws them)" onChange={(id) => setP({ assetId: id ?? undefined })} />
              </label>
            </div>
          )}
        </>
      )}
    </div>
  );
}

const ENTER: Record<EnterKind, string> = { none: "At once", fade: "Fades in", fromLeft: "From the left", fromRight: "From the right", fromTop: "From above", fromBottom: "From below", zoom: "Zooms in", pop: "Pops up", flip: "Flips open" };
const LOOP: Record<LoopKind, string> = { none: "Stands still", sway: "Sways, like grass in the wind", float: "Floats up and down", drift: "Drifts side to side", pulse: "Breathes in and out", spin: "Turns round", flicker: "Flickers", shake: "Shakes now and then" };
const ANCHORS: Record<Anchor, string> = { center: "Its middle", top: "Its top", bottom: "Its bottom", left: "Its left side", right: "Its right side" };

export function BlockMotionEditor({ value, onChange }: { value: BlockMotion | undefined; onChange: (m: BlockMotion | undefined) => void }) {
  const m = value ?? {};
  const set = (patch: Partial<BlockMotion>) => {
    const next = clean({ ...m, ...patch });
    if (!next.enter || next.enter === "none") {
      delete next.enter;
      delete next.enterDelay;
      delete next.enterMs;
    }
    if (!next.loop || next.loop === "none") {
      delete next.loop;
      delete next.loopSeconds;
      delete next.loopAmount;
      delete next.anchor;
    }
    onChange(Object.keys(next).length ? next : undefined);
  };
  const turns = m.loop && m.loop !== "none" && ["sway", "pulse", "spin"].includes(m.loop);
  return (
    <div className="stack" role="group" aria-label="Movement">
      <h3>Movement</h3>
      <Choice label="Appears" value={m.enter ?? "none"} options={ENTER} onChange={(enter) => set({ enter })} />
      {m.enter && (
        <div className="row wrap">
          <NumberField label="Waits (milliseconds)" value={m.enterDelay ?? 0} step={100} min={0} max={20000} onChange={(v) => set({ enterDelay: Math.round(clamp(v, 0, 20000)) || undefined })} />
          <NumberField label="Takes (milliseconds)" value={m.enterMs ?? 500} step={50} min={50} max={10000} onChange={(v) => set({ enterMs: Math.round(clamp(v, 50, 10000)) })} />
        </div>
      )}
      <Choice label="Then" value={m.loop ?? "none"} options={LOOP} onChange={(loop) => set({ loop })} />
      {m.loop && (
        <div className="row wrap">
          <NumberField label="Seconds for one round" value={m.loopSeconds ?? 4} step={0.5} min={0.1} max={120} onChange={(v) => set({ loopSeconds: clamp(v, 0.1, 120) })} />
          {m.loop !== "spin" && <NumberField label="How far %" value={m.loopAmount ?? 100} step={10} min={1} max={1000} onChange={(v) => set({ loopAmount: Math.round(clamp(v, 1, 1000)) })} />}
          {turns && <Choice label="Moves around" value={anchorOf(m)} options={ANCHORS} onChange={(anchor) => set({ anchor })} />}
        </div>
      )}
    </div>
  );
}

type ImageBlock = Extract<Block, { kind: "image" }>;

/** Sprite sheets and copies, for an image block. */
export function ImageMotionEditor({ block: b, onChange }: { block: ImageBlock; onChange: (patch: Partial<ImageBlock>) => void }) {
  const s = b.sheet;
  const c = b.scatter;
  const setS = (patch: Partial<SpriteSheet>) => {
    const next = clean({ ...s!, ...patch });
    if (next.frames !== undefined && next.frames >= next.columns * next.rows) delete next.frames;
    onChange({ sheet: next });
  };
  const setC = (patch: Partial<Scatter>) => {
    const next = { ...c!, ...patch };
    if (!next.anywhere) delete next.anywhere;
    if (!next.mirror) delete next.mirror;
    onChange({ scatter: next });
  };
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={!!s} onChange={(e) => onChange({ sheet: e.target.checked ? { columns: 4, rows: 1, fps: 12 } : undefined })} />
        The picture is a sprite sheet (frames of an animation in a grid)
      </label>
      {s && (
        <div className="row wrap" role="group" aria-label="Sprite sheet">
          <NumberField label="Columns" value={s.columns} min={1} max={32} onChange={(v) => setS({ columns: Math.round(clamp(v, 1, 32)) })} />
          <NumberField label="Rows" value={s.rows} min={1} max={32} onChange={(v) => setS({ rows: Math.round(clamp(v, 1, 32)) })} />
          <NumberField label="Frames used" value={s.frames ?? s.columns * s.rows} min={1} max={s.columns * s.rows} onChange={(v) => setS({ frames: Math.round(clamp(v, 1, s.columns * s.rows)) })} />
          <NumberField label="Frames a second" value={s.fps} min={0.5} max={60} onChange={(v) => setS({ fps: clamp(v, 0.5, 60) })} />
        </div>
      )}
      <label className="check">
        <input type="checkbox" checked={!!c} onChange={(e) => onChange({ scatter: e.target.checked ? { count: 20, width: 12, vary: 30 } : undefined })} />
        Draw many copies (a field of grass, a flock of birds)
      </label>
      {c && (
        <div className="stack" role="group" aria-label="Copies">
          <div className="row wrap">
            <NumberField label="Copies" value={c.count} min={2} max={100} onChange={(v) => setC({ count: Math.round(clamp(v, 2, 100)) })} />
            <NumberField label="Width of one (% of the box)" value={c.width} min={1} max={100} onChange={(v) => setC({ width: clamp(v, 1, 100) })} />
            <NumberField label="Sizes differ by %" value={c.vary} step={5} min={0} max={90} onChange={(v) => setC({ vary: Math.round(clamp(v, 0, 90)) })} />
          </div>
          <label className="check">
            <input type="checkbox" checked={!!c.anywhere} onChange={(e) => setC({ anywhere: e.target.checked })} />
            Spread over the whole box, not only along its bottom
          </label>
          <label className="check">
            <input type="checkbox" checked={!!c.mirror} onChange={(e) => setC({ mirror: e.target.checked })} />
            Turn some of them around
          </label>
          <p className="small muted">Choose a movement below and each copy moves at its own moment.</p>
        </div>
      )}
    </>
  );
}

type SceneryBlock = Extract<Block, { kind: "scenery" }>;
const SCENES: Record<SceneryKind, string> = { grass: "Swaying grass", trees: "Trees in the wind", clouds: "Passing clouds", water: "Waves", fire: "Flames", fog: "Fog" };

export function SceneryEditor({ block: b, onChange }: { block: SceneryBlock; onChange: (patch: Partial<SceneryBlock>) => void }) {
  return (
    <>
      <p className="small muted">Animated scenery drawn by Homebrew: no picture needed.</p>
      <Choice label="Scenery" value={b.scene} options={SCENES} onChange={(scene) => onChange({ scene, color: undefined, color2: undefined })} />
      <div className="row wrap">
        <ColorInput label="Scenery color" value={b.color ?? SCENERY_COLORS[b.scene][0]} onChange={(v) => onChange({ color: col(v) })} />
        <ColorInput label="Second color" value={b.color2 ?? SCENERY_COLORS[b.scene][1]} onChange={(v) => onChange({ color2: col(v) })} />
      </div>
      <div className="row wrap">
        <NumberField label="How much %" value={b.amount ?? 100} step={10} min={10} max={300} onChange={(v) => onChange({ amount: Math.round(clamp(v, 10, 300)) })} />
        <NumberField label="Speed %" value={b.speed ?? 100} step={10} min={10} max={300} onChange={(v) => onChange({ speed: Math.round(clamp(v, 10, 300)) })} />
      </div>
    </>
  );
}

const HOVER: Record<HoverMotion, string> = { none: "Changes color only", grow: "Grows", lift: "Lifts up", glow: "Glows", wiggle: "Wiggles", pulse: "Pulses", shine: "A shine runs over it" };
const PRESS: Record<PressMotion, string> = { none: "Moves down a little", shrink: "Shrinks", sink: "Sinks in", bounce: "Bounces", flash: "Flashes" };

export function ButtonMotionEditor({ value: s, onChange, theme }: { value: ButtonStyle; onChange: (patch: Partial<ButtonStyle>) => void; /** This is the theme's own button look. */ theme: boolean }) {
  const pick = <T extends string>(label: string, value: T | undefined, options: Record<T, string>, set: (v: T | undefined) => void) => (
    <label>
      {label}
      <select aria-label={label} value={value ?? (theme ? "none" : "")} onChange={(e) => set(!e.target.value || (theme && e.target.value === "none") ? undefined : (e.target.value as T))}>
        {!theme && <option value="">As the theme says</option>}
        {(Object.keys(options) as T[]).map((k) => (
          <option key={k} value={k}>
            {options[k]}
          </option>
        ))}
      </select>
    </label>
  );
  return (
    <div className="row wrap">
      {pick("When pointed at", s.hoverMotion, HOVER, (hoverMotion) => onChange({ hoverMotion }))}
      {pick("When pressed", s.pressMotion, PRESS, (pressMotion) => onChange({ pressMotion }))}
    </div>
  );
}
