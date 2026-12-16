// A dropdown for choosing a sound asset, with "Upload sound…" first and a
// button that plays the chosen sound. Uploads go into the project's
// "sounds" assets, like Game files > Assets.
import { useState } from "react";
import { api } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Asset } from "../api/types";
import { previewCue } from "../audio/player";
import { notifyAssetsChanged } from "./ImageSelect";

export const SOUND_EXTENSIONS = ["mp3", "ogg", "wav", "flac"];
const UPLOAD = "__upload__";

/** Sound assets of the project: the "sounds" kind, or any audio file. */
export const soundAssets = (assets: Asset[]) => assets.filter((a) => a.kind === "sounds" || a.mime.startsWith("audio/"));

/** Ask for one sound file, import it as a project asset, and return its id (null if cancelled). */
export async function uploadSoundAsset(title = "Upload sound"): Promise<string | null> {
  const files = await dialogs.pickFiles(title, SOUND_EXTENSIONS);
  if (!files.length) return null;
  const [r] = await api.importAssets(files.slice(0, 1), "sounds", "rename", false);
  if (r.error) throw new Error(r.error.message);
  const id = r.outcome?.status === "imported" ? r.outcome.asset.id : r.outcome?.status === "duplicate" ? r.outcome.existing.id : null;
  await notifyAssetsChanged();
  return id;
}

export function SoundSelect({
  label,
  value,
  sounds,
  onChange,
  volume,
  disabled,
  emptyLabel = "No sound",
}: {
  label: string;
  value: string | null;
  sounds: Asset[];
  onChange: (id: string | null) => void;
  /** Volume the preview plays at (0 to 100). */
  volume?: number;
  disabled?: boolean;
  emptyLabel?: string;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function upload() {
    setError(null);
    setBusy(true);
    try {
      const id = await uploadSoundAsset();
      if (id) onChange(id);
    } catch (e) {
      setError(e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <span className="sound-select">
      <select aria-label={label} value={value ?? ""} disabled={disabled || busy} onChange={(e) => (e.target.value === UPLOAD ? void upload() : onChange(e.target.value || null))}>
        <option value={UPLOAD}>Upload sound…</option>
        <option value="">{emptyLabel}</option>
        {sounds.map((a) => (
          <option key={a.id} value={a.id}>
            {a.originalFilename}
          </option>
        ))}
        {value && !sounds.some((a) => a.id === value) && <option value={value}>(missing sound)</option>}
      </select>
      <button type="button" className="icon" aria-label={`Play ${label}`} title="Play" disabled={!value} onClick={() => value && previewCue({ assetId: value, volume })}>
        ▶
      </button>
      {error && <small className="error-text">{error}</small>}
    </span>
  );
}
