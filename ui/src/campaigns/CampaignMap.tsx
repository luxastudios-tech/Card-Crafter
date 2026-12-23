// A campaign's map: the creator's picture, the paths and the stops. Homebrew
// Player and the studio both draw it here; the studio adds handles on top.
import { useMemo, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { FrontEnd } from "../api/types";
import { FrontRoot, ScreenView, type FrontHost } from "../frontend/ScreenRenderer";
import { STOP_ICONS, stopType } from "./model";
import type { Campaign, CampaignView, Stop, StopState } from "./types";

/** A screen is 16 to 9; paths are drawn on this so they are not stretched. */
const W = 1600;
const H = 900;

const STATE_WORDS: Record<StopState, string> = { hidden: "hidden", locked: "locked", open: "open", done: "done" };

export function Paths({ campaign, view, all }: { campaign: Campaign; view?: CampaignView; /** The studio: also those that lead to secret stops. */ all?: boolean }) {
  const look = campaign.paths ?? { style: "solid" };
  const stops = campaign.stops ?? [];
  const state = new Map(view?.stops.map((s) => [s.id, s]));
  if (look.style === "hidden" && !all) return null;
  const w = ((look.width ?? 0.8) / 100) * H;
  return (
    <svg className="camp-paths" viewBox={`0 0 ${W} ${H}`} aria-hidden>
      {stops.flatMap((to) =>
        (to.after ?? []).map((a, i) => {
          const from = stops.find((s) => s.id === a.stop);
          if (!from) return null;
          const target = state.get(to.id)?.state;
          if (view && (target === "hidden" || state.get(from.id)?.state === "hidden")) return null;
          const [x1, y1, x2, y2] = [(from.x / 100) * W, (from.y / 100) * H, (to.x / 100) * W, (to.y / 100) * H];
          // A gentle bend, always to the same side.
          const bend = Math.min(60, Math.hypot(x2 - x1, y2 - y1) * 0.12);
          const len = Math.hypot(x2 - x1, y2 - y1) || 1;
          const [mx, my] = [(x1 + x2) / 2 + ((y2 - y1) / len) * bend, (y1 + y2) / 2 - ((x2 - x1) / len) * bend];
          const walked = !view || (state.get(from.id)?.state === "done" && target !== "locked" && (!a.option || state.get(from.id)?.chosen === a.option));
          const dash = look.style === "dashed" ? `${w * 3} ${w * 2}` : look.style === "dotted" ? `0.1 ${w * 2.2}` : undefined;
          return (
            <g key={`${to.id}-${i}`} className={walked ? "walked" : "ahead"} opacity={look.style === "hidden" ? 0.35 : undefined}>
              <path d={`M${x1} ${y1} Q${mx} ${my} ${x2} ${y2}`} strokeWidth={w * 1.7} className="edge" strokeDasharray={dash} />
              <path d={`M${x1} ${y1} Q${mx} ${my} ${x2} ${y2}`} strokeWidth={w} stroke={look.color ?? "#f3e6c8"} strokeDasharray={dash} />
            </g>
          );
        }),
      )}
    </svg>
  );
}

export function StopFace({ stop, state = "open" }: { stop: Stop; state?: StopState }) {
  return (
    <span className="camp-stop-face" style={{ "--stop": stop.color ?? "#3a5fa8" } as CSSProperties}>
      {stop.iconAssetId ? (
        <img src={assetUrl(stop.iconAssetId)} alt="" draggable={false} />
      ) : (
        <svg viewBox="0 0 24 24" aria-hidden>
          <path d={STOP_ICONS[stop.does.type]} />
        </svg>
      )}
      {state === "done" && (
        <svg className="camp-mark" viewBox="0 0 24 24" aria-hidden>
          <path d="M5 13l4 4L19 7" />
        </svg>
      )}
      {state === "locked" && (
        <svg className="camp-mark" viewBox="0 0 24 24" aria-hidden>
          <path d="M7 11h10v8H7Z M9 11V8a3 3 0 0 1 6 0v3" />
        </svg>
      )}
    </span>
  );
}

export const stopStyle = (s: Stop): CSSProperties => ({ left: `${s.x}%`, top: `${s.y}%`, width: `${s.size}cqh`, fontSize: `${Math.max(1.8, s.size * 0.24)}cqh` });

/** The stops as players see and click them. */
export function MapStops({ campaign, view, onEnter }: { campaign: Campaign; view: CampaignView; onEnter?: (id: string) => void }) {
  const state = new Map(view.stops.map((s) => [s.id, s]));
  return (
    <ul className="camp-stops" aria-label="Stops">
      {(campaign.stops ?? []).map((s) => {
        const v = state.get(s.id);
        if (!v || v.state === "hidden") return null;
        return (
          <li key={s.id} style={stopStyle(s)}>
            <button
              type="button"
              className={`camp-stop ${v.state}${view.fighting === s.id ? " fighting" : ""}`}
              disabled={v.state === "locked" || !onEnter}
              aria-label={`${s.name}: ${stopType(s.does.type).label.toLowerCase()}, ${view.fighting === s.id ? "in the middle of the battle" : STATE_WORDS[v.state]}`}
              onClick={() => onEnter?.(s.id)}
            >
              <StopFace stop={s} state={v.state} />
              <span className="camp-stop-name">{s.name}</span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

export function CampaignMap({ campaign, view, front, host, onEnter, children }: { campaign: Campaign; view: CampaignView; front: FrontEnd; host: FrontHost; onEnter?: (id: string) => void; children?: ReactNode }) {
  const overlay = (
    <>
      <Paths campaign={campaign} view={view} />
      <MapStops campaign={campaign} view={view} onEnter={onEnter} />
      {children}
    </>
  );
  const screen = useMemo(() => ({ ...campaign.map, name: campaign.name }), [campaign.map, campaign.name]);
  return (
    <FrontRoot front={front} className="camp-root">
      <ScreenView screen={screen} front={front} host={host} overlay={overlay} />
    </FrontRoot>
  );
}
