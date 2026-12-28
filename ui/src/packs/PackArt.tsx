// The outside of a card pack, drawn from its look settings.
import type { CSSProperties } from "react";
import type { PackLook } from "../api/types";
import { StyledPack, useStyled } from "../hub/Styled";
import { packColors } from "../hub/styles";

export function PackArt({ look, name, imageUrl, width = 200, className = "", style }: { look: PackLook; name: string; imageUrl?: string | null; width?: number; className?: string; style?: CSSProperties }) {
  const styled = useStyled();
  const cover = imageUrl && look.imageFit === "cover";
  if (imageUrl && look.imageFit === "whole")
    return (
      <div className={`pack-art whole ${look.foil ? "foil" : ""} ${className}`} role="img" aria-label={`${name} pack`} style={{ width, ...style }}>
        <img className="pack-cover" src={imageUrl} alt="" draggable={false} />
        {look.foil && <div className="pack-foil" style={{ maskImage: `url("${imageUrl}")` }} />}
      </div>
    );
  // Only packs the creator gave no picture, or one meant for a window.
  if (styled && !cover) {
    const [color, color2] = packColors(look, styled.style);
    return (
      <div className={`pack-art styled ${look.foil ? "foil" : ""} ${className}`} role="img" aria-label={`${name} pack`} style={{ width, color: look.textColor, fontSize: Math.max(7, width / 11), ...style }}>
        <StyledPack color={color} color2={color2} name={name} tagline={look.tagline} picture={imageUrl ?? styled.cover(look)} style={styled.style} />
        {look.foil && <div className="pack-foil" />}
      </div>
    );
  }
  return (
    <div
      className={`pack-art ${look.foil ? "foil" : ""} ${className}`}
      role="img"
      aria-label={`${name} pack`}
      style={
        {
          width,
          "--pack-c1": look.color,
          "--pack-c2": look.color2,
          color: look.textColor,
          fontSize: Math.max(10, width / 11),
          ...style,
        } as CSSProperties
      }
    >
      {cover && <img className="pack-cover" src={imageUrl!} alt="" draggable={false} />}
      <div className="pack-crimp top" />
      <div className="pack-body">
        {imageUrl && !cover && <img className="pack-window" src={imageUrl} alt="" draggable={false} />}
        <div className="pack-name">{name}</div>
        {look.tagline && <div className="pack-tagline">{look.tagline}</div>}
      </div>
      {look.foil && <div className="pack-foil" />}
      <div className="pack-crimp bottom" />
    </div>
  );
}
