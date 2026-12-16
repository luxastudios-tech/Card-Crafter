// A dropdown for choosing an image asset, with "Upload image…" as its first option.
// Uploads go through the project's asset manager (same as Game files > Assets), so an
// uploaded picture is stored in the project and shows up in the asset list too.
import { useEffect, useRef, useState } from "react";
import { api } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Asset, AssetKind } from "../api/types";

export const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "svg"];
const UPLOAD = "__upload__";

type Listener = () => Promise<void> | void;
const listeners = new Set<Listener>();

/** Re-load assets in this page whenever an image is uploaded from any picker. */
export function useAssetsRefresh(setAssets: (a: Asset[]) => void) {
  const ref = useRef(setAssets);
  ref.current = setAssets;
  useEffect(() => {
    const l: Listener = async () => ref.current(await api.listAssets());
    listeners.add(l);
    return () => {
      listeners.delete(l);
    };
  }, []);
}

/** Tell every page showing assets that the list changed (after an upload). */
export async function notifyAssetsChanged(): Promise<void> {
  await Promise.all([...listeners].map((l) => l()));
}

/** Ask for one image file, import it as a project asset, and return its id (null if cancelled). */
export async function uploadImageAsset(kind: AssetKind, title = "Upload image"): Promise<string | null> {
  const files = await dialogs.pickFiles(title, IMAGE_EXTENSIONS);
  if (!files.length) return null;
  const [r] = await api.importAssets(files.slice(0, 1), kind, "rename", false);
  if (r.error) throw new Error(r.error.message);
  const id = r.outcome?.status === "imported" ? r.outcome.asset.id : r.outcome?.status === "duplicate" ? r.outcome.existing.id : null;
  await notifyAssetsChanged();
  return id;
}

export function ImageSelect({
  label,
  value,
  images,
  onChange,
  kind,
  emptyLabel = "None",
  disabled,
  showMissing = true,
  optionLabel = (a) => a.originalFilename,
}: {
  label: string;
  value: string | null;
  images: Asset[];
  onChange: (id: string | null) => void;
  /** Asset folder an upload goes into. */
  kind: AssetKind;
  emptyLabel?: string;
  disabled?: boolean;
  showMissing?: boolean;
  optionLabel?: (a: Asset) => string;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function upload() {
    setError(null);
    setBusy(true);
    try {
      const id = await uploadImageAsset(kind);
      if (id) onChange(id);
    } catch (e) {
      setError(e instanceof Error ? e.message : String((e as { message?: string })?.message ?? e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <select
        aria-label={label}
        value={value ?? ""}
        disabled={disabled || busy}
        onChange={(e) => (e.target.value === UPLOAD ? void upload() : onChange(e.target.value || null))}
      >
        <option value={UPLOAD}>Upload image…</option>
        <option value="">{emptyLabel}</option>
        {images.map((a) => (
          <option key={a.id} value={a.id}>
            {optionLabel(a)}
          </option>
        ))}
        {showMissing && value && !images.some((a) => a.id === value) && <option value={value}>(missing asset)</option>}
      </select>
      {error && <small className="error-text">{error}</small>}
    </>
  );
}
