// A card drawn with the template it uses (pinned version), for lists and
// previews. Cards without a template get `fallback`.
import type { ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { Card, FoilKind, SetupSnapshot } from "../api/types";
import { useStyled } from "../hub/Styled";
import { CardSvg } from "./CardSvg";
import { LivingCard, type Area } from "./LivingCard";
import { templateForCard } from "./resolve";

export const screenCtx = (snap: SetupSnapshot) => ({ snap, assetHref: assetUrl });

/** `live`: an enlarged card, whose living artwork moves with the pointer (over `live`, when that is a part of the window). */
export function CardFace({ card, snap, width, fallback, className, foil, live }: { card: Card; snap: SetupSnapshot; width?: number | string; fallback?: ReactNode; className?: string; foil?: FoilKind | null; live?: boolean | Area }) {
  const painting = useStyled()?.painting;
  const t = templateForCard(card, snap);
  if (!t) return <>{fallback ?? null}</>;
  const face = <CardSvg template={t.data} card={card} ctx={{ ...screenCtx(snap), painting }} width={width ?? "100%"} className={[className, foil ? "foil-card" : ""].filter(Boolean).join(" ") || undefined} foil={foil} />;
  if (!live) return face;
  return (
    <LivingCard template={t.data} card={card} follow={live === true ? undefined : live} width={width ?? "100%"}>
      {face}
    </LivingCard>
  );
}
