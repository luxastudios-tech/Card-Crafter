// The small pieces all screens of the ready-drawn front end are made of.
import type { CSSProperties, ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { Card, PlayerProfile, SetupSnapshot } from "../api/types";
import { PackArt } from "../packs/PackArt";
import { BackArt, LookArt } from "../progression/lookArt";
import { currencies, outlineLook, rewardText } from "../progression/goals";
import { OutlineArt } from "../progression/outlineArt";
import type { Look, Reward } from "../progression/goalTypes";
import { CardFace } from "../render/CardFace";
import { timeLeft } from "../shop/dates";
import { paidText } from "../sales/paid";
import { useHub } from "./context";
import { costText, rewardArt, type Art, type Good } from "./goods";
import { cardShape } from "./model";
import { SCENES, STAR } from "./scenes";
import { cardPicture, deckFace } from "./ways";

export const num = (n: number) => n.toLocaleString("en-US");
export const cx = (...c: (string | false | null | undefined)[]) => c.filter(Boolean).join(" ");
const url = (u: string) => ({ backgroundImage: `url("${u}")` });

/** A currency: its picture, else its symbol, else a plain coin. */
export function Coin({ id = "", size = 30 }: { id?: string; size?: number }) {
  const { snap } = useHub();
  const c = currencies(snap.rules).find((x) => x.id === id);
  if (c?.iconAssetId) return <img className="hub-coin" src={assetUrl(c.iconAssetId)} alt="" style={{ width: size, height: size }} draggable={false} />;
  return (
    <span className={cx("hub-coin", !c?.icon && "plain")} aria-hidden style={{ width: size, height: size, fontSize: size * 0.72 }}>
      {c?.icon}
    </span>
  );
}

export function Panel({ children, label, className, style }: { children: ReactNode; label: string; className?: string; style?: CSSProperties }) {
  return (
    <section className={cx("hub-panel", className)} aria-label={label} style={style}>
      {children}
    </section>
  );
}

/** The big orange button. */
export function Go({ children, onClick, disabled, style, small, label }: { children: ReactNode; /** Said by screen readers, when the words alone do not say enough. */ label?: string; onClick: () => void; disabled?: boolean; style?: CSSProperties; small?: boolean }) {
  return (
    <button type="button" className={cx("hub-go", small && "small")} aria-label={label} disabled={disabled} onClick={onClick} style={style}>
      <span>{children}</span>
    </button>
  );
}

export function Cta({ children, onClick, hot, disabled, style }: { children: ReactNode; onClick: () => void; hot?: boolean; disabled?: boolean; style?: CSSProperties }) {
  return (
    <button type="button" className={cx("hub-cta", hot && "hot")} disabled={disabled} onClick={onClick} style={style}>
      {children}
    </button>
  );
}

export function Pills<T extends string>({ list, value, onPick, label }: { list: { id: T; name: ReactNode }[]; value: T; onPick: (id: T) => void; label: string }) {
  return (
    <div className="hub-pills" role="group" aria-label={label}>
      {list.map((x) => (
        <button key={x.id} type="button" className="hub-pill" aria-pressed={x.id === value} onClick={() => onPick(x.id)}>
          {x.name}
        </button>
      ))}
    </div>
  );
}

export function Bar({ part, height = 14, label }: { part: number; height?: number; label?: string }) {
  const p = Math.max(0, Math.min(1, part));
  return (
    <span className="hub-bar" role={label ? "progressbar" : undefined} aria-label={label} aria-valuenow={label ? Math.round(p * 100) : undefined} style={{ height }}>
      <i style={{ width: `${p * 100}%` }} />
    </span>
  );
}

/** A card fitted into a box, whatever its shape. */
export function HubCard({ card, w, h = w / 0.716, style, className }: { card: Card; w: number; h?: number; style?: CSSProperties; className?: string }) {
  const { snap } = useHub();
  const shape = cardShape(card, snap);
  const width = Math.min(w, h * shape);
  return (
    <span className={cx("hub-card", className)} style={{ width, height: width / shape, ...style }}>
      <CardFace card={card} snap={snap} fallback={<span className="pop-plain-card">{card.name}</span>} />
    </span>
  );
}

/** A round picture in a gold ring. */
export function Medal({ src, size, letter = "", outline }: { src?: string | null; size: number; letter?: string; outline?: Look }) {
  return (
    <span className={cx("hub-round", outline && "outlined")} style={{ width: size, height: size }}>
      {src ? <img src={src} alt="" draggable={false} /> : <i style={{ fontSize: size * 0.5 }}>{letter.slice(0, 1).toUpperCase()}</i>}
      {outline && <OutlineArt look={outline} />}
    </span>
  );
}

/** The player's picture in its outline. `outline`: another one to show it in; null: none. */
export function Me({ size, profile, outline }: { size: number; profile?: PlayerProfile | null; outline?: Look | null }) {
  const h = useHub();
  const p = profile === undefined ? h.profile : profile;
  const card = p?.avatarCardId ? h.cards.get(p.avatarCardId) : undefined;
  return <Medal size={size} src={p?.avatarAssetId ? assetUrl(p.avatarAssetId) : cardPicture(card, h.snap)} letter={p?.name || card?.name || h.gameName} outline={outline === undefined ? outlineLook(h.snap.rules, p?.outlineId) : (outline ?? undefined)} />;
}

/** The same thing always gets the same scenery. */
export function sceneFor(id: string): string {
  let n = 0;
  for (let i = 0; i < id.length; i++) n = (n * 31 + id.charCodeAt(i)) >>> 0;
  return SCENES[n % 9].url;
}

/** A deck without words: the painting of its best card, else scenery. */
export function useDeckPicture() {
  const h = useHub();
  return (deck: { id: string; cards: { cardId: string; count: number }[]; leaderId?: string | null }) => cardPicture(deckFace(deck, h.cards, h.snap, h.rank), h.snap) ?? sceneFor(deck.id);
}

/** One thing drawn into a box of `w` by `h`. */
export function ArtBox({ art, w, h }: { art: Art; w: number; h: number }) {
  const hub = useHub();
  const box: CSSProperties = { width: w, height: h };
  const inner = () => {
    switch (art.type) {
      case "pack":
        return <PackArt look={art.pack.look} name={art.pack.name} imageUrl={art.pack.look.imageAssetId ? assetUrl(art.pack.look.imageAssetId) : null} width={Math.min(w, h * 0.62)} />;
      case "card": {
        const card = hub.cards.get(art.cardId);
        return card ? <HubCard card={card} w={w} h={h} /> : null;
      }
      case "deck":
        return (
          <span className="hub-fan" style={{ width: w, height: h }}>
            {art.cardIds.flatMap((id) => hub.cards.get(id) ?? []).map((c, i, all) => (
              <HubCard key={c.id} card={c} w={Math.min(h * 0.68, w * 0.52)} h={h * 0.94} style={{ transform: all.length === 1 ? undefined : i === 0 ? "translateY(-2%)" : `translateX(${i === 1 ? -36 : 36}%) rotate(${i === 1 ? -12 : 12}deg)`, zIndex: i ? 0 : 1 }} />
            ))}
          </span>
        );
      case "look":
        return <LookBox look={art.look} w={w} h={h} />;
      case "picture":
        return <img src={assetUrl(art.assetId)} alt="" draggable={false} style={{ maxWidth: w, maxHeight: h }} />;
      case "money":
        return <Coin id={art.currency} size={Math.min(w, h) * 0.8} />;
      case "star":
        return <img src={STAR} alt="" draggable={false} style={{ width: Math.min(w, h) * 0.85 }} />;
    }
  };
  return (
    <span className="hub-art" style={box} aria-hidden>
      {inner()}
    </span>
  );
}

function LookBox({ look, w, h }: { look: Look; w: number; h: number }) {
  const { snap } = useHub();
  const back = snap.rules.table?.cardBackAssetId ?? undefined;
  if (look.kind === "outline") return <Me size={Math.min(w, h) * 0.8} outline={look} />;
  if (look.kind === "avatar") return <Medal size={Math.min(w, h)} src={look.assetId ? assetUrl(look.assetId) : null} letter={look.name} />;
  if (look.kind === "sleeve" || look.kind === "cardBack")
    return (
      <span className="hub-sleeve" style={{ height: Math.min(h, w * 1.4), width: Math.min(w, h / 1.4) }}>
        <BackArt back={look.assetId ?? back} sleeve={look.kind === "sleeve" ? look.color : undefined} label="" />
      </span>
    );
  if (look.kind === "table" || look.kind === "playmat") return <span className="hub-mat" style={{ width: w, height: Math.min(h, w * 0.6), background: look.color, ...(look.assetId ? url(assetUrl(look.assetId)) : {}) }} />;
  return <LookArt look={look} defaultBack={back} />;
}

/** Rewards as small pictures with their number. */
export function RewardArt({ reward: r, size }: { reward: Reward; size: number }) {
  const h = useHub();
  const n = "amount" in r ? r.amount : "count" in r ? r.count : 0;
  return (
    <span className="hub-reward" title={rewardText(h.snap.rules, r, (id) => h.cards.get(id)?.name)}>
      <ArtBox art={rewardArt(r, h.snap)} w={size} h={size * 1.25} />
      {n > 1 && <b>{num(n)}</b>}
    </span>
  );
}
export const rewardsText = (h: { snap: SetupSnapshot; cards: Map<string, Card> }, list: Reward[] | undefined) => (list ?? []).map((r) => rewardText(h.snap.rules, r, (id) => h.cards.get(id)?.name)).join(", ");

export function PriceTag({ good, n = 1 }: { good: Good; n?: number }) {
  if (good.state !== "sale") return <span className={cx("hub-price", good.state)}>{good.state === "owned" ? "Owned" : "Sold out"}</span>;
  return (
    <span className="hub-price">
      {good.paid ? (
        paidText(good.paid)
      ) : (
        <>
          {good.price.amount > 0 && <Coin id={good.price.currency} />}
          {good.was !== undefined && <s>{num(good.was)}</s>}
          {good.price.amount ? num(good.price.amount * n) : "Free"}
        </>
      )}
    </span>
  );
}

/** One thing for sale. */
export function GoodTile({ good: g, art, style }: { good: Good; art: { w: number; h: number; top?: number }; style?: CSSProperties }) {
  const { buy, snap } = useHub();
  const flat = g.art.type === "look" && (g.art.look.kind === "table" || g.art.look.kind === "playmat") && g.art.look.assetId;
  const until = timeLeft(g.dates);
  return (
    <button type="button" className={cx("hub-good", g.state !== "sale" && "not")} style={style} onClick={() => buy(g)} aria-label={`${g.name}, ${g.state === "sale" ? costText(snap, g) : g.state === "owned" ? "yours" : "sold out"}`}>
      <i className="bg" style={url(flat ? assetUrl(flat) : sceneFor(g.id))} />
      <i className="fade" />
      {!flat && (
        <span className="pic" style={{ top: art.top ?? 22 }}>
          <ArtBox art={g.art} w={art.w} h={art.h} />
        </span>
      )}
      {(g.badge || until) && <span className="tag">{g.badge ?? until}</span>}
      <span className="cap">
        <span>
          <b>{g.name}</b>
          <em>{g.line}</em>
        </span>
        <PriceTag good={g} />
      </span>
    </button>
  );
}

export const Arrow = ({ left }: { left?: boolean }) => (
  <svg width="22" height="30" viewBox="0 0 22 30" aria-hidden>
    <path d={left ? "M18 3L5 15l13 12" : "M4 3l13 12L4 27"} fill="none" stroke="#fff3da" strokeWidth="4" />
  </svg>
);

export const Lock = () => (
  <svg width="26" height="30" viewBox="0 0 26 30" aria-hidden>
    <path d="M3 13h20v15H3z" fill="#fff3da" />
    <path d="M7 14V9a6 6 0 0 1 12 0v5" fill="none" stroke="#fff3da" strokeWidth="3" />
  </svg>
);
