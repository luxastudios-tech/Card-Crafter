// "Print sheets" for a deck: pick the paper and the gap, then a folder; every
// card of the deck is written at real size onto PNG pages. In the studio the
// cards can also be printed as low-ink text slips.
import { useMemo, useState } from "react";
import { errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import { looksApi } from "../api/looks";
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { DEFAULT_GAP_MM, PAPERS, PRINT_DPI, cardItems, defaultPaper, deckPrintList, layoutSheets, writeSheets, type Paper } from "../render/printSheet";
import { PrintShopDialog } from "./PrintShopDialog";
import { SlipOptions, useSlips, type SlipChoice } from "./SlipOptions";
import { Modal } from "./ui";

export function PrintSheetDialog({
  deckName,
  entries,
  leaderId,
  cards,
  snap,
  studio = false,
  onClose,
  onDone,
}: {
  deckName: string;
  entries: DeckEntry[];
  leaderId: string | null | undefined;
  cards: Map<string, Card>;
  snap: SetupSnapshot;
  /** In the studio: also offer playtest slips, which the project remembers. */
  studio?: boolean;
  onClose: () => void;
  /** Called with a message to show once the sheets are written. */
  onDone: (message: string) => void;
}) {
  const [paper, setPaper] = useState<Paper>(() => defaultPaper());
  const [gapMm, setGapMm] = useState(DEFAULT_GAP_MM);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [what, setWhat] = useState<"cards" | "slips" | "shop">("cards");
  const slips = what === "slips";
  const [choice, setChoice] = useState<SlipChoice>({ cards: "deck", only: "changed" });
  const plan = useSlips(slips, choice, entries, leaderId, cards, snap);
  const deck = useMemo(() => deckPrintList(entries, leaderId, cards, snap), [entries, leaderId, cards, snap]);
  const items = useMemo(() => (slips ? plan.items : cardItems(deck.items, snap)), [slips, plan.items, deck.items, snap]);
  const skipped = slips ? [] : deck.skipped;
  const gap = Number.isFinite(gapMm) ? Math.min(20, Math.max(0, gapMm)) : DEFAULT_GAP_MM;
  const layout = useMemo(
    () => layoutSheets(items, { paper, gapMm: gap }),
    [items, paper, gap],
  );
  const tooBig = [...new Set(layout.tooBig.map((i) => cards.get(items[i].key)?.name ?? "A card"))];

  async function save() {
    setError(null);
    const folder = await dialogs.pickFolder("Save print sheets in");
    if (!folder) return;
    try {
      setBusy("Drawing…");
      const name = !slips ? deckName : choice.cards === "all" ? "Playtest slips" : `${deckName} - slips`;
      const r = await writeSheets(name, items, folder, { paper, gapMm: gap }, (done, total) => setBusy(`Drawing sheet ${Math.min(done + 1, total)} of ${total}…`));
      if (slips) {
        const left = new Set(r.layout.tooBig.map((i) => items[i].key));
        await looksApi.markSlipsPrinted(Object.fromEntries(Object.entries(plan.prints).filter(([id]) => !left.has(id))));
      }
      onDone(`Saved ${r.written.length} print sheet${r.written.length === 1 ? "" : "s"} in ${folder}. Print at actual size (100%, not "fit to page").`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  if (what === "shop") return <PrintShopDialog deckName={deckName} entries={entries} leaderId={leaderId} cards={cards} snap={snap} onBack={() => setWhat("cards")} onClose={onClose} onDone={onDone} />;

  const printed = items.length - layout.tooBig.length;
  return (
    <Modal title="Print sheets" onClose={() => !busy && onClose()}>
      <div className="modal-body stack">
        {studio && (
          <label>
            Print as
            <select value={what} onChange={(e) => setWhat(e.target.value as "cards")} disabled={!!busy}>
              <option value="cards">Finished cards</option>
              <option value="slips">Low-ink playtest slips</option>
              <option value="shop">Print-shop files (bleed, cut marks, backs)</option>
            </select>
          </label>
        )}
        {slips ? (
          <SlipOptions value={choice} onChange={setChoice} plan={plan} disabled={!!busy} />
        ) : (
          <p className="muted small">
            Every card of the deck at its real size, with a gap between cards for cutting them out. The pages are PNG images at {PRINT_DPI} dpi.
          </p>
        )}
        <label>
          Paper
          <select value={paper} onChange={(e) => setPaper(e.target.value as Paper)} disabled={!!busy}>
            {(Object.keys(PAPERS) as Paper[]).map((p) => (
              <option key={p} value={p}>
                {PAPERS[p].label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Gap between cards (mm)
          <input type="number" min={0} max={20} step={0.5} value={gapMm} onChange={(e) => setGapMm(e.target.valueAsNumber)} disabled={!!busy} />
        </label>
        <p aria-label="Print summary">
          {printed} {slips ? "slip" : "card"}{printed === 1 ? "" : "s"} on {layout.pages.length} sheet{layout.pages.length === 1 ? "" : "s"}
          {layout.landscape ? " (landscape)" : ""}.
        </p>
        {skipped.length > 0 && <p className="small danger-text">Left out (no card or no template): {[...new Set(skipped)].join(", ")}.</p>}
        {tooBig.length > 0 && <p className="small danger-text">Too large for the page, left out: {tooBig.join(", ")}.</p>}
        {error && <p className="danger-text">{error}</p>}
        {busy && <p className="muted">{busy}</p>}
      </div>
      <div className="modal-actions">
        <button type="button" onClick={onClose} disabled={!!busy}>
          Cancel
        </button>
        <button type="button" className="primary" onClick={() => void save()} disabled={!!busy || printed === 0}>
          Save sheets…
        </button>
      </div>
    </Modal>
  );
}
