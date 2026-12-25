// Beside a campaign's map: how far the player is, where they can go now and
// what waits there.
import { STOP_ICONS, stopType } from "../campaigns/model";
import type { Campaign, CampaignView } from "../campaigns/types";
import { Bar, Cta, Go, rewardsText } from "./bits";
import { useHub } from "./context";

export interface CampaignSideProps {
  campaign: Campaign;
  view: CampaignView;
  /** The stop on the screen now. */
  at: string | null;
  packsLeft: number;
  busy: boolean;
  onEnter: (stop: string) => void;
  onMap: () => void;
  /** The campaign's own deck, if it has one. */
  onDeck?: () => void;
  onPacks: () => void;
  onRestart: () => void;
}

/** More than this many ways to go are left to the map. */
const WAYS = 3;

export function CampaignSide({ campaign, view, at, packsLeft, busy, onEnter, onMap, onDeck, onPacks, onRestart }: CampaignSideProps) {
  const h = useHub();
  const state = new Map(view.stops.map((s) => [s.id, s.state]));
  const seen = (campaign.stops ?? []).filter((s) => state.has(s.id) && state.get(s.id) !== "hidden");
  const done = seen.filter((s) => state.get(s.id) === "done").length;
  // A battle left in the middle comes first.
  const open = seen.filter((s) => state.get(s.id) === "open" || s.id === view.fighting).sort((a, b) => Number(b.id === view.fighting) - Number(a.id === view.fighting));
  const next = open[0];
  return (
    <>
      <div className="side-count">
        <b>
          {done} <small>of {seen.length}</small>
        </b>
        <span>{view.finished ? "The road is behind you" : done === 1 ? "stop done" : "stops done"}</span>
        <Bar part={seen.length ? done / seen.length : 0} height={12} label="Way through the campaign" />
      </div>
      {open.length > 0 && (
        <div className="side-ways">
          <h2 className="hub-sec">{open.length > 1 ? "Where to go" : "Next"}</h2>
          <ul aria-label="Open stops">
            {open.slice(0, WAYS).map((s) => {
              const gives = rewardsText(h, (s.rewards ?? []).map((r) => r.reward));
              return (
                <li key={s.id}>
                  <button type="button" className="side-way" aria-label={`Go to ${s.name}`} aria-current={s.id === at || undefined} onClick={() => onEnter(s.id)}>
                    <i>
                      <svg viewBox="0 0 24 24" aria-hidden>
                        <path d={STOP_ICONS[s.does.type]} />
                      </svg>
                    </i>
                    <span>
                      <b>{s.name}</b>
                      <em>{s.id === view.fighting ? "The battle goes on" : gives || stopType(s.does.type).label}</em>
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      )}
      <span className="hub-space" />
      <div className="side-foot">
        {packsLeft > 0 && (
          <Cta hot onClick={onPacks}>
            Packs to open ({packsLeft})
          </Cta>
        )}
        {onDeck && <Cta onClick={onDeck}>Campaign deck{view.deck && !view.deck.report.valid ? " (not ready)" : ""}</Cta>}
        {at ? (
          <Cta onClick={onMap}>Back to the map</Cta>
        ) : (
          next && (
            <Go small label={`Go on: ${next.name}`} onClick={() => onEnter(next.id)} style={{ height: 88 }}>
              {next.id === view.fighting ? "Fight on" : view.started ? "Continue" : "Begin"}
            </Go>
          )
        )}
        {view.started && (
          <button type="button" className="hub-link" disabled={busy} onClick={onRestart}>
            Start over
          </button>
        )}
      </div>
    </>
  );
}
