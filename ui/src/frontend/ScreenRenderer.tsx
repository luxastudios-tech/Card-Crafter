// The front end renderer: draws one screen of the game's front end
// (`rules.frontEnd`) from its data. The Front End designer's canvas, the
// preview in Homebrew and Homebrew Player all draw through this file, the
// way cards draw through render/CardFace and tables through TableRenderer.
// Buttons call `host.run`; the renderer never talks to Tauri itself.
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import { outlineLook } from "../progression/goals";
import { OutlineArt } from "../progression/outlineArt";
import type { Block, ButtonStyle, Card, CardOwnership, FrontAction, FrontEnd, FrontTheme, MenuBar, MenuItem, PlayerProfile, Screen, SetupSnapshot } from "../api/types";
import { CardFace } from "../render/CardFace";
import { ensureFonts } from "../render/fonts";
import { parseMarkup } from "../render/markup";
import { inlineIcon } from "../render/resolve";
import { sceneUrl } from "../hub/scenes";
import { boxStyle } from "../table/TableRenderer";
import { CollectionView } from "./CollectionView";
import { BackdropView, ImageView, Moving, Scenery, ThemeButton, motionOn, useButtonMotion } from "./motion";
import { actionAvailable } from "./model";
import { useGameSound } from "../audio/useGameSounds";
import { playEvent } from "../audio/player";

/** What a screen needs from the program showing it. */
export interface FrontHost {
  gameName: string;
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  profile: PlayerProfile | null;
  /** Card ownership for the collection; null: every card is unlocked. */
  ownership: CardOwnership[] | null;
  run: (a: FrontAction) => void;
  /** The designer: blocks are drawn but take no clicks. */
  designing?: boolean;
  /** Draws the living parts of a campaign's stop; elsewhere they stay empty. */
  renderPart?: (b: CampaignBlock) => ReactNode;
  /** Draws the living parts of the daily gifts page; elsewhere they stay empty. */
  renderGift?: (b: GiftBlock) => ReactNode;
}
export type GiftBlock = Extract<Block, { kind: "gifts" }>;
export type CampaignBlock = Extract<Block, { kind: "campaign" }>;

const BUILTIN: Record<string, string> = {
  sans: "'Segoe UI', 'Helvetica Neue', Arial, 'Noto Sans', sans-serif",
  serif: "Georgia, 'Times New Roman', 'Noto Serif', serif",
  mono: "Consolas, 'Courier New', monospace",
};

/** CSS variables for the front end's theme. Unset fields fall back to the app's look in the stylesheet. */
export function frontThemeStyle(theme: FrontTheme | undefined): CSSProperties {
  const t = theme ?? {};
  const v: Record<string, string> = {};
  if (t.backgroundColor) v["--front-bg"] = t.backgroundColor;
  if (t.backgroundAssetId) {
    v["--front-bg-image"] = `url("${assetUrl(t.backgroundAssetId)}")`;
    const fit = t.backgroundFit ?? "cover";
    v["--front-bg-size"] = fit === "tile" ? "auto" : fit;
    v["--front-bg-repeat"] = fit === "tile" ? "repeat" : "no-repeat";
  }
  if (t.textColor) v["--front-text"] = t.textColor;
  if (t.accentColor) v["--front-accent"] = t.accentColor;
  if (t.panelColor) v["--front-panel"] = t.panelColor;
  if (t.panelBorderColor) v["--front-panel-border"] = t.panelBorderColor;
  if (t.fontAssetId) v["--front-font"] = `'cf-${t.fontAssetId}'${t.fontFamily ? `, "${t.fontFamily}"` : ""}, var(--font, system-ui)`;
  else if (t.fontFamily) v["--front-font"] = `"${t.fontFamily}", var(--font, system-ui)`;
  if (t.headingFontAssetId) v["--front-heading-font"] = `'cf-${t.headingFontAssetId}', var(--front-font, var(--font, system-ui))`;
  Object.assign(v, buttonVars(t.button));
  return v as CSSProperties;
}

function buttonVars(s: ButtonStyle | undefined): Record<string, string> {
  const v: Record<string, string> = {};
  if (!s) return v;
  if (s.color) v["--fb-bg"] = s.color;
  if (s.textColor) v["--fb-fg"] = s.textColor;
  if (s.borderColor) v["--fb-border"] = s.borderColor;
  if (s.hoverColor) v["--fb-hover"] = s.hoverColor;
  if (s.radius !== undefined) v["--fb-radius"] = `${s.radius}cqh`;
  if (s.textSize !== undefined) v["--fb-size"] = `${s.textSize}cqh`;
  if (s.imageAssetId) v["--fb-img"] = `url("${assetUrl(s.imageAssetId)}")`;
  if (s.hoverAssetId) v["--fb-img-hover"] = `url("${assetUrl(s.hoverAssetId)}")`;
  if (s.pressedAssetId) v["--fb-img-pressed"] = `url("${assetUrl(s.pressedAssetId)}")`;
  return v;
}

/** Registers the theme's font files with the document. */
export function useFrontFonts(theme: FrontTheme | undefined) {
  const ids = [theme?.fontAssetId, theme?.headingFontAssetId].filter((x): x is string => !!x);
  const key = ids.join(",");
  useEffect(() => {
    if (ids.length) ensureFonts(ids);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
}

/** Text with Homebrew's card text formatting (bold, italic, colors, fonts, inline icons). */
export function FormattedText({ text, snap }: { text: string; snap: SetupSnapshot }) {
  const fonts = parseMarkup(text)
    .map((r) => r.font)
    .filter((f): f is string => !!f && !(f in BUILTIN));
  useEffect(() => {
    if (fonts.length) ensureFonts(fonts);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [fonts.join(",")]);
  return (
    <>
      {parseMarkup(text).map((r, i) => {
        if (r.icon !== undefined) {
          const icon = inlineIcon(r.icon, snap);
          if (!icon) return <span key={i}>{r.icon}</span>;
          return icon.assetId ? (
            <img key={i} className="front-inline-icon" src={assetUrl(icon.assetId)} alt={icon.label} />
          ) : (
            <span key={i} className="front-inline-icon front-inline-dot" style={{ background: icon.color }} aria-label={icon.label} />
          );
        }
        const style: CSSProperties = {
          fontWeight: r.bold ? 700 : undefined,
          fontStyle: r.italic ? "italic" : undefined,
          textDecoration: [r.underline && "underline", r.strike && "line-through"].filter(Boolean).join(" ") || undefined,
          color: r.color,
          fontFamily: r.font ? BUILTIN[r.font] ?? `'cf-${r.font}'` : undefined,
        };
        return (
          <span key={i} style={style}>
            {r.text}
          </span>
        );
      })}
    </>
  );
}

/** A themed button; images replace the color when set. */
export function FrontButton({ label, style, onClick, disabled, className, name }: { /** Read out instead of the label. */ name?: string; label: string; style?: ButtonStyle; onClick?: () => void; disabled?: boolean; className?: string }) {
  const image = !!style?.imageAssetId;
  const sound = useGameSound();
  const motion = useButtonMotion(style);
  const [pressed, setPressed] = useState(false);
  return (
    <button
      type="button"
      className={`front-button${image ? " has-image" : ""}${motion}${pressed ? " pressed" : ""}${className ? ` ${className}` : ""}`}
      aria-label={name}
      style={buttonVars(style) as CSSProperties}
      onClick={() => {
        playEvent(sound, "button");
        if (motion) setPressed(true);
        onClick?.();
      }}
      onAnimationEnd={() => setPressed(false)}
      disabled={disabled}
    >
      <span>{label}</span>
    </button>
  );
}

/** The player's avatar in its outline: an image the game offers, or a card they own. */
export function Avatar({ profile, host, size = "100%" }: { profile: PlayerProfile | null; host: Pick<FrontHost, "cards" | "snap">; size?: string }) {
  const outline = outlineLook(host.snap.rules, profile?.outlineId);
  if (outline)
    return (
      <span className="front-outlined" style={{ height: size }}>
        <Avatar profile={{ ...profile!, outlineId: undefined }} host={host} />
        <OutlineArt look={outline} />
      </span>
    );
  const card = profile?.avatarCardId ? host.cards.get(profile.avatarCardId) : undefined;
  if (profile?.avatarAssetId) return <img className="front-avatar" style={{ height: size }} src={assetUrl(profile.avatarAssetId)} alt="Avatar" />;
  if (card)
    return (
      <span className="front-avatar front-avatar-card" style={{ height: size }} aria-label="Avatar">
        <CardFace card={card} snap={host.snap} />
      </span>
    );
  return (
    <span className="front-avatar front-avatar-empty" style={{ height: size }} aria-label="No avatar">
      {(profile?.name || "?").slice(0, 1).toUpperCase()}
    </span>
  );
}

function MenuButtons({ items, host, style, direction = "vertical", gap = 2, front }: { items: MenuItem[]; host: FrontHost; style?: ButtonStyle; direction?: "vertical" | "horizontal"; gap?: number; front: FrontEnd }) {
  const shown = items.filter((i) => actionAvailable(i.action, host.snap));
  return (
    <nav className={`front-menu ${direction}`} style={{ gap: `${gap}cqh` }} aria-label="Menu">
      {shown.map((i, n) => (
        <FrontButton key={n} label={i.label} style={style} onClick={() => host.run(i.action)} disabled={i.action.type === "screen" && !front.screens?.some((s) => s.id === (i.action as { screenId: string }).screenId)} />
      ))}
    </nav>
  );
}

/** Text sizes of the gift parts until the creator picks others. */
export const GIFT_SIZE = { name: 7, days: 2.6, note: 3.2, take: 3.6 };

function BlockView({ block: b, host, front }: { block: Block; host: FrontHost; front: FrontEnd }) {
  const style: CSSProperties = { ...boxStyle(b.box, b.rotation ?? 0), opacity: b.opacity ?? 1 };
  const label = b.name || b.id;
  switch (b.kind) {
    case "image":
      return <ImageView assetId={b.assetId} fit={b.fit} sheet={b.sheet} scatter={b.scatter} motion={b.motion} label={label} style={style} />;
    case "scenery":
      return (
        <div className="front-block fm-scene" role="img" aria-label={label} style={style}>
          <Scenery scene={b.scene} color={b.color} color2={b.color2} amount={b.amount} speed={b.speed} />
        </div>
      );
    case "text":
      return (
        <div
          className={`front-block front-text align-${b.align ?? "center"}${b.heading ? " heading" : ""}`}
          style={{ ...style, fontSize: `${b.size ?? 5}cqh`, color: b.color, fontWeight: b.bold ? 700 : undefined }}
        >
          <div>
            <FormattedText text={b.text} snap={host.snap} />
          </div>
        </div>
      );
    case "shape":
      return (
        <div
          className="front-block"
          style={{ ...style, background: b.fill ?? "transparent", border: b.border ? `2px solid ${b.border}` : undefined, borderRadius: b.shape === "ellipse" ? "50%" : `${b.radius ?? 0}cqh` }}
        />
      );
    case "button":
      if (!actionAvailable(b.action, host.snap)) return null;
      return (
        <div className="front-block" style={style}>
          <FrontButton label={b.label} style={b.style} onClick={() => host.run(b.action)} />
        </div>
      );
    case "menu":
      return (
        <div className="front-block" style={style}>
          <MenuButtons items={b.items} host={host} style={b.style} direction={b.direction} gap={b.gap} front={front} />
        </div>
      );
    case "title": {
      const logo = front.theme?.logoAssetId;
      return (
        <div className="front-block front-title heading" style={{ ...style, color: b.color }}>
          {logo ? <img src={assetUrl(logo)} alt={host.gameName} /> : <h1>{host.gameName}</h1>}
        </div>
      );
    }
    case "cards": {
      const cards = b.cardIds.map((id) => host.cards.get(id)).filter((c): c is Card => !!c);
      const n = cards.length;
      return (
        <div className={`front-block front-cards${b.fan ? " fan" : ""}`} style={style} aria-label={label} role="group">
          {cards.map((c, i) => {
            const t = n > 1 ? i / (n - 1) - 0.5 : 0;
            return (
              <div key={c.id} className="front-showcase-card" style={b.fan ? { transform: `rotate(${t * 24}deg) translateY(${Math.abs(t) * 10}cqh)` } : undefined}>
                <CardFace card={c} snap={host.snap} />
              </div>
            );
          })}
          {n === 0 && host.designing && <span className="muted small">Pick cards to show</span>}
        </div>
      );
    }
    case "profile": {
      if (host.snap.rules.frontEnd?.profile?.enabled === false) return null;
      const p = host.profile;
      return (
        <div className="front-block" style={style}>
          <button type="button" className="front-badge" style={{ color: b.color }} onClick={() => host.run({ type: "profile" })} aria-label="Your profile">
            <Avatar profile={p} host={host} />
            <span className="front-badge-text">
              <strong>{p?.name || "Player"}</strong>
              {p?.title && <small>{p.title}</small>}
            </span>
          </button>
        </div>
      );
    }
    case "campaign": {
      const inner = host.renderPart?.(b);
      if (!inner) return null;
      return (
        <div className={`front-block camp-part part-${b.part}`} style={{ ...style, fontSize: `${b.size ?? (b.part === "name" ? 6 : 3)}cqh`, color: b.color }}>
          {inner}
        </div>
      );
    }
    case "gifts": {
      const inner = host.renderGift?.(b);
      if (!inner) return null;
      return (
        <div className={`front-block camp-part gift-part part-${b.part}`} style={{ ...style, fontSize: `${b.size ?? GIFT_SIZE[b.part]}cqh`, color: b.color }}>
          {inner}
        </div>
      );
    }
    case "collection":
      return (
        <div className="front-block front-panel front-collection-block" style={style}>
          <CollectionView snap={host.snap} cards={host.cards} ownership={host.ownership} options={front.collection} compact />
        </div>
      );
  }
}

export function MenuBarView({ menu, host, front }: { menu: MenuBar; host: FrontHost; front: FrontEnd }) {
  return (
    <div className={`front-menubar ${menu.position ?? "top"}`} style={{ background: menu.color }}>
      <MenuButtons items={menu.items} host={host} direction={menu.position === "left" ? "vertical" : "horizontal"} gap={1} front={front} style={{ textSize: 2.4 }} />
    </div>
  );
}

/** One screen: background, blocks in order, and the menu bar when the screen shows it. */
export function ScreenView({ screen, front, host, overlay }: { screen: Screen; front: FrontEnd; host: FrontHost; overlay?: ReactNode }) {
  const bg: CSSProperties = {};
  if (screen.backgroundColor) bg.backgroundColor = screen.backgroundColor;
  if (screen.backgroundAssetId) {
    const fit = screen.backgroundFit ?? "cover";
    bg.backgroundImage = `url("${assetUrl(screen.backgroundAssetId)}")`;
    bg.backgroundSize = fit === "tile" ? "auto" : fit;
    bg.backgroundRepeat = fit === "tile" ? "repeat" : "no-repeat";
    bg.backgroundPosition = "center";
  }
  const scene = screen.backgroundAssetId ? undefined : sceneUrl(screen.scene);
  if (scene) Object.assign(bg, { backgroundImage: `url("${scene}")`, backgroundSize: "cover", backgroundPosition: "center" });
  const backdrop = screen.backdrop ?? front.theme?.backdrop;
  const picture = screen.backgroundAssetId ?? (screen.backgroundColor || scene ? undefined : front.theme?.backgroundAssetId);
  return (
    <div className={`front-stage${host.designing ? " designing" : ""}`} style={bg} aria-label={screen.name} role="region">
      <BackdropView value={backdrop} assetId={picture} scene={scene} fit={screen.backgroundAssetId ? screen.backgroundFit : front.theme?.backgroundFit} />
      {(screen.blocks ?? [])
        .filter((b) => !b.hidden)
        .map((b) => (
          <Moving key={b.id} motion={b.motion} box={b.box} each={b.kind === "image" && !!b.scatter}>
            <BlockView block={b} host={host} front={front} />
          </Moving>
        ))}
      {screen.showMenu && front.menu && front.menu.items.length > 0 && <MenuBarView menu={front.menu} host={host} front={front} />}
      {overlay}
    </div>
  );
}

/** The themed root every front end screen sits in. */
export function FrontRoot({ front, children, className }: { front: FrontEnd; children: ReactNode; className?: string }) {
  useFrontFonts(front.theme);
  return (
    <div className={`front-root${motionOn() ? "" : " front-still"}${className ? ` ${className}` : ""}`} style={frontThemeStyle(front.theme)}>
      <ThemeButton.Provider value={front.theme?.button}>{children}</ThemeButton.Provider>
    </div>
  );
}

/** A setting kept on this computer only (the preview's test profile). */
export function useStoredState<T>(key: string, initial: T): [T, (v: T) => void] {
  const [v, setV] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(key);
      return raw ? (JSON.parse(raw) as T) : initial;
    } catch {
      return initial;
    }
  });
  const set = (x: T) => {
    setV(x);
    try {
      localStorage.setItem(key, JSON.stringify(x));
    } catch {
      /* storage unavailable */
    }
  };
  return [v, set];
}
