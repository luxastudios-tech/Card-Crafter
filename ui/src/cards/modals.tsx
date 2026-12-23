// Dialogs used by the card library: import, export and bulk edit.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type {
  Asset,
  BulkOp,
  BulkReport,
  Card,
  CardFileFormat,
  CardImportReport,
  CardQuery,
  ConflictPolicy,
  FieldDef,
  SetupSnapshot,
} from "../api/types";
import { Modal, Notice } from "../components/ui";
import { studioApi, type SheetPreview } from "../studio/api";
import { SheetImportModal } from "../studio/SheetImportModal";
import { isHomebrewCsv } from "../studio/sheetColumns";
import { FieldInput } from "./FieldInput";

/** What an import would do, with the rows it can not take. */
export function ImportPreview({ preview, changed }: { preview: CardImportReport; changed: string }) {
  return (
    <div className="stack" aria-label="Import preview">
      <p>
        <strong>{preview.total}</strong> cards in the file: <strong>{preview.added}</strong> will be added
        {preview.replaced > 0 && (
          <>
            , <strong>{preview.replaced}</strong> {changed}
          </>
        )}
        {preview.skipped.length > 0 && <>, {preview.skipped.length} already here and kept</>}
        {preview.problems.length > 0 && (
          <>
            , <strong className="error">{preview.problems.length}</strong> have problems and will be skipped
          </>
        )}
        .
      </p>
      {preview.problems.length > 0 && (
        <div className="scroll-box">
          <table className="table compact">
            <thead>
              <tr>
                <th>Row</th>
                <th>Card</th>
                <th>Problem</th>
              </tr>
            </thead>
            <tbody>
              {preview.problems.slice(0, 200).map((p, i) => (
                <tr key={i}>
                  <td>{p.row}</td>
                  <td>{p.name || <span className="muted">(no name)</span>}</td>
                  <td>{p.message}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {preview.problems.length > 200 && <p className="muted small">…and {preview.problems.length - 200} more.</p>}
        </div>
      )}
      {preview.warnings.map((w, i) => (
        <Notice key={i} kind="warning">
          {w}
        </Notice>
      ))}
    </div>
  );
}

export function ImportCardsModal({ onClose, onDone }: { onClose: () => void; onDone: (r: CardImportReport) => void }) {
  const [file, setFile] = useState<string | null>(null);
  const [policy, setPolicy] = useState<ConflictPolicy>("skip");
  const [preview, setPreview] = useState<CardImportReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** Set while the file is a spreadsheet whose columns are chosen by hand. */
  const [sheet, setSheet] = useState<SheetPreview | null>(null);

  useEffect(() => {
    if (!file || sheet) return;
    let stale = false;
    setBusy(true);
    setError(null);
    api
      .importCards(file, { onConflict: policy, commit: false }, false)
      .then((r) => !stale && setPreview(r))
      .catch((e) => !stale && (setError(errorMessage(e)), setPreview(null)))
      .finally(() => !stale && setBusy(false));
    return () => {
      stale = true;
    };
  }, [file, policy, sheet]);

  async function choose() {
    try {
      const f = await dialogs.pickCardFile();
      if (!f) return;
      setError(null);
      setPreview(null);
      const read = /\.json$/i.test(f) ? null : await studioApi.readSheet(f, 0, null);
      setSheet(read && !isHomebrewCsv(read) ? read : null);
      setFile(f);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function run() {
    setBusy(true);
    try {
      onDone(await api.importCards(file!, { onConflict: policy, commit: true }, policy === "replace"));
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  const chooser = (
    <div className="row">
      <button onClick={() => void choose()}>{file ? "Choose another file…" : "Choose file…"}</button>
      {file && <span className="mono small ellipsis">{file}</span>}
    </div>
  );
  if (file && sheet) return <SheetImportModal key={file} file={file} first={sheet} chooser={chooser} chooserError={error} onClose={onClose} onDone={onDone} />;

  const importable = (preview?.added ?? 0) + (preview?.replaced ?? 0);
  return (
    <Modal title="Import cards" onClose={onClose}>
      <div className="stack">
        <p className="muted small">
          Homebrew JSON files keep everything. Excel workbooks (also from Google Sheets) and CSV files work too: you choose which column becomes which field.
        </p>
        {chooser}
        {file && (
          <label>
            If a card in the file already exists here
            <select value={policy} onChange={(e) => setPolicy(e.target.value as ConflictPolicy)}>
              <option value="skip">Keep the existing card</option>
              <option value="copy">Import it as a new copy</option>
              <option value="replace">Replace the existing card</option>
            </select>
          </label>
        )}
        {busy && <p className="muted">Checking the file…</p>}
        {preview && !busy && (
          <>
            <ImportPreview preview={preview} changed="replaced" />
            {policy === "replace" && preview.replaced > 0 && <Notice kind="warning">Replacing overwrites your current versions of {preview.replaced} cards.</Notice>}
          </>
        )}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button onClick={onClose}>Cancel</button>
          <button className={policy === "replace" && (preview?.replaced ?? 0) > 0 ? "danger" : "primary"} disabled={!preview || busy || importable === 0} onClick={() => void run()}>
            {importable > 0 ? `Import ${importable} cards` : "Nothing to import"}
          </button>
        </div>
      </div>
    </Modal>
  );
}

export function ExportCardsModal({
  query,
  filteredCount,
  selected,
  totalCount,
  projectName,
  onClose,
  onDone,
  onGallery,
}: {
  query: CardQuery;
  filteredCount: number;
  selected: string[];
  totalCount: number;
  projectName: string;
  onClose: () => void;
  onDone: (message: string) => void;
  /** Save a website of the cards instead. */
  onGallery?: () => void;
}) {
  const [format, setFormat] = useState<CardFileFormat>("json");
  const [scope, setScope] = useState<"all" | "filtered" | "selected">(selected.length ? "selected" : "all");
  const [error, setError] = useState<string | null>(null);
  async function run() {
    setError(null);
    try {
      const dest = await dialogs.saveCardFile(`${projectName} cards.${format}`, format);
      if (!dest) return;
      const q: CardQuery = scope === "all" ? {} : scope === "selected" ? { ids: selected } : { ...query, offset: 0, limit: undefined };
      const n = await api.exportCards(q, format, dest);
      onDone(`Exported ${n} cards to ${dest}.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  return (
    <Modal title="Export cards" onClose={onClose}>
      <div className="stack">
        <fieldset>
          <legend>Format</legend>
          <label className="check">
            <input type="radio" name="fmt" checked={format === "json"} onChange={() => setFormat("json")} />
            Homebrew JSON (keeps everything; best for backups and other projects)
          </label>
          <label className="check">
            <input type="radio" name="fmt" checked={format === "csv"} onChange={() => setFormat("csv")} />
            CSV spreadsheet (names instead of ids; values kept aside are not included)
          </label>
        </fieldset>
        <fieldset>
          <legend>Cards</legend>
          <label className="check">
            <input type="radio" name="scope" checked={scope === "all"} onChange={() => setScope("all")} />
            All cards ({totalCount})
          </label>
          <label className="check">
            <input type="radio" name="scope" checked={scope === "filtered"} onChange={() => setScope("filtered")} />
            Cards matching the current search and filters ({filteredCount})
          </label>
          <label className="check">
            <input type="radio" name="scope" checked={scope === "selected"} disabled={!selected.length} onChange={() => setScope("selected")} />
            Selected cards ({selected.length})
          </label>
        </fieldset>
        {onGallery && (
          <p className="small">
            To show your cards to others,{" "}
            <button type="button" className="link" onClick={onGallery}>
              save a card gallery
            </button>
            : a small website with search.
          </p>
        )}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button onClick={onClose}>Cancel</button>
          <button className="primary" onClick={() => void run()}>
            Export…
          </button>
        </div>
      </div>
    </Modal>
  );
}

const LIST_KINDS = new Set(["tags", "keywords", "requirements"]);

export function BulkEditModal({
  cards,
  snap,
  assets,
  onClose,
  onDone,
}: {
  cards: Card[];
  snap: SetupSnapshot;
  assets: Asset[];
  onClose: () => void;
  onDone: (r: BulkReport) => void;
}) {
  // Every field used by the selected cards' types, by key.
  const fields = useMemo(() => {
    const out = new Map<string, { def: FieldDef; count: number }>();
    for (const c of cards) {
      const t = snap.cardTypes.find((x) => x.id === c.cardTypeId);
      t?.data.fields.forEach((f) => {
        const e = out.get(f.id);
        if (e) e.count++;
        else out.set(f.id, { def: f, count: 1 });
      });
    }
    return [...out.values()];
  }, [cards, snap]);
  const [fieldId, setFieldId] = useState(fields[0]?.def.id ?? "");
  const [op, setOp] = useState<BulkOp>("set");
  const [value, setValue] = useState<unknown>(undefined);
  const [error, setError] = useState<string | null>(null);
  const field = fields.find((f) => f.def.id === fieldId);
  const isList = !!field && (LIST_KINDS.has(field.def.kind) || !!field.def.multiple);

  async function run() {
    setError(null);
    try {
      onDone(await api.bulkEditCards(cards.map((c) => c.id), { field: fieldId, op, value: op === "clear" ? undefined : value }));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <Modal title={`Edit ${cards.length} cards`} onClose={onClose}>
      <div className="stack">
        {fields.length === 0 ? (
          <p className="muted">The selected cards have no fields to edit.</p>
        ) : (
          <>
            <div className="row wrap">
              <label>
                Field
                <select
                  value={fieldId}
                  onChange={(e) => {
                    setFieldId(e.target.value);
                    setValue(undefined);
                    setOp("set");
                  }}
                >
                  {fields.map((f) => (
                    <option key={f.def.id} value={f.def.id}>
                      {f.def.label} ({f.count} of {cards.length})
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Change
                <select value={op} onChange={(e) => setOp(e.target.value as BulkOp)}>
                  <option value="set">Set to</option>
                  {isList && <option value="add">Add</option>}
                  {isList && <option value="remove">Remove</option>}
                  <option value="clear">Clear</option>
                </select>
              </label>
            </div>
            {field && op !== "clear" && (
              <label>
                Value
                <FieldInput key={field.def.id} field={field.def} value={value} onChange={setValue} snap={snap} assets={assets} label="Value" />
              </label>
            )}
            {field && field.count < cards.length && <p className="muted small">{cards.length - field.count} selected cards have no such field and will be left unchanged.</p>}
          </>
        )}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button onClick={onClose}>Cancel</button>
          <button className="primary" disabled={!field} onClick={() => void run()}>
            Apply to {field?.count ?? 0} cards
          </button>
        </div>
      </div>
    </Modal>
  );
}
