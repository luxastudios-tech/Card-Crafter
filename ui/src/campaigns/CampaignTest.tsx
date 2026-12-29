// The studio's Test tab: play a campaign from any stop, with money that never
// runs out. The journey is kept on this computer only.
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, Deck, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { PlayTable } from "../routes/GameTable";
import { CampaignPlay } from "./CampaignPlay";
import type { Campaign, CampaignView, Journey, Tested } from "./types";

export function CampaignTest({ projectId, campaign, snap, cards, decks, host, at }: { projectId: string; campaign: Campaign; snap: SetupSnapshot; cards: Card[]; decks: Deck[]; host: FrontHost; at: string | null }) {
  const key = `campaign-test:${projectId}:${campaign.id}`;
  const [journey, setJourney] = useState<Journey>(() => {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "{}") as Journey;
    } catch {
      return {};
    }
  });
  const [view, setView] = useState<CampaignView | null>(null);
  const [stop, setStop] = useState(at);
  const [playing, setPlaying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const keep = useCallback(
    (t: Tested) => {
      setJourney(t.journey);
      setView(t.view);
      localStorage.setItem(key, JSON.stringify(t.journey));
      return t;
    },
    [key],
  );
  useEffect(() => {
    api
      .testCampaign(campaign.id, journey, null)
      .then(keep)
      // A journey from an older version of the campaign: begin again.
      .catch(() => api.testCampaign(campaign.id, {}, null).then(keep))
      .catch((e) => setError(errorMessage(e)));
    // Once, with the journey as it was left.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [campaign.id]);
  const options = useMemo(() => decks.map((d) => ({ id: d.id, name: d.name, formatId: d.formatId, secondary: d.kind === "secondary" })), [decks]);

  if (error) return <Notice kind="error">{error}</Notice>;
  if (!view) return <p className="muted">Loading…</p>;
  if (playing)
    return (
      <div className="stack">
        <div className="way-back">
          <button type="button" className="small" onClick={() => setPlaying(false)}>
            ← {campaign.name}
          </button>
        </div>
        <PlayTable
          projectId={projectId}
          player
          header={<span />}
          staged
          onLeave={() => setPlaying(false)}
          afterMatch={async () => {
            const was = view.stops.find((s) => s.id === journey.fight?.stop);
            const t = keep(await api.testCampaignFought(campaign.id, journey));
            const now = t.view.stops.find((s) => s.id === was?.id);
            setStop(null);
            if (!was || !now) return null;
            return now.state === "done" ? "The battle is won. The way on is open." : "The battle is not won. The player can try again.";
          }}
        />
      </div>
    );
  return (
    <>
      <p className="small muted">Any stop can be entered here, and everything can be paid. Nothing you do changes the project.</p>
      <CampaignPlay
        key={stop ?? "map"}
        campaign={campaign}
        view={view}
        onView={setView}
        snap={snap}
        cards={cards}
        host={host}
        decks={options}
        at={stop}
        testing
        driver={{
          step: async (s) => keep(await api.testCampaign(campaign.id, journey, s)),
          open: async (pack, count) => {
            const o = await api.testCampaignOpen(campaign.id, journey, pack, count);
            keep({ view: o.view, journey: o.journey!, got: [] });
            return o;
          },
          fight: async (id, deck) => {
            const b = await api.testCampaignBattle(campaign.id, journey, id, deck);
            setJourney(b.journey);
            localStorage.setItem(key, JSON.stringify(b.journey));
            setPlaying(true);
          },
        }}
      />
    </>
  );
}
