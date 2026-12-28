// The Loading screen tab of the Front End page: what players see while the
// game connects, and how it looks. Everything left alone follows the theme.
import type { Asset, Card, FrontEnd, LoadingLook, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { SCENES } from "../hub/scenes";
import { ColorInput } from "../setup/controls";
import { col } from "./controls";
import { LoadingScreen, lookOf } from "./LoadingScreen";
import { BackdropEditor } from "./MotionEditors";

const TIPS = 30;

/** Saved without what is not set. */
export function tidyLoading(l: LoadingLook): LoadingLook | undefined {
  const out = Object.fromEntries(Object.entries(l).filter(([, v]) => v !== undefined && v !== "" && !(Array.isArray(v) && !v.length)));
  if (!out.backgroundAssetId) delete out.backgroundFit;
  return Object.keys(out).length ? (out as LoadingLook) : undefined;
}

export function LoadingDesigner({ front, snap, cards, gameName, images, onChange }: { front: FrontEnd; snap: SetupSnapshot; cards: Card[]; gameName: string; images: Asset[]; onChange: (f: FrontEnd) => void }) {
  const l = front.loading ?? {};
  const set = (patch: Partial<LoadingLook>) => onChange({ ...front, loading: tidyLoading({ ...l, ...patch }) });
  const tips = (l.tips ?? []).join("\n");
  return (
    <div className="grid-2">
      <section className="panel stack" aria-label="Loading screen">
        <h3>Loading screen</h3>
        <p className="small muted">Players see this while the game connects to your web address (Live updates). It follows your theme; change only what should differ.</p>
        <label>
          Text
          <input aria-label="Loading text" maxLength={80} placeholder="Connecting to server…" value={l.text ?? ""} onChange={(e) => set({ text: e.target.value })} />
        </label>
        <p className="small">Background</p>
        <div className="popups-scenes" role="group" aria-label="Loading background">
          {SCENES.map((s) => (
            <button key={s.id} type="button" aria-label={s.name} title={s.name} aria-pressed={!l.backgroundAssetId && l.scene === s.id} style={{ backgroundImage: `url("${s.url}")` }} onClick={() => set({ scene: l.scene === s.id ? undefined : s.id, backgroundAssetId: undefined })} />
          ))}
        </div>
        <label>
          Your own background
          <ImageSelect label="Loading background picture" kind="backgrounds" value={l.backgroundAssetId ?? null} images={images} emptyLabel="As the theme says" onChange={(id) => set({ backgroundAssetId: id ?? undefined, scene: undefined })} />
        </label>
        {l.backgroundAssetId && (
          <label>
            Fit
            <select aria-label="Loading background fit" value={l.backgroundFit ?? "cover"} onChange={(e) => set({ backgroundFit: e.target.value === "cover" ? undefined : (e.target.value as "tile") })}>
              <option value="cover">Fill the window</option>
              <option value="contain">Show the whole image</option>
              <option value="tile">Repeat</option>
            </select>
          </label>
        )}
        <label>
          Logo
          <ImageSelect label="Loading logo" kind="artwork" value={l.logoAssetId ?? null} images={images} emptyLabel="As the theme says" onChange={(id) => set({ logoAssetId: id ?? undefined })} />
        </label>
        <div className="row wrap">
          <ColorInput label="Background color" value={l.backgroundColor ?? ""} onChange={(v) => set({ backgroundColor: col(v) })} />
          <ColorInput label="Text color" value={l.textColor ?? ""} onChange={(v) => set({ textColor: col(v) })} />
          <ColorInput label="Highlight color" value={l.accentColor ?? ""} onChange={(v) => set({ accentColor: col(v) })} />
        </div>
        <div className="row wrap">
          <label>
            What moves
            <select aria-label="What moves" value={l.sign ?? "bar"} onChange={(e) => set({ sign: e.target.value === "bar" ? undefined : (e.target.value as "ring") })}>
              <option value="bar">A bar</option>
              <option value="ring">A turning ring</option>
              <option value="dots">Three dots</option>
              <option value="none">Nothing</option>
            </select>
          </label>
          <label>
            Where it stands
            <select aria-label="Where it stands" value={l.place ?? "center"} onChange={(e) => set({ place: e.target.value === "center" ? undefined : "bottom" })}>
              <option value="center">In the middle</option>
              <option value="bottom">At the bottom</option>
            </select>
          </label>
        </div>
        <label>
          Tips (one per line, they take turns)
          <textarea
            aria-label="Tips"
            rows={4}
            key={tips}
            defaultValue={tips}
            placeholder="Flying units can only be blocked by other flyers."
            onBlur={(e) => {
              const next = e.target.value.split("\n").map((t) => t.trim().slice(0, 200)).filter(Boolean).slice(0, TIPS);
              if (next.join("\n") !== tips) set({ tips: next });
            }}
          />
        </label>
        <BackdropEditor own value={l.backdrop} images={images} hasPicture={!!(l.backgroundAssetId || l.scene || front.theme?.backgroundAssetId || front.hub?.enabled)} onChange={(backdrop) => set({ backdrop })} />
        {front.loading && (
          <div>
            <button type="button" onClick={() => onChange({ ...front, loading: undefined })}>
              Follow the theme again
            </button>
          </div>
        )}
      </section>
      <section className="panel stack" aria-label="Loading screen preview">
        <h3>Preview</h3>
        <LoadingScreen look={lookOf(snap, cards, null, front)} gameName={gameName} connecting framed>
          <span className="loading-skip" aria-hidden>
            Play without connecting
          </span>
        </LoadingScreen>
        <p className="small muted">Without a logo, players also see the cover you publish with.</p>
      </section>
    </div>
  );
}
