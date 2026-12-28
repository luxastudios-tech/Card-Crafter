// How looks are drawn, everywhere: in lists, on decks and at the table.
import { createContext, useContext, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { GameRules } from "../api/types";
import { StyledBack, useStyled } from "../hub/Styled";
import { OutlineArt } from "./outlineArt";
import type { DeckStyle, Look, LookKind } from "./goalTypes";

/** A deck box: a colored box with a lid, and the picture on its front. */
export function DeckBoxArt({ look, size = 72, label }: { look: Pick<Look, "color" | "assetId">; size?: number; label?: string }) {
  return (
    <span className="look-box" style={{ "--look": look.color, width: size } as CSSProperties} role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true}>
      <span className="look-box-lid" />
      <span className="look-box-front">{look.assetId && <img src={assetUrl(look.assetId)} alt="" draggable={false} />}</span>
    </span>
  );
}

/** A small picture of a look. `defaultBack`: the game's own card back. */
export function LookArt({ look, defaultBack }: { look: Look; defaultBack?: string }) {
  const img = look.assetId ? assetUrl(look.assetId) : null;
  if (look.kind === "deckBox") return <DeckBoxArt look={look} />;
  if (look.kind === "sleeve" || look.kind === "cardBack")
    return <BackArt back={look.assetId ?? defaultBack} sleeve={look.kind === "sleeve" ? look.color : undefined} label="" />;
  if (look.kind === "avatar") return img ? <img className="look-avatar" src={img} alt="" /> : <span className="look-avatar look-empty" style={{ background: look.color }} />;
  if (look.kind === "outline")
    return (
      <span className="look-avatar look-face">
        <OutlineArt look={look} />
      </span>
    );
  return <span className="look-mat" style={img ? { backgroundImage: `url("${img}")` } : { background: look.color }} aria-hidden />;
}

/** The back of a card in its sleeve. */
export function BackArt({ back, sleeve, label }: { back?: string; sleeve?: string; label: string }) {
  const cls = `table-back${sleeve ? " sleeved" : ""}`;
  const style = sleeve ? ({ "--sleeve": sleeve } as CSSProperties) : undefined;
  const styled = useStyled();
  if (!back && styled) return <StyledBack className={cls} style={styled.style} sleeve={sleeve} label={label} />;
  return back ? <img className={cls} style={style} src={assetUrl(back)} alt={label} draggable={false} /> : <span className={`${cls} table-back-plain`} style={style} role={label ? "img" : undefined} aria-label={label || undefined} aria-hidden={label ? undefined : true} />;
}

/** What a deck's style draws, with looks the game no longer has left out. */
export interface Dress {
  box?: Look;
  /** The sleeve's edge. */
  sleeve?: string;
  back?: string;
  mat?: Look;
}

export function dressOf(rules: GameRules, style: DeckStyle | undefined): Dress | undefined {
  if (!style) return undefined;
  const get = (kind: LookKind, id: string | undefined) => (id ? rules.progression?.looks?.find((l) => l.id === id && l.kind === kind) : undefined);
  const sleeve = get("sleeve", style.sleeve);
  const out: Dress = { box: get("deckBox", style.box), sleeve: sleeve?.color, back: get("cardBack", style.back)?.assetId ?? sleeve?.assetId, mat: get("playmat", style.mat) };
  return out.box || out.sleeve || out.back || out.mat ? out : undefined;
}

/** How each seat's deck is dressed, at the table. */
const DressContext = createContext<(owner: number | null | undefined) => Dress | undefined>(() => undefined);
export const DressProvider = ({ dresses, children }: { dresses: (Dress | undefined)[]; children: ReactNode }) => <DressContext.Provider value={(o) => (o == null ? undefined : dresses[o])}>{children}</DressContext.Provider>;
export const useDress = (owner: number | null | undefined) => useContext(DressContext)(owner);

/** A playmat's picture or color, as inline styles. */
export const matStyle = (mat: Look): CSSProperties => (mat.assetId ? { backgroundImage: `url("${assetUrl(mat.assetId)}")`, backgroundSize: "cover", backgroundPosition: "center" } : { background: mat.color });
