// What a style of the ready-drawn front end draws where the creator has no
// picture yet: the wrapper of a card pack, the back of a card, the emblem and
// the painting on a card. Only players' screens are inside a `StyledGame`; in
// the studio a missing picture stays plain to see.
import { createContext, useContext, useMemo, type CSSProperties, type ReactNode } from "react";
import type { Card, FrontEnd, PackLook, SetupSnapshot } from "../api/types";
import { cardRarity, packCardIds } from "../packs/model";
import { ART, sceneUrl } from "./scenes";
import { cardPicture } from "./ways";
import { elementsOf, hubStyle, styleVars, numberOf, sceneOfColor, toHex, toLch, type Emblem, type HubStyle } from "./styles";

export interface Styled {
  style: HubStyle;
  /** A painting for a card without one. */
  painting: (card: { id?: string; name?: string; cardTypeId?: string; values: Card["values"] }) => { url: string; x: number; y: number; zoom: number; flip: boolean };
  /** The painting of the best card in a pack; null while none has one. */
  cover: (look: PackLook) => string | null;
}
const Context = createContext<Styled | null>(null);
export const useStyled = () => useContext(Context);

/** The style of the game's ready-drawn screens; `front`: with changes not saved yet. */
export const useHubStyle = (snap: SetupSnapshot, cards: Card[], front: FrontEnd | undefined = snap.rules.frontEnd) => useMemo(() => hubStyle(front, snap, cards), [front, snap, cards]);

/** Players' screens drawn in the studio, outside the front end: they get its style, colors and all. */
export function InStyle({ snap, cards, children }: { snap: SetupSnapshot; cards: Card[]; children: ReactNode }) {
  const style = useHubStyle(snap, cards);
  const inside = useStyled();
  if (!style || inside) return children;
  return (
    <StyledGame style={style} snap={snap} cards={cards}>
      <div className="in-style" style={styleVars(style)}>
        {children}
      </div>
    </StyledGame>
  );
}

export function StyledGame({ style, snap, cards, children }: { style: HubStyle | undefined; snap: SetupSnapshot; cards: Card[]; children: ReactNode }) {
  const value = useMemo<Styled | null>(() => {
    if (!style) return null;
    const color = new Map(snap.elements.map((e) => [e.id, (e.data as { color?: string }).color]));
    const covers = new Map<PackLook, string | null>();
    return {
      style,
      cover: (look) => {
        if (!covers.has(look)) {
          const pack = snap.rules.packs?.packs?.find((p) => p.look === look);
          const rank = new Map(snap.rarities.map((r, i) => [r.id, i]));
          const ids = new Set(pack ? packCardIds(pack, cards, snap) : []);
          const of = (c: Card) => rank.get(cardRarity(c, snap) ?? "") ?? -1;
          const best = cards.filter((c) => ids.has(c.id) && cardPicture(c, snap)).sort((a, b) => of(b) - of(a) || a.name.localeCompare(b.name));
          // Packs side by side show different cards.
          const n = (snap.rules.packs?.packs ?? []).findIndex((p) => p === pack);
          covers.set(look, best.length ? cardPicture(best[Math.max(0, n) % Math.min(best.length, 3)], snap) : null);
        }
        return covers.get(look)!;
      },
      painting: (card) => {
        const first = elementsOf(card as Card, snap)[0];
        const scene = sceneOfColor(first ? color.get(first) : undefined);
        const n = numberOf(card.id ?? card.name ?? "");
        const list = [...(ART[scene] ?? []), sceneUrl(scene)!];
        return { url: list[n % list.length], x: ((n >>> 4) % 11) / 10, y: 0.35 + ((n >>> 8) % 6) / 10, zoom: 1.05 + ((n >>> 12) % 9) / 10, flip: !!((n >>> 17) & 1) };
      },
    };
  }, [style, snap, cards]);
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

const POINTS = (n: number, out: number, inner: number, turn = 0) =>
  Array.from({ length: n * 2 }, (_, i) => {
    const a = (Math.PI * i) / n - Math.PI / 2 + turn;
    const r = i % 2 ? inner : out;
    return `${(50 + r * Math.cos(a)).toFixed(1)},${(50 + r * Math.sin(a)).toFixed(1)}`;
  }).join(" ");

/** The sign of a style, 100 by 100, in light and dark of one color. */
export function EmblemShape({ kind, light, dark }: { kind: Emblem; light: string; dark: string }) {
  switch (kind) {
    case "flame":
      return (
        <>
          <path d="M52 4C60 24 84 36 80 64 78 84 64 96 50 96S20 84 20 63C20 48 30 42 34 28c8 6 10 12 11 18C52 36 55 22 52 4z" fill={light} />
          <path d="M52 48c3 12 13 17 12 30-1 9-7 14-14 14s-14-6-14-15c0-8 6-11 8-18 4 3 5 6 6 9 3-6 4-12 2-20z" fill={dark} />
        </>
      );
    case "leaf":
      return (
        <>
          <path d="M50 3c26 18 36 38 32 58-3 16-16 25-32 27C34 86 21 77 18 61 14 41 24 21 50 3z" fill={light} />
          <path d="M50 3c26 18 36 38 32 58-3 16-16 25-32 27z" fill={dark} opacity=".55" />
          <path d="M50 18v80M50 44l17-13M50 44L33 31M50 64l20-15M50 64L30 49" fill="none" stroke={dark} strokeWidth="4" strokeLinecap="round" />
        </>
      );
    case "flake":
      return (
        <g stroke={light} strokeWidth="6" strokeLinecap="round" fill="none">
          {[0, 60, 120].map((a) => (
            <path key={a} transform={`rotate(${a} 50 50)`} d="M50 5v90M50 22L38 11M50 22l12-11M50 78L38 89M50 78l12 11" />
          ))}
          <polygon points={POINTS(3, 14, 14)} fill={dark} strokeWidth="4" />
        </g>
      );
    case "moon":
      return (
        <>
          <path d="M66 8A44 44 0 1 0 92 66 36 36 0 0 1 66 8z" fill={light} />
          <path d="M92 66A44 44 0 0 1 16 77a44 44 0 0 0 76-11z" fill={dark} opacity=".6" />
          <polygon points={POINTS(4, 15, 4)} transform="translate(22 -14)" fill={light} />
        </>
      );
    case "orbit":
      return (
        <g fill="none" stroke={light} strokeWidth="5">
          <polygon points={POINTS(3, 45, 45)} />
          <polygon points={POINTS(3, 27, 27)} stroke={dark} />
          <circle cx="50" cy="50" r="10" fill={light} stroke="none" />
          <path d="M50 5v18M89 72.500l-15.600-9M11 72.500l15.600-9" />
        </g>
      );
    case "sun":
      return (
        <>
          <polygon points={POINTS(12, 49, 34)} fill={dark} />
          <circle cx="50" cy="50" r="29" fill={light} />
        </>
      );
    default:
      return (
        <>
          <polygon points={POINTS(4, 48, 14)} fill={light} />
          <path d="M50 2v96l9.900-38.100L98 50H50z" fill={dark} opacity=".7" />
        </>
      );
  }
}

export function EmblemMark({ style, size }: { style: HubStyle; size: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden>
      <EmblemShape kind={style.emblem} light="var(--metal-88)" dark="var(--metal-64)" />
    </svg>
  );
}

/** A wrapper painted from the pack's own two colors, with its best card's painting if the pack shows one. */
export function StyledPack({ color, color2, name, tagline, picture, style }: { color: string; color2: string; name: string; tagline?: string; picture?: string | null; style: HubStyle }) {
  const at = toLch(color.slice(0, 7));
  const deep = toHex({ l: 0.2, c: Math.min(at.c, 0.09), h: at.h });
  const words = name.length > 16 || name.split(/\s+/).some((w) => w.length > 9);
  return (
    <span className="spack" style={{ "--deep": deep, "--c1": color, "--c2": color2 } as CSSProperties}>
      <i className="spack-scene" style={{ backgroundImage: `url("${picture ?? sceneUrl(sceneOfColor(color))}")` }} />
      <i className="spack-tint" />
      {!picture && (
        <svg className="spack-sign" viewBox="0 0 100 100" aria-hidden>
          <circle cx="50" cy="50" r="48" fill={deep} fillOpacity=".72" stroke="#ffffff" strokeOpacity=".8" strokeWidth="1.500" />
          <circle cx="50" cy="50" r="43" fill="none" stroke="#ffffff" strokeOpacity=".4" strokeWidth=".8" />
          <g transform="translate(23 23) scale(.54)">
            <EmblemShape kind={style.emblem} light="#ffffff" dark={toHex({ l: 0.72, c: Math.max(0.06, at.c * 0.7), h: at.h })} />
          </g>
        </svg>
      )}
      <span className={words ? "spack-name long" : "spack-name"}>{name}</span>
      {tagline && <span className="spack-line">{tagline}</span>}
      <i className="spack-crimp top" />
      <i className="spack-crimp bottom" />
    </span>
  );
}

/** The back of every card of a game that has no picture for it. */
export function StyledBack({ style, sleeve, label, className }: { style: HubStyle; sleeve?: string; label?: string; className?: string }) {
  return (
    <span className={`sback ${className ?? ""}`} style={sleeve ? ({ "--sleeve": sleeve } as CSSProperties) : undefined} role={label ? "img" : undefined} aria-label={label || undefined} aria-hidden={label ? undefined : true}>
      <svg viewBox="0 0 250 350" preserveAspectRatio="none" aria-hidden>
        <rect width="250" height="350" style={{ fill: "var(--night-20)" }} />
        <image href={sceneUrl(style.backgrounds.home)} width="250" height="350" preserveAspectRatio="xMidYMid slice" opacity=".42" />
        <rect width="250" height="350" style={{ fill: "var(--night-20)" }} opacity=".35" />
        <g fill="none" style={{ stroke: "var(--metal-76)" }}>
          <rect x="9" y="9" width="232" height="332" rx="9" strokeWidth="4" />
          <rect x="17" y="17" width="216" height="316" rx="5" strokeWidth="1.200" opacity=".7" />
          <circle cx="125" cy="175" r="78" strokeWidth="2" />
          <circle cx="125" cy="175" r="70" strokeWidth="1" opacity=".7" />
          <path d="M125 17v80M125 253v80M17 175h30M203 175h30M42 60l36 52M208 60l-36 52M42 290l36-52M208 290l-36-52" strokeWidth="1.500" opacity=".7" />
        </g>
        <circle cx="125" cy="175" r="52" style={{ fill: "var(--night-15)", stroke: "var(--metal-76)" }} strokeWidth="3" />
        <g transform="translate(89 139) scale(.72)">
          <EmblemShape kind={style.emblem} light="var(--metal-88)" dark="var(--metal-64)" />
        </g>
        {[[9, 9], [241, 9], [9, 341], [241, 341]].map(([x, y]) => (
          <polygon key={`${x}${y}`} points={POINTS(4, 15, 4.5)} transform={`translate(${x - 50} ${y - 50})`} style={{ fill: "var(--metal-88)" }} />
        ))}
      </svg>
    </span>
  );
}
