// "Print-shop files" for a deck or the whole game: a PDF of sheets with
// bleed, cut marks and matching backs, a PDF page per card, or pictures.
import { useMemo, useState } from "react";
import { errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { deckPrintList, defaultPaper } from "../render/printSheet";
import { DEFAULT_SHOP, layoutShop, SHOP_PAPERS, writeShopFiles, type ShopFormat, type ShopOptions, type ShopPaper } from "../render/printShop";
import { Modal } from "./ui";

const FORMATS: [ShopFormat, string][] = [
  ["sheets", "Sheets of cards (PDF)"],
  ["pages", "One card per page (PDF)"],
  ["images", "One picture per card (PNG)"],
];
const ABOUT: Record<ShopFormat, string> = {
  sheets: "For a local print shop, or a printer at home. Every sheet of fronts is followed by a sheet of backs in the right places.",
  pages: "For print shops that place the cards themselves. Each page is one card with its bleed, and says where to cut.",
  images: "For card printing websites that ask for a picture per card. The number of copies is in the file name.",
};

export function PrintShopDialog({
  deckName,
  entries,
  leaderId,
  cards,
  snap,
  gameName,
  onBack,
  onClose,
  onDone,
}: {
  deckName: string;
  entries: DeckEntry[];
  leaderId: string | null | undefined;
  cards: Map<string, Card>;
  snap: SetupSnapshot;
  gameName?: string;
  /** Back to the plain print sheets. */
  onBack: () => void;
  onClose: () => void;
  onDone: (message: string) => void;
}) {
  const [which, setWhich] = useState<"deck" | "all">("deck");
  const [o, setO] = useState<ShopOptions>(() => ({ ...DEFAULT_SHOP, paper: defaultPaper() }));
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const set = (p: Partial<ShopOptions>) => setO((x) => ({ ...x, ...p }));
  const bleedMm = Number.isFinite(o.bleedMm) ? Math.min(10, Math.max(0, o.bleedMm)) : DEFAULT_SHOP.bleedMm;
  const list = useMemo(
    () =>
      which === "deck"
        ? deckPrintList(entries, leaderId, cards, snap)
        : deckPrintList(
            [...cards.values()].filter((c) => !c.deletedAt).map((c) => ({ cardId: c.id, count: 1 })),
            null,
            cards,
            snap,
          ),
    [which, entries, leaderId, cards, snap],
  );
  const { items, skipped } = list;
  const sheets = useMemo(
    () => (o.format === "sheets" ? layoutShop(items.map((p) => ({ w: (p.template.width / 300) * 25.4, h: (p.template.height / 300) * 25.4 })), o.paper, bleedMm) : null),
    [items, o.format, o.paper, bleedMm],
  );
  const tooBig = [...new Set((sheets?.tooBig ?? []).map((i) => items[i].card.name))];
  const printed = items.length - (sheets?.tooBig.length ?? 0);
  const n = (v: number, w: string) => `${v} ${w}${v === 1 ? "" : "s"}`;
  const summary =
    o.format === "sheets"
      ? `${n(printed, "card")} on ${n(sheets!.pages.length, "sheet")}${sheets!.w > sheets!.h ? " (landscape)" : ""}${o.backs ? `, printed on both sides (${n(sheets!.pages.length * 2, "page")})` : ""}.`
      : o.format === "pages"
        ? `${n(printed, "card")}, ${n(printed * (o.backs ? 2 : 1), "page")}.`
        : `${n(new Set(items.map((p) => p.card.id)).size, "different card")}${o.backs ? " and their backs" : ""}.`;

  async function save() {
    setError(null);
    const folder = await dialogs.pickFolder("Save print-shop files in");
    if (!folder) return;
    try {
      setBusy("Drawing…");
      const r = await writeShopFiles(which === "deck" ? deckName : (gameName ?? "All cards"), items, snap, folder, { ...o, bleedMm }, (done, total) => setBusy(`Drawing card ${Math.min(done + 1, total)} of ${total}…`));
      onDone(r.written.length === 1 ? `Saved ${r.written[0]}. Print it at actual size (100%).` : `Saved ${n(r.written.length, "picture")} in ${folder}.`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(null);
    }
  }

  return (
    <Modal title="Print-shop files" onClose={() => !busy && onClose()}>
      <div className="modal-body stack">
        <fieldset disabled={!!busy} className="plain stack">
          <div className="row wrap">
            <label>
              Print
              <select value={which} onChange={(e) => setWhich(e.target.value as "deck")}>
                <option value="deck">This deck</option>
                <option value="all">One of every card in the game</option>
              </select>
            </label>
            <label>
              As
              <select value={o.format} onChange={(e) => set({ format: e.target.value as ShopFormat })}>
                {FORMATS.map(([id, label]) => (
                  <option key={id} value={id}>
                    {label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <p className="muted small">{ABOUT[o.format]}</p>
          <div className="row wrap">
            {o.format === "sheets" && (
              <label>
                Paper
                <select value={o.paper} onChange={(e) => set({ paper: e.target.value as ShopPaper })}>
                  {(Object.keys(SHOP_PAPERS) as ShopPaper[]).map((p) => (
                    <option key={p} value={p}>
                      {SHOP_PAPERS[p].label}
                    </option>
                  ))}
                </select>
              </label>
            )}
            <label>
              Bleed (mm)
              <input type="number" min={0} max={10} step={0.5} value={o.bleedMm} onChange={(e) => set({ bleedMm: e.target.valueAsNumber })} />
            </label>
            <label>
              Sharpness
              <select value={o.dpi} onChange={(e) => set({ dpi: Number(e.target.value) as 300 })}>
                <option value={300}>300 dpi</option>
                <option value={600}>600 dpi (sharper text, larger file)</option>
              </select>
            </label>
          </div>
          <small className="muted">Bleed continues each card past the cut, so a cut that is slightly off shows no white edge. Most shops ask for 3 mm.</small>
          {o.format === "sheets" && (
            <label className="check">
              <input type="checkbox" checked={o.cutMarks} onChange={(e) => set({ cutMarks: e.target.checked })} />
              Cut marks
            </label>
          )}
          <label className="check">
            <input type="checkbox" checked={o.backs} onChange={(e) => set({ backs: e.target.checked })} />
            Card backs
          </label>
          {o.format === "sheets" && o.backs && (
            <label>
              Two-sided printing turns the paper on its
              <select value={o.turn} onChange={(e) => set({ turn: e.target.value as "long" })}>
                <option value="long">Long edge (most printers)</option>
                <option value="short">Short edge</option>
              </select>
            </label>
          )}
        </fieldset>
        <p aria-label="Print summary">{summary}</p>
        {skipped.length > 0 && <p className="small danger-text">Left out (no card or no template): {[...new Set(skipped)].join(", ")}.</p>}
        {tooBig.length > 0 && <p className="small danger-text">Too large for the paper, left out: {tooBig.join(", ")}.</p>}
        <small className="muted">Colors are RGB; a shop that prints in CMYK converts them, which can make very bright colors duller.</small>
        {error && <p className="danger-text">{error}</p>}
        {busy && <p className="muted">{busy}</p>}
      </div>
      <div className="modal-actions">
        <button type="button" onClick={onBack} disabled={!!busy}>
          Back
        </button>
        <button type="button" onClick={onClose} disabled={!!busy}>
          Cancel
        </button>
        <button type="button" className="primary" onClick={() => void save()} disabled={!!busy || printed === 0}>
          Save files…
        </button>
      </div>
    </Modal>
  );
}
