// Start a campaign from a ready-made map: pick a shape and the land it lies
// in, by sight. It comes filled with the game's own decks and prizes.
import { useMemo, useState } from "react";
import { Modal } from "../components/ui";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { CampaignMap } from "./CampaignMap";
import { SCREEN_PRESETS, freshView, newCampaign, type ScreenPreset } from "./model";
import { currencies } from "../progression/goals";
import { SHAPES, readyCampaign, type GameParts } from "./ready";
import type { Campaign, Shop } from "./types";

export function NewCampaign({ n, game, host, onPick, onClose }: { /** How many there will be, for its name. */ n: number; game: GameParts; host: FrontHost; onPick: (c: Campaign, shops: Shop[]) => void; onClose: () => void }) {
  const [name, setName] = useState(`Campaign ${n}`);
  const [land, setLand] = useState<ScreenPreset>("meadow");
  const made = useMemo(() => SHAPES.map((s) => ({ ...s, ...readyCampaign(s.id, land, "", game) })), [land, game]);
  const decks = game.decks.filter((d) => d.kind !== "secondary").length;
  const pick = (campaign: Campaign, shops: Shop[]) => onPick({ ...campaign, name: name.trim() || `Campaign ${n}` }, shops);
  return (
    <Modal title="New campaign" onClose={onClose}>
      <div className="templates">
        <div className="row wrap">
          <label>
            Name
            <input value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
          </label>
          <div className="look-row" role="group" aria-label="Land">
            {SCREEN_PRESETS.map((p) => (
              <button key={p.id} type="button" className="look-chip" aria-pressed={land === p.id} title={p.name} onClick={() => setLand(p.id)}>
                {p.name.replace(/ \(.*/, "")}
              </button>
            ))}
          </div>
        </div>
        <ul className="template-grid wide" aria-label="Ready-made campaigns">
          {made.map((s) => (
            <li key={s.id}>
              <div className="screen-thumb" aria-hidden onClick={() => pick(s.campaign, s.shops)}>
                <div inert>
                  <CampaignMap campaign={s.campaign} view={{ ...freshView(s.campaign), stops: s.campaign.stops!.map((x) => ({ id: x.id, state: "open" })) }} front={host.snap.rules.frontEnd ?? {}} host={{ ...host, designing: true }} />
                </div>
              </div>
              <button type="button" aria-label={`Use the map ${s.name}`} onClick={() => pick(s.campaign, s.shops)}>
                {s.name}
              </button>
              <p className="small muted">{s.about}</p>
            </li>
          ))}
        </ul>
        <p className="small muted">
          {decks
            ? "The battles use your decks and AI opponents, and the chests and shops your packs, cards and money. Everything can be changed."
            : "Your game has no decks yet, so the battles wait for you to choose one. Everything can be changed."}
          {!currencies(game.snap.rules).length && " Shops need a currency, which your game does not have yet, so a chest stands in their place."}
        </p>
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" onClick={() => pick(newCampaign(n), [])}>
            Start with an empty map
          </button>
        </div>
      </div>
    </Modal>
  );
}
