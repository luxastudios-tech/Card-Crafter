// Artist, source and license of the project's files, set for one or many at
// a time. The Credits page of the game and the "Artist" layer of a template
// read them.
import { useMemo, useState } from "react";
import { assetUrl, errorMessage } from "../api/client";
import { looksApi } from "../api/looks";
import type { Asset, AssetCredit } from "../api/types";
import { Modal, Notice } from "./ui";

/** "Ana Reyes · CC BY 4.0", or "" without a credit. */
export const creditLine = (c: AssetCredit | undefined) => [c?.artist, c?.license].filter(Boolean).join(" · ");

/** The value every picked file shares, or null when they differ. */
function shared(list: Asset[], key: keyof AssetCredit): string | null {
  const first = list[0]?.credit?.[key] ?? "";
  return list.every((a) => (a.credit?.[key] ?? "") === first) ? first : null;
}

const PARTS: { key: keyof AssetCredit; label: string; max: number; placeholder: string }[] = [
  { key: "artist", label: "Artist", max: 100, placeholder: "e.g. Ana Reyes" },
  { key: "source", label: "Source", max: 500, placeholder: "e.g. a web address, or Commissioned" },
  { key: "license", label: "License", max: 200, placeholder: "e.g. CC BY 4.0" },
];

export function CreditsDialog({ assets, readOnly, onClose, onChanged }: { assets: Asset[]; readOnly: boolean; onClose: () => void; onChanged: () => Promise<void> }) {
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [filter, setFilter] = useState<"all" | "missing">("all");
  const [search, setSearch] = useState("");
  /** Typed values; a part left alone keeps each file's own value. */
  const [edit, setEdit] = useState<Partial<AssetCredit>>({});
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);

  const missing = assets.filter((a) => !a.credit?.artist).length;
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return assets.filter(
      (a) =>
        (filter === "all" || !a.credit?.artist) &&
        (!q || [a.originalFilename, a.relativePath, a.credit?.artist, a.credit?.source, a.credit?.license].some((x) => x?.toLowerCase().includes(q))),
    );
  }, [assets, filter, search]);
  const list = assets.filter((a) => picked.has(a.id));
  const artists = [...new Set(assets.map((a) => a.credit?.artist).filter((x): x is string => !!x))].sort((a, b) => a.localeCompare(b));

  const pick = (ids: string[], on: boolean) => {
    setPicked((cur) => {
      const next = new Set(cur);
      for (const id of ids) if (on) next.add(id);
        else next.delete(id);
      return next;
    });
    setEdit({});
    setStatus(null);
  };
  const allShown = shown.length > 0 && shown.every((a) => picked.has(a.id));

  async function apply() {
    setBusy(true);
    setStatus(null);
    try {
      // Files whose finished credit is the same are written together.
      const groups = new Map<string, { credit: AssetCredit; ids: string[] }>();
      for (const a of list) {
        const credit: AssetCredit = { ...a.credit, ...edit };
        const key = JSON.stringify(PARTS.map((p) => credit[p.key] ?? ""));
        const g = groups.get(key) ?? { credit, ids: [] };
        g.ids.push(a.id);
        groups.set(key, g);
      }
      for (const g of groups.values()) await looksApi.setAssetCredit(g.ids, g.credit);
      await onChanged();
      setStatus({ kind: "success", text: `Credit saved for ${list.length} file${list.length === 1 ? "" : "s"}.` });
      setPicked(new Set());
      setEdit({});
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal title="Artist credits" onClose={() => !busy && onClose()}>
      <div className="credits-dialog stack">
        <p className="muted small">
          Tick files, then fill in who made them. A template can print the artist (Add, Card field, &quot;Artist of the picture&quot;, or {"{artist}"} in any text), and published games get a Credits page.
        </p>
        <div className="row wrap">
          <input type="search" aria-label="Search files" placeholder="Search files" value={search} onChange={(e) => setSearch(e.target.value)} />
          <select aria-label="Show files" value={filter} onChange={(e) => setFilter(e.target.value as "all")}>
            <option value="all">All files ({assets.length})</option>
            <option value="missing">Without an artist ({missing})</option>
          </select>
          {!readOnly && (
            <label className="check">
              <input type="checkbox" checked={allShown} disabled={!shown.length} onChange={(e) => pick(shown.map((a) => a.id), e.target.checked)} />
              All shown ({shown.length})
            </label>
          )}
        </div>
        <ul className="credits-list" aria-label="Files">
          {shown.map((a) => (
            <li key={a.id}>
              <label>
                {!readOnly && <input type="checkbox" checked={picked.has(a.id)} onChange={(e) => pick([a.id], e.target.checked)} />}
                <span className="credits-thumb">{a.mime.startsWith("image/") ? <img src={assetUrl(a.id)} alt="" loading="lazy" /> : <small className="muted">{a.mime.split("/")[0]}</small>}</span>
                <span className="grow">
                  {a.relativePath.split("/").pop()}
                  <small className="muted">{creditLine(a.credit) || a.credit?.source || "No credit"}</small>
                </span>
              </label>
            </li>
          ))}
          {shown.length === 0 && <li className="muted">No files match.</li>}
        </ul>
        {!readOnly && (
          <fieldset disabled={!list.length || busy}>
            <legend>{list.length ? `Credit for ${list.length} file${list.length === 1 ? "" : "s"}` : "Tick files to credit them"}</legend>
            <div className="credits-form">
              {PARTS.map((p) => {
                const same = shared(list, p.key);
                return (
                  <label key={p.key}>
                    {p.label}
                    <input
                      aria-label={p.label}
                      list={p.key === "artist" ? "known-artists" : undefined}
                      maxLength={p.max}
                      value={edit[p.key] ?? same ?? ""}
                      placeholder={list.length && same === null ? "Different values, kept unless you type" : p.placeholder}
                      onChange={(e) => setEdit({ ...edit, [p.key]: e.target.value })}
                    />
                  </label>
                );
              })}
            </div>
            <datalist id="known-artists">
              {artists.map((a) => (
                <option key={a} value={a} />
              ))}
            </datalist>
          </fieldset>
        )}
        {status && <Notice kind={status.kind}>{status.text}</Notice>}
      </div>
      <div className="modal-actions">
        <button onClick={onClose} disabled={busy}>
          Close
        </button>
        {!readOnly && (
          <button className="primary" disabled={!list.length || !Object.keys(edit).length || busy} onClick={() => void apply()}>
            Save credit
          </button>
        )}
      </div>
    </Modal>
  );
}
