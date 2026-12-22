// A card drawn with the template it uses (pinned version), for lists and
// previews. Cards without a template get `fallback`.
import type { ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { Card, FoilKind, SetupSnapshot } from "../api/types";
import { CardSvg } from "./CardSvg";
import { templateForCard } from "./resolve";

export const screenCtx = (snap: SetupSnapshot) => ({ snap, assetHref: assetUrl });

export function CardFace({ card, snap, width, fallback, className, foil }: { card: Card; snap: SetupSnapshot; width?: number | string; fallback?: ReactNode; className?: string; foil?: FoilKind | null }) {
  const t = templateForCard(card, snap);
  if (!t) return <>{fallback ?? null}</>;
  return <CardSvg template={t.data} card={card} ctx={screenCtx(snap)} width={width ?? "100%"} className={[className, foil ? "foil-card" : ""].filter(Boolean).join(" ") || undefined} foil={foil} />;
}
