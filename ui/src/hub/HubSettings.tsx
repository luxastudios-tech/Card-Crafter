// What a creator can change about the ready-drawn front end: the picture
// behind each tab, which tabs players see, and the way to everything else.
import { useState } from "react";
import { Link } from "react-router-dom";
import type { Asset, FrontEnd } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { HUB_TABS, hubOf } from "./model";
import { backingUrl, SCENES, USUAL } from "./scenes";
import type { Backing, Hub, HubTab } from "./types";

const TABS: { id: HubTab; name: string }[] = [HUB_TABS[0], { id: "play", name: "Play" }, ...HUB_TABS.slice(1)];
/** Without these two a player could not play. */
const ALWAYS: HubTab[] = ["home", "play"];
const CONTENT: { to: string; name: string; what: string }[] = [
  { to: "/popups", name: "Pop-ups", what: "the banners on Home" },
  { to: "/events", name: "Events", what: "events, daily gifts and the reward track" },
  { to: "/front-end?tab=gifts", name: "Daily gifts page", what: "how the page with the gifts looks" },
  { to: "/shop", name: "Shop", what: "what is sold" },
  { to: "/rewards", name: "Rewards", what: "quests, currencies, icons, sleeves and titles" },
  { to: "/campaigns", name: "Campaigns", what: "the stories on Play" },
  { to: "/ai-opponents", name: "AI Opponents", what: "who can be picked against the computer" },
];

/** Saved without what is not set. */
export function tidyHub(h: Hub): Hub {
  const backgrounds = Object.fromEntries(Object.entries(h.backgrounds ?? {}).filter(([, b]) => b?.scene || b?.imageAssetId));
  return { ...(h.enabled ? { enabled: true } : {}), ...(Object.keys(backgrounds).length ? { backgrounds } : {}), ...(h.hidden?.length ? { hidden: h.hidden } : {}) };
}

export function HubSettings({ front, images, onChange }: { front: FrontEnd; images: Asset[]; onChange: (f: FrontEnd) => void }) {
  const hub = hubOf(front);
  const [tab, setTab] = useState<HubTab>("home");
  const set = (patch: Partial<Hub>) => onChange({ ...front, hub: tidyHub({ ...hub, ...patch }) });
  const back = hub.backgrounds?.[tab];
  const setBack = (b: Backing | undefined) => set({ backgrounds: { ...hub.backgrounds, [tab]: b } });
  const shown = !hub.hidden?.includes(tab);
  return (
    <section className="panel stack" aria-label="Realms screens">
      <h3>Realms</h3>
      <p>These screens draw themselves from your game: Home, Play, Shop, Decks, Packs, Events and Profile. A tab your game has nothing for stays away by itself.</p>
      <div className="hub-settings">
        <div className="hub-settings-tabs" role="group" aria-label="Screens">
          {TABS.map((t) => (
            <button key={t.id} type="button" aria-pressed={t.id === tab} onClick={() => setTab(t.id)}>
              <i style={{ backgroundImage: `url("${backingUrl(hub.backgrounds?.[t.id], USUAL[t.id])}")` }} />
              <span>{t.name}</span>
              {hub.hidden?.includes(t.id) && <small>Hidden</small>}
            </button>
          ))}
        </div>
        <div className="stack">
          <h4>{TABS.find((t) => t.id === tab)!.name}</h4>
          <div className="popups-scenes" role="group" aria-label="Background">
            {SCENES.map((s) => (
              <button key={s.id} type="button" aria-label={s.name} title={s.name} aria-pressed={!back?.imageAssetId && (back?.scene ?? USUAL[tab]) === s.id} style={{ backgroundImage: `url("${s.url}")` }} onClick={() => setBack(s.id === USUAL[tab] ? undefined : { scene: s.id })} />
            ))}
          </div>
          <label>
            Your own picture
            <ImageSelect label="Background picture" kind="backgrounds" value={back?.imageAssetId ?? null} images={images} emptyLabel="None" onChange={(id) => setBack(id ? { imageAssetId: id } : undefined)} />
          </label>
          {!ALWAYS.includes(tab) && (
            <label className="check">
              <input type="checkbox" checked={shown} onChange={(e) => set({ hidden: e.target.checked ? hub.hidden?.filter((x) => x !== tab) : [...(hub.hidden ?? []), tab] })} />
              Players see this tab
            </label>
          )}
        </div>
        <div className="stack tight">
          <h4>What the screens show</h4>
          {CONTENT.map((c) => (
            <span key={c.to}>
              <Link to={c.to}>{c.name}</Link>: {c.what}
            </span>
          ))}
        </div>
      </div>
    </section>
  );
}
