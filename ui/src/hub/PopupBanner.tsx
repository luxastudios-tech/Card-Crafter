// One pop-up of the ready-drawn Home screen, drawn at its design size of
// 1040 by 580 pixels; whoever shows it scales it. The Player's Home, the
// Front End tab's preview and the Pop-ups page all draw through this.
import type { CSSProperties } from "react";
import { assetUrl } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { PackArt } from "../packs/PackArt";
import { CardFace } from "../render/CardFace";
import { bestCards, cardShape } from "./model";
import { backingUrl } from "./scenes";
import { useStyled } from "./Styled";
import type { Popup } from "./types";

export const BANNER = { width: 1040, height: 580 };

/** Where the five cards stand: left, top and height, and how far they lean. */
const PLACES = [
  { x: 500, y: -46, w: 262, turn: -7 },
  { x: 766, y: -40, w: 262, turn: 7 },
  { x: 456, y: 262, w: 172, turn: -11 },
  { x: 594, y: 236, w: 172, turn: -3 },
  { x: 882, y: 250, w: 172, turn: 9 },
];
const PACK = { x: 706, y: 200, w: 216, turn: 4 };
/** The shape the places are made for; other cards are fitted inside. */
const UPRIGHT = 0.716;

/** Which place is being changed: a card by its number, or the pack. */
export type Place = number | "pack";

const at = (p: { x: number; y: number; w: number; turn: number }, ratio = UPRIGHT): CSSProperties => {
  const h = p.w / UPRIGHT;
  const w = Math.min(p.w, h * ratio);
  return { left: p.x + (p.w - w) / 2, top: p.y, width: w, height: w / ratio, transform: `rotate(${p.turn}deg)` };
};

export function PopupBanner({ popup: p, snap, cards, onGo, edit }: { popup: Popup; snap: SetupSnapshot; cards: Map<string, Card>; onGo?: () => void; /** The editor: every place can be picked. */ edit?: { place: Place | null; onPlace: (p: Place) => void } }) {
  const pack = snap.rules.packs?.packs?.find((x) => x.id === p.pack);
  const showsCards = p.shows === "cards";
  const styled = useStyled();
  // A banner nobody chose cards for shows the game's best ones, as it grows.
  const own = styled && !edit && showsCards && !pack && !p.cards?.some(Boolean) ? bestCards([...cards.values()], snap) : p.cards;
  const place = (where: Place, style: CSSProperties, name: string, inner: React.ReactNode) => {
    const cls = `pop-place${inner ? "" : " none"}`;
    if (!edit) return inner ? <span key={where} className={cls} style={style}>{inner}</span> : null;
    return (
      <button key={where} type="button" className={cls} style={style} aria-pressed={edit.place === where} aria-label={name} onClick={() => edit.onPlace(where)}>
        {inner}
      </button>
    );
  };
  return (
    <div className={`pop-banner${p.shows === "nothing" ? " plain" : ""}`}>
      <div className="pop-frame" style={{ backgroundImage: `url("${backingUrl(p.background, styled?.style.backgrounds.shop ?? "dawn")}")` }} />
      {p.shows === "picture" && p.pictureAssetId && (
        <div className="pop-figure">
          <img src={assetUrl(p.pictureAssetId)} alt="" />
        </div>
      )}
      <div className="pop-shade" />
      {showsCards && (
        <div className="pop-cards">
          {PLACES.map((where, i) => {
            const card = cards.get(own?.[i] ?? "");
            return place(i, at(where, card ? cardShape(card, snap) : UPRIGHT), card ? `Card ${i + 1}: ${card.name}` : `Card ${i + 1}: empty`, card ? <CardFace card={card} snap={snap} fallback={<span className="pop-plain-card">{card.name}</span>} /> : null);
          })}
          {place("pack", at(PACK, 0.62), pack ? `Pack: ${pack.name}` : "Pack: empty", pack ? <PackArt look={pack.look} name={pack.name} imageUrl={pack.look.imageAssetId ? assetUrl(pack.look.imageAssetId) : null} width={PACK.w} /> : null)}
        </div>
      )}
      <div className="pop-words">
        {p.label && <div className="pop-label">{p.label}</div>}
        <h2 className={(p.title.length > 22 || p.title.split(/\s+/).some((w) => w.length > 11)) ? "long" : undefined}>{p.title}</h2>
        {p.text && <p>{p.text}</p>}
        {p.button && (
          <button type="button" className="hub-cta" tabIndex={edit ? -1 : undefined} onClick={onGo}>
            {p.link && <WebMark />}
            {p.button}
          </button>
        )}
      </div>
    </div>
  );
}

/** Says that a button leaves the game. */
function WebMark() {
  return (
    <svg width="26" height="26" viewBox="0 0 26 26" aria-hidden>
      <path d="M10 5H5v16h16v-5M14 4h8v8M22 4L12 14" fill="none" stroke="currentColor" strokeWidth="2.6" />
    </svg>
  );
}
