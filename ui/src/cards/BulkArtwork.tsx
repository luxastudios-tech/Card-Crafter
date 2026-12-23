// "Import artwork": pick a folder of pictures, see which card each one goes
// to, correct what is wrong, then apply them all at once (with Undo).
import { useEffect, useMemo, useRef, useState } from "react";
import { api, assetUrl, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import { looksApi, type ArtFile, type ArtFolder, type ArtReport } from "../api/looks";
import type { Card, SetupSnapshot } from "../api/types";
import { IMAGE_EXTENSIONS, notifyAssetsChanged } from "../components/ImageSelect";
import { Modal, Notice } from "../components/ui";
import { artPlaces, matchArt, type ArtMatch, type ArtPlace } from "./artMatch";

const PAGE = 60;
const HOW: Record<string, string> = { exact: "Same name", likely: "Name without extras", similar: "Similar name, please check", picked: "You picked it" };

/** Previews are read one after another, so a folder of large pictures does not fill the memory. */
let queue: Promise<unknown> = Promise.resolve();

/** A small copy of a picture file, read when it is first seen. */
function Thumb({ file }: { file: ArtFile }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let off = false;
    const load = () => {
      queue = queue.then(async () => {
        if (off) return;
        try {
          const small = await shrink(await looksApi.previewArtwork(file.path));
          if (!off) setSrc(small);
        } catch {
          if (!off) setFailed(true);
        }
      });
    };
    const el = ref.current;
    if (!el || typeof IntersectionObserver === "undefined") {
      load();
      return () => {
        off = true;
      };
    }
    const seen = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        seen.disconnect();
        load();
      }
    });
    seen.observe(el);
    return () => {
      off = true;
      seen.disconnect();
    };
  }, [file.path]);
  return (
    <span className="credits-thumb" ref={ref}>
      {src ? <img src={src} alt="" /> : failed ? <small className="muted">No preview</small> : null}
    </span>
  );
}

async function shrink(url: string): Promise<string> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const w = img.naturalWidth || 88;
  const h = img.naturalHeight || 88;
  const scale = Math.min(1, 88 / Math.min(w, h));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(w * scale));
  canvas.height = Math.max(1, Math.round(h * scale));
  const g = canvas.getContext("2d");
  if (!g) return url;
  g.drawImage(img, 0, 0, canvas.width, canvas.height);
  return canvas.toDataURL("image/png");
}

type Show = "all" | "matched" | "check" | "none";

export function BulkArtworkModal({ snap, onClose, onDone }: { snap: SetupSnapshot; onClose: () => void; onDone: (report: ArtReport) => void }) {
  const [cards, setCards] = useState<Card[] | null>(null);
  const [found, setFound] = useState<ArtFolder | null>(null);
  const [matches, setMatches] = useState<ArtMatch[]>([]);
  const [field, setField] = useState("");
  const [keep, setKeep] = useState(false);
  const [show, setShow] = useState<Show>("all");
  const [page, setPage] = useState(0);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void api
      .listCards({})
      .then(setCards)
      .catch((e) => setError(errorMessage(e)));
  }, []);

  /** Picture fields beyond the first of any card type. */
  const extraFields = useMemo(() => {
    const out = new Map<string, string>();
    for (const t of snap.cardTypes) t.data.fields.filter((f) => f.kind === "image").forEach((f) => out.has(f.id) || out.set(f.id, f.label));
    return out.size > 1 ? [...out] : [];
  }, [snap]);
  const places = useMemo(() => artPlaces(cards ?? [], snap, field || undefined), [cards, snap, field]);
  const byLabel = useMemo(() => new Map(places.map((p) => [p.label.toLowerCase(), p])), [places]);

  const rematch = (files: ArtFile[], list: ArtPlace[]) => {
    setMatches(matchArt(files, list));
    setPage(0);
  };

  async function pick(folder: boolean) {
    setError(null);
    const picked = folder ? [await dialogs.pickFolder("Choose a folder of pictures")].filter((x): x is string => !!x) : await dialogs.pickFiles("Choose pictures", IMAGE_EXTENSIONS);
    if (!picked.length) return;
    setBusy("Looking for pictures…");
    try {
      const f = await looksApi.findArtwork(picked);
      setFound(f);
      rematch(f.files, places);
      setShow("all");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  const willUse = (m: ArtMatch) => m.use && !!m.place && !(keep && m.place.current.length > 0);
  const chosen = matches.filter(willUse);
  const count = {
    matched: matches.filter((m) => m.place && m.how !== "similar").length,
    check: matches.filter((m) => m.how === "similar").length,
    none: matches.filter((m) => !m.place).length,
  };
  const listed = matches.filter((m) => show === "all" || (show === "matched" ? m.place && m.how !== "similar" : show === "check" ? m.how === "similar" : !m.place));
  const pages = Math.max(1, Math.ceil(listed.length / PAGE));
  const cardsChanged = new Set(chosen.flatMap((m) => m.place!.targets.map((t) => t.cardId))).size;
  const replacing = chosen.filter((m) => m.place!.current.length > 0).length;

  const update = (file: ArtFile, patch: Partial<ArtMatch>) => {
    setMatches((list) => {
      const next = list.map((m) => (m.file.path === file.path ? { ...m, ...patch } : m));
      const mine = next.find((m) => m.file.path === file.path)!;
      // A card takes one picture: ticking this file unticks the others for it.
      return mine.use && mine.place ? next.map((m) => (m !== mine && m.place?.label === mine.place!.label ? { ...m, use: false } : m)) : next;
    });
  };

  async function apply() {
    setBusy(`Importing ${chosen.length} picture${chosen.length === 1 ? "" : "s"}…`);
    setError(null);
    try {
      const r = await looksApi.applyArtwork(chosen.map((m) => ({ path: m.file.path, targets: m.place!.targets })));
      await notifyAssetsChanged();
      onDone(r);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(null);
    }
  }

  return (
    <Modal title="Import artwork" onClose={() => !busy && onClose()}>
      <div className="bulk-art stack">
        {!found ? (
          <>
            <p>
              Pick a folder of pictures named after your cards, such as <code>Ember Scout.png</code>. Folders inside it are included. Add <code>(back)</code> for the back of a double-sided card. Nothing changes until you have seen the
              matches and applied them.
            </p>
            <div className="row">
              <button className="primary" disabled={!cards || !!busy} onClick={() => void pick(true)}>
                Choose folder…
              </button>
              <button disabled={!cards || !!busy} onClick={() => void pick(false)}>
                Choose files…
              </button>
            </div>
          </>
        ) : (
          <>
            <div className="row wrap">
              <label>
                Show
                <select value={show} onChange={(e) => (setShow(e.target.value as Show), setPage(0))}>
                  <option value="all">All pictures ({matches.length})</option>
                  <option value="matched">Matched ({count.matched})</option>
                  <option value="check">To check ({count.check})</option>
                  <option value="none">No match ({count.none})</option>
                </select>
              </label>
              {extraFields.length > 0 && (
                <label>
                  Picture field
                  <select
                    value={field}
                    onChange={(e) => {
                      setField(e.target.value);
                      rematch(found.files, artPlaces(cards ?? [], snap, e.target.value || undefined));
                    }}
                  >
                    <option value="">Each card type&apos;s first</option>
                    {extraFields.map(([id, label]) => (
                      <option key={id} value={id}>
                        {label} ({id})
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <label className="check">
                <input type="checkbox" checked={keep} onChange={(e) => setKeep(e.target.checked)} />
                Leave cards that already have a picture
              </label>
            </div>
            <datalist id="bulk-art-cards">
              {places.map((p) => (
                <option key={p.label} value={p.label} />
              ))}
            </datalist>
            <ul className="credits-list bulk-art-list" aria-label="Pictures">
              {listed.slice(page * PAGE, (page + 1) * PAGE).map((m) => (
                <Row key={m.file.path} m={m} kept={keep && !!m.place?.current.length} find={(s) => byLabel.get(s.trim().toLowerCase()) ?? null} onChange={(p) => update(m.file, p)} />
              ))}
              {listed.length === 0 && <li className="muted">{matches.length ? "None." : "No pictures were found there."}</li>}
            </ul>
            {pages > 1 && (
              <div className="row">
                <button disabled={page === 0} onClick={() => setPage(page - 1)}>
                  Previous
                </button>
                <span className="muted small">
                  Page {page + 1} of {pages}
                </span>
                <button disabled={page >= pages - 1} onClick={() => setPage(page + 1)}>
                  Next
                </button>
              </div>
            )}
            <p aria-label="Import summary">
              {chosen.length} picture{chosen.length === 1 ? "" : "s"} for {cardsChanged} card{cardsChanged === 1 ? "" : "s"}
              {replacing > 0 && `, ${replacing} replacing a picture (the old one stays in Assets)`}.
              {found.others > 0 && <span className="muted"> {found.others} other file{found.others === 1 ? " was" : "s were"} skipped.</span>}
            </p>
            {found.cutShort && <Notice kind="warning">Only the first {matches.length} pictures are listed. Import the rest from another folder.</Notice>}
          </>
        )}
        {busy && <p className="muted">{busy}</p>}
        {error && <Notice kind="error">{error}</Notice>}
      </div>
      <div className="modal-actions">
        {found && (
          <button disabled={!!busy} onClick={() => setFound(null)}>
            Choose again
          </button>
        )}
        <button disabled={!!busy} onClick={onClose}>
          Cancel
        </button>
        {found && (
          <button className="primary" disabled={!!busy || !chosen.length} onClick={() => void apply()}>
            Apply to {cardsChanged} card{cardsChanged === 1 ? "" : "s"}
          </button>
        )}
      </div>
    </Modal>
  );
}

function Row({ m, kept, find, onChange }: { m: ArtMatch; kept: boolean; find: (label: string) => ArtPlace | null; onChange: (p: Partial<ArtMatch>) => void }) {
  const [text, setText] = useState(m.place?.label ?? "");
  useEffect(() => setText(m.place?.label ?? ""), [m.place]);
  const typed = (s: string) => {
    setText(s);
    const place = find(s);
    if (place) onChange({ place, how: "picked", use: true });
    else if (!s.trim()) onChange({ place: null, how: null, use: false });
  };
  return (
    <li className="bulk-art-row">
      <input type="checkbox" aria-label={`Use ${m.file.fileName}`} checked={m.use && !kept} disabled={!m.place || kept} onChange={(e) => onChange({ use: e.target.checked, ...(e.target.checked && m.how === "similar" ? { how: "picked" } : {}) })} />
      <Thumb file={m.file} />
      <span className="bulk-art-file" title={m.file.path}>
        {m.file.fileName}
      </span>
      <span aria-hidden="true">→</span>
      <span className="stack tight grow">
        <input aria-label={`Card for ${m.file.fileName}`} list="bulk-art-cards" value={text} placeholder="Type a card name" onChange={(e) => typed(e.target.value)} onBlur={() => setText(m.place?.label ?? "")} />
        <small className={m.how === "similar" ? "warning-text" : "muted"}>
          {!m.place
            ? "No card with this name"
            : kept
              ? "Keeps its picture"
              : [HOW[m.how ?? "exact"], m.place.targets.length > 1 && `${m.place.targets.length} cards have this name`, m.place.current.length > 0 && "replaces its picture"].filter(Boolean).join(", ")}
        </small>
      </span>
      <span className="credits-thumb">{m.place?.current[0] && <img src={assetUrl(m.place.current[0])} alt="Its picture now" loading="lazy" />}</span>
    </li>
  );
}

/** What an import did, in one line, with a way back. */
export function artResult(r: ArtReport): string {
  const s = (n: number, w: string) => `${n} ${w}${n === 1 ? "" : "s"}`;
  return `Set pictures on ${s(r.updated, "card")} (${s(r.imported, "new picture")}${r.reused ? `, ${r.reused} already in the project` : ""}).${r.problems.length ? ` Not done: ${r.problems.slice(0, 5).join("; ")}${r.problems.length > 5 ? "; and more" : ""}.` : ""}`;
}
