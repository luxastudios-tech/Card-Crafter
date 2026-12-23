// Help for one card in a match: what each of its keywords means, and how
// each changed number on it was reached. Shown beside a card the pointer
// rests on and in the card details panel. The numbers come from the engine
// (`CardView.explain`), so the screen never works anything out itself.
import { useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { createPortal } from "react-dom";
import type { Card, ExplainPart, FoilKind, HoverZoom, KeywordParam, MatchCardView, MatchKeywordView, SetupSnapshot, ValueExplain } from "../api/types";
import { DEFAULT_HOVER_ZOOM, ZoomPreview, useHoverZoom, zoomBox } from "./battle";

const LASTS: Record<NonNullable<ExplainPart["lasts"]>, string> = {
  phase: "until the end of the phase",
  turn: "until the end of the turn",
  turns: "for a few turns",
  whileThere: "while it stays there",
};

/** A value in words; null when it cannot be said shortly. */
function plain(v: unknown): string | null {
  if (v === null || v === undefined || v === "") return "nothing";
  if (typeof v === "number" || typeof v === "string") return String(v);
  if (typeof v === "boolean") return v ? "yes" : "no";
  return null;
}

const signed = (n: number) => (n < 0 ? `−${-n}` : `+${n}`);

/** One step on the way to a number: "+1 from Rally Captain until the end of the turn". */
export function partText(p: ExplainPart): string {
  const amount = p.amount !== undefined ? signed(p.amount) : null;
  const who = p.from?.length ? p.from.join(", ") : p.own ? "its own ability" : null;
  const lasts = p.lasts ? ` ${LASTS[p.lasts]}` : "";
  if (p.kind === "damage") return `${amount ?? ""} damage${who ? ` from ${who}` : ""}`.trim();
  if (p.kind === "x") return `X was ${plain(p.value) ?? "chosen"}`;
  if (p.kind === "set" || amount === null) {
    const to = plain(p.value);
    return `${to === null ? "changed" : `set to ${to}`}${who ? ` by ${who}` : ""}${lasts}`;
  }
  return `${amount} from ${who ?? (p.kind === "change" ? "a lasting change" : "an effect")}${lasts}`;
}

/** Every step from the printed number to the one shown. */
export function explainSteps(e: ValueExplain): string[] {
  const printed = plain(e.printed);
  return [...(printed === null ? [] : [printed === "nothing" ? "not printed" : `${printed} printed`]), ...e.parts.map(partText)];
}

function paramValue(p: KeywordParam | undefined, v: unknown, snap: SetupSnapshot): string {
  if (p?.kind === "element" || p?.kind === "resource" || p?.kind === "cardType") {
    const list = p.kind === "element" ? snap.elements : p.kind === "resource" ? snap.resources : snap.cardTypes;
    return list.find((x) => x.id === v)?.name ?? String(v);
  }
  return String(v);
}

/** What a keyword on a card means, from its reminder text, else its description. */
export function keywordHelp(k: MatchKeywordView, snap: SetupSnapshot): { name: string; text: string; values: string[] } {
  const data = snap.keywords.find((x) => x.id === k.id)?.data;
  const params = data?.parameters ?? [];
  const entries = Object.entries(k.values);
  const of = (key: string) => params.find((p) => p.key === key);
  return {
    name: [k.name, ...entries.map(([key, v]) => paramValue(of(key), v, snap))].join(" "),
    text: data?.reminderText?.trim() || data?.description?.trim() || "",
    values: entries.map(([key, v]) => `${of(key)?.label || key}: ${paramValue(of(key), v, snap)}`),
  };
}

export const hasCardHelp = (c: MatchCardView) => !c.hidden && (c.keywords.length > 0 || !!c.explain?.length);

export function CardHelpBody({ c, snap }: { c: MatchCardView; snap: SetupSnapshot }) {
  return (
    <>
      {(c.explain ?? []).map((e) => {
        const now = plain(e.now);
        return (
          <div key={e.field} className="card-help-item" data-explain={e.field}>
            <strong>
              {e.label}
              {now === null ? "" : ` ${now}`}
            </strong>
            <ul className="plain-list">
              {explainSteps(e).map((s, i) => (
                <li key={i}>{s}</li>
              ))}
            </ul>
          </div>
        );
      })}
      {c.keywords.map((k) => {
        const h = keywordHelp(k, snap);
        return (
          <div key={k.id} className="card-help-item">
            <strong>{h.name}</strong>
            <span>{h.text || "This keyword has no explanation yet."}</span>
            {h.values.length > 0 && <span className="muted">{h.values.join(", ")}</span>}
          </div>
        );
      })}
    </>
  );
}

const WIDTH = 270;

/** Beside a box on screen (the enlarged card, or the card itself): right of it, else left. */
export function helpLeft(box: { left: number; width: number }, screen: number, width = WIDTH, gap = 10): number {
  const right = box.left + box.width + gap;
  if (right + width <= screen - 8) return right;
  const left = box.left - gap - width;
  return left >= 8 ? left : Math.max(8, screen - width - 8);
}

/** The help box beside a card the pointer rests on. */
export function CardHelpBox({ c, snap, box }: { c: MatchCardView; snap: SetupSnapshot; box: { left: number; top: number; width: number; height: number } }) {
  const ref = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(box.top);
  // Keep the whole box inside the window whatever its height.
  useLayoutEffect(() => {
    const h = ref.current?.offsetHeight ?? 0;
    setTop(Math.max(8, Math.min(box.top, (window.innerHeight || 800) - h - 8)));
  }, [box.top, c]);
  const style: CSSProperties = { left: helpLeft(box, window.innerWidth || 1280), top, width: WIDTH };
  return createPortal(
    <div ref={ref} className="card-help" role="tooltip" style={style}>
      <CardHelpBody c={c} snap={snap} />
    </div>,
    document.body,
  );
}

/**
 * What pointing at a card in a match shows: the card enlarged (when that is
 * on for its zone) with its help beside it, or only the help. Returns the
 * pointer handlers and what to draw.
 */
export function useCardHover({ c, card, foil, other, snap, zoom, enlarge, explain, name }: { c: MatchCardView; card: Card | null; foil?: FoilKind; other?: Card | null; snap: SetupSnapshot; zoom: HoverZoom | undefined; enlarge: boolean; explain: boolean; name: string }) {
  const big = !!zoom && enlarge && !!card;
  const help = explain && !!card && hasCardHelp(c);
  const hover = useHoverZoom(big ? zoom : help ? DEFAULT_HOVER_ZOOM : undefined, big || help);
  const size = zoom?.size ?? DEFAULT_HOVER_ZOOM.size;
  return {
    enter: hover.enter,
    leave: hover.leave,
    drawn: hover.rect && card && (
      <>
        {big && <ZoomPreview rect={hover.rect} card={card} foil={foil} other={other} snap={snap} size={size} name={name} />}
        {help && <CardHelpBox c={c} snap={snap} box={big ? zoomBox(hover.rect, card, snap, size, !!other) : hover.rect} />}
      </>
    ),
  };
}
