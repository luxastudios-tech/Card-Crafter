// Importing cards from any spreadsheet: choose the sheet, the row with the
// headings and what each column is, and see what will happen before it does.
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errorMessage } from "../api/client";
import type { CardImportReport, SetupSnapshot } from "../api/types";
import { ImportPreview } from "../cards/modals";
import { Modal, Notice } from "../components/ui";
import { studioApi, type ExistingCard, type SheetImport, type SheetPreview } from "./api";
import { guessTargets, targetsFor } from "./sheetColumns";

/** The last choices, used again for a sheet with the same headings. */
interface Remembered {
  headers: string[];
  targets: (string | null)[];
  cardTypeId: string | null;
  existing: ExistingCard;
}
const DOCUMENT = "sheet-import";

export function SheetImportModal({ file, first, chooser, chooserError, onClose, onDone }: { file: string; first: SheetPreview; chooser: ReactNode; chooserError: string | null; onClose: () => void; onDone: (r: CardImportReport) => void }) {
  const [sheet, setSheet] = useState(first);
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [remembered, setRemembered] = useState<Remembered | null>(null);
  const [targets, setTargets] = useState<(string | null)[]>([]);
  const [cardTypeId, setCardTypeId] = useState<string | null>(null);
  const [existing, setExisting] = useState<ExistingCard>("keep");
  const [preview, setPreview] = useState<CardImportReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const start = (s: SheetPreview, snap: SetupSnapshot, last: Remembered | null) => {
    setSheet(s);
    if (last && last.headers.join("\n") === s.headers.join("\n")) {
      const known = new Set(targetsFor(snap, null, true).map((t) => t.value));
      setTargets(last.targets.map((t) => (t && known.has(t) ? t : null)));
      setCardTypeId(snap.cardTypes.some((t) => t.id === last.cardTypeId) ? last.cardTypeId : (snap.cardTypes[0]?.id ?? null));
      setExisting(last.existing);
      return;
    }
    setTargets(guessTargets(s.headers, targetsFor(snap, null, true)));
    setCardTypeId((c) => c ?? snap.cardTypes[0]?.id ?? null);
  };
  useEffect(() => {
    let stale = false;
    Promise.all([api.getSetup(), studioApi.document<Remembered>(DOCUMENT).catch(() => null)])
      .then(([snap, last]) => {
        if (stale) return;
        setSnap(snap);
        setRemembered(last);
        start(first, snap, last);
      })
      .catch((e) => !stale && setError(errorMessage(e)));
    return () => {
      stale = true;
    };
  }, [first]);

  const reading = useRef(0);
  const read = async (index: number, headerRow: number | null) => {
    const turn = ++reading.current;
    try {
      const s = await studioApi.readSheet(file, index, headerRow);
      if (turn === reading.current && snap) (setError(null), start(s, snap, remembered));
    } catch (e) {
      if (turn === reading.current) setError(errorMessage(e));
    }
  };

  const byColumn = targets.includes("type");
  const options = useMemo(() => (snap ? targetsFor(snap, cardTypeId, byColumn) : []), [snap, cardTypeId, byColumn]);
  const importOptions = useMemo<SheetImport>(() => {
    const known = new Set(options.map((o) => o.value));
    return {
      sheet: sheet.sheet,
      headerRow: sheet.headerRow,
      columns: targets.flatMap((target, column) => (target && known.has(target) ? [{ column, target }] : [])),
      cardTypeId,
      existing,
      commit: false,
    };
  }, [sheet, targets, options, cardTypeId, existing]);
  const hasName = importOptions.columns.some((c) => c.target === "name");
  useEffect(() => {
    setPreview(null);
    if (!snap || !hasName) return;
    let stale = false;
    const wait = setTimeout(() => {
      studioApi
        .importSheet(file, importOptions, false)
        .then((r) => !stale && (setPreview(r), setError(null)))
        .catch((e) => !stale && setError(errorMessage(e)));
    }, 200);
    return () => {
      stale = true;
      clearTimeout(wait);
    };
  }, [file, snap, hasName, importOptions]);

  const choose = (column: number, target: string | null) =>
    // Each target is for one column: choosing it here takes it from there.
    setTargets(targets.map((t, i) => (i === column ? target : t === target ? null : t)));
  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await studioApi.importSheet(file, { ...importOptions, commit: true }, existing === "update");
      // Only a convenience for next time.
      await studioApi.saveDocument(DOCUMENT, { headers: sheet.headers, targets, cardTypeId, existing } satisfies Remembered).catch(() => undefined);
      onDone(r);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  const count = (preview?.added ?? 0) + (preview?.replaced ?? 0);
  return (
    <Modal title="Import a spreadsheet" onClose={() => !busy && onClose()}>
      <div className="stack sheet-import">
        {chooser}
        {chooserError && <Notice kind="error">{chooserError}</Notice>}
        <div className="row">
          {sheet.sheets.length > 1 && (
            <label>
              Sheet
              <select value={sheet.sheet} onChange={(e) => void read(Number(e.target.value), null)}>
                {sheet.sheets.map((n, i) => (
                  <option key={n} value={i}>
                    {n}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label>
            Headings are in row
            <input type="number" min={1} value={sheet.headerRow} onChange={(e) => Number(e.target.value) >= 1 && void read(sheet.sheet, Math.floor(Number(e.target.value)))} />
          </label>
          <label>
            {byColumn ? "Card type when a row has none" : "Card type"}
            <select value={cardTypeId ?? ""} onChange={(e) => setCardTypeId(e.target.value || null)}>
              {snap?.cardTypes.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Cards already in the project
            <select value={existing} onChange={(e) => setExisting(e.target.value as ExistingCard)}>
              <option value="keep">Leave them alone</option>
              <option value="update">Change them to match the sheet</option>
              <option value="add">Add every row as a new card</option>
            </select>
          </label>
        </div>
        {sheet.rows === 0 ? (
          <Notice kind="info">There is nothing below the headings.</Notice>
        ) : (
          <div className="scroll-box">
            <table className="table compact" aria-label="Columns">
              <thead>
                <tr>
                  <th>Column</th>
                  <th>Becomes</th>
                  <th>First rows</th>
                </tr>
              </thead>
              <tbody>
                {sheet.headers.map((h, i) => {
                  const samples = sheet.sample.map((r) => r[i]).filter(Boolean);
                  if (!h && !samples.length) return null;
                  const target = options.some((o) => o.value === targets[i]) ? targets[i] : null;
                  return (
                    <tr key={i}>
                      <td>{h || <span className="muted">Column {i + 1}</span>}</td>
                      <td>
                        <select aria-label={`${h || `Column ${i + 1}`} becomes`} value={target ?? ""} onChange={(e) => choose(i, e.target.value || null)}>
                          <option value="">Leave out</option>
                          {options.map((o) => (
                            <option key={o.value} value={o.value}>
                              {o.label}
                            </option>
                          ))}
                        </select>
                      </td>
                      <td className="muted small sheet-sample" title={samples.join("\n")}>
                        {samples.slice(0, 3).join(" · ")}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
        <p className="muted small">
          Several keywords or tags in one cell are separated with <code>;</code> or a comma, and costs are written like <code>2 Fire; 1 Any</code>.
          {existing === "update" && " Only the fields with a column change; the rest of each card stays as it is. An empty cell empties the field."}
        </p>
        {!hasName && sheet.rows > 0 && snap && <Notice kind="warning">Choose the column with the card names.</Notice>}
        {hasName && !preview && !error && <p className="muted">Checking the rows…</p>}
        {preview && <ImportPreview preview={preview} changed="changed" />}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={!preview || busy || count === 0} onClick={() => void run()}>
            {count > 0 ? `Import ${count} ${count === 1 ? "card" : "cards"}` : "Nothing to import"}
          </button>
        </div>
      </div>
    </Modal>
  );
}
