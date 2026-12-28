// The screen a game shows while it connects to its creator's web address
// (`rules.frontEnd.loading`), and what stands on it before the game opens.
// The Front End page previews it with this same component.
import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { api, assetUrl } from "../api/client";
import type { Card, FrontEnd, SetupSnapshot } from "../api/types";
import { sceneUrl, USUAL } from "../hub/scenes";
import { hubStyle, styleVars, type HubStyle } from "../hub/styles";
import { applyStyle } from "../render/gameStyle";
import { BackdropView, motionOn } from "./motion";
import { FrontRoot } from "./ScreenRenderer";
import "../styles/loading.css";

/** What the screen draws from. */
export interface LoadingLookOf {
  /** With the game's style filled in. */
  front: FrontEnd;
  /** The style of the ready-drawn screens, if the game has one. */
  style?: HubStyle;
  cover: string | null;
}

export function lookOf(snap: SetupSnapshot, cards: Card[], cover: string | null = null, front: FrontEnd = snap.rules.frontEnd ?? {}): LoadingLookOf {
  return { front: applyStyle(front, snap.rules.style), style: hubStyle(front, snap, cards), cover };
}

/** The open game's look; null until it is known. A game that cannot say shows the plain one. */
export function useLoadingLook(wanted: boolean, gameId: string, cover: (id: string) => Promise<string | null>): LoadingLookOf | null {
  const [look, setLook] = useState<LoadingLookOf | null>(null);
  useEffect(() => {
    if (!wanted) return;
    let gone = false;
    const game = (async () => {
      const snap = await api.getSetup();
      return { snap, cards: snap.rules.frontEnd?.hub?.style ? await api.listCards({}) : [] };
    })().catch(() => null);
    const picture = (async () => cover(gameId))().catch(() => null);
    void Promise.all([game, picture]).then(([g, c]) => {
      if (!gone) setLook(g ? lookOf(g.snap, g.cards, c) : { front: {}, cover: c });
    });
    return () => {
      gone = true;
    };
  }, [wanted, gameId, cover]);
  return look;
}

/** Tips take turns, starting anywhere. */
function Tips({ tips }: { tips: string[] }) {
  const [at, setAt] = useState(() => Math.floor(Math.random() * tips.length));
  useEffect(() => {
    if (tips.length < 2) return;
    const t = setInterval(() => setAt((n) => n + 1), 5000);
    return () => clearInterval(t);
  }, [tips.length]);
  const tip = tips[at % tips.length];
  return (
    <p key={tip} className="loading-tip">
      {tip}
    </p>
  );
}

export function LoadingScreen({ look, gameName, connecting, framed, children }: { look: LoadingLookOf; gameName: string; /** Shows the text and what moves. */ connecting?: boolean; /** Inside a page, not over the window. */ framed?: boolean; children?: ReactNode }) {
  const { front, style, cover } = look;
  const l = front.loading ?? {};
  const theme = front.theme ?? {};
  const realms = !!front.hub?.enabled;
  const home = front.hub?.backgrounds?.home;
  // The screen's own picture, then the front end's, as players see it next.
  const own = !!(l.backgroundAssetId || l.scene || l.backgroundColor);
  const asset = l.backgroundAssetId ?? (own ? undefined : realms ? home?.imageAssetId : theme.backgroundAssetId);
  const scene = asset ? undefined : (sceneUrl(l.scene) ?? (!own && realms ? (sceneUrl(home?.scene) ?? sceneUrl(style?.backgrounds.home ?? USUAL.home)) : undefined));
  const picture = asset ? assetUrl(asset) : scene;
  const fit = l.backgroundAssetId ? (l.backgroundFit ?? "cover") : realms ? "cover" : (theme.backgroundFit ?? "cover");
  const backdrop = l.backdrop ?? (realms ? undefined : theme.backdrop);
  const logo = l.logoAssetId ?? theme.logoAssetId;
  const vars: Record<string, string> = realms ? { ...(styleVars(style) as Record<string, string>) } : {};
  if (l.backgroundColor) vars["--loading-bg"] = l.backgroundColor;
  if (l.textColor) vars["--loading-text"] = l.textColor;
  if (l.accentColor) vars["--loading-accent"] = l.accentColor;
  const back: CSSProperties = picture ? { backgroundImage: `url("${picture}")`, backgroundSize: fit === "tile" ? "auto" : fit, backgroundRepeat: fit === "tile" ? "repeat" : "no-repeat" } : {};
  const sign = l.sign ?? "bar";
  const tips = l.tips ?? [];
  return (
    <FrontRoot front={front} className={`loading-root${framed ? " framed" : ""}${realms ? " realms" : ""}`}>
      <div className={`loading-stage at-${connecting ? (l.place ?? "center") : "center"}${picture ? " pictured" : ""}`} style={vars as CSSProperties}>
        {picture && <div className={`loading-back${motionOn() && fit === "cover" && !backdrop?.motion ? " slow" : ""}`} style={back} aria-hidden />}
        <BackdropView value={backdrop} assetId={asset ?? undefined} scene={scene} fit={fit} />
        <div className="loading-shade" aria-hidden />
        <div className="loading-content">
          {logo ? <img className="loading-logo" src={assetUrl(logo) ?? undefined} alt={gameName} /> : cover && <img className="loading-cover" src={cover} alt="" />}
          {connecting && !logo && <h1 className="loading-name">{gameName}</h1>}
          {connecting && (
            <>
              <p className="loading-text" role="status">
                {l.text || "Connecting to server…"}
              </p>
              {sign !== "none" && (
                <div className={`loading-sign ${sign}`} aria-hidden>
                  <i />
                  <i />
                  <i />
                </div>
              )}
              {tips.length > 0 && <Tips tips={tips} />}
            </>
          )}
          {children}
        </div>
      </div>
    </FrontRoot>
  );
}
