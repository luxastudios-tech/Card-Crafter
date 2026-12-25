// The campaigns of a game, to pick one.
import { assetUrl } from "../api/client";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { CampaignMap } from "./CampaignMap";
import { freshView, progressText } from "./model";
import type { Campaign, CampaignView } from "./types";

/** The campaign's picture, else its map. */
export function CampaignCover({ campaign: c, view, host }: { campaign: Campaign; view: CampaignView; host: FrontHost }) {
  return c.imageAssetId ? <img src={assetUrl(c.imageAssetId)} alt="" /> : <CampaignMap campaign={c} view={view} front={host.snap.rules.frontEnd ?? {}} host={{ ...host, designing: true }} />;
}

export function CampaignList({ list, views, host, onOpen }: { list: Campaign[]; views: CampaignView[]; host: FrontHost; onOpen?: (id: string) => void }) {
  return (
    <ul className="camp-list" aria-label="Campaigns">
      {list.map((c) => {
        const v = views.find((x) => x.id === c.id) ?? freshView(c);
        return (
          <li key={c.id} aria-label={c.name}>
            <div className="camp-cover" aria-hidden inert>
              <CampaignCover campaign={c} view={v} host={host} />
            </div>
            <h3>{c.name}</h3>
            {c.description && <p>{c.description}</p>}
            <div className="row">
              <button type="button" className="primary" disabled={!onOpen} aria-label={`${v.started ? "Continue" : "Start"} ${c.name}`} onClick={() => onOpen?.(c.id)}>
                {v.started ? (v.finished ? "Visit again" : "Continue") : "Start"}
              </button>
              <span className="small">{progressText(v)}</span>
            </div>
          </li>
        );
      })}
    </ul>
  );
}
