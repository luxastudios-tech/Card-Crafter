// What a creator can change about the ready-drawn front end: the picture
// behind each tab, which tabs players see, and the way to everything else.
import { useState } from "react";
import { Link } from "react-router-dom";
import type { Asset, Card, FrontEnd, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { HUB_TABS, hubOf } from "./model";
import { useHubStyle } from "./Styled";
import { AUTO, autoStyle, HUB_STYLES, styleColor } from "./styles";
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
  return { ...(h.enabled ? { enabled: true } : {}), ...(h.style ? { style: h.style } : {}), ...(Object.keys(backgrounds).length ? { backgrounds } : {}), ...(h.hidden?.length ? { hidden: h.hidden } : {}) };
}

/** The first look of these screens, for games made before there were styles, and for those who like it best. */
const FIRST_LOOK = { id: "", name: "First look", about: "How these screens looked before there were styles. Packs, card backs and cards without a picture stay plain.", scene: USUAL.home, colors: ["#0b1722", "#c99849", "#d9531c"] };

function StylePicker({ value, suits, onChange }: { value: string; /** What "Automatic" comes to now. */ suits: string; onChange: (id: string) => void }) {
  const looks = [...HUB_STYLES.map((s) => ({ id: s.id, name: s.name, about: s.about, scene: s.backgrounds.home, colors: ["--night-18", "--metal-71", "--fire-55"].map((c) => styleColor(s, c)) })), FIRST_LOOK];
  const now = looks.find((s) => s.id === suits) ?? looks[0];
  const list = [{ ...now, id: AUTO, name: "Automatic", about: `Goes with the element most of your cards have. Now: ${now.name}.` }, ...looks];
  const picked = list.find((s) => s.id === value) ?? list[0];
  return (
    <div className="stack tight">
      <h4>Style</h4>
      <div className="hub-styles" role="group" aria-label="Style">
        {list.map((s) => (
          <button key={s.id} type="button" aria-pressed={s === picked} title={s.about} onClick={() => onChange(s.id)}>
            <i style={{ backgroundImage: `url("${backingUrl(undefined, s.scene)}")` }}>
              {s.colors.map((c) => (
                <b key={c} style={{ background: c }} />
              ))}
            </i>
            <span>{s.name}</span>
          </button>
        ))}
      </div>
      <p className="small muted">{picked.about} Colors, letters, buttons, pictures and the match table change together. Pictures you chose yourself stay.</p>
    </div>
  );
}

export function HubSettings({ front, snap, cards, images, onChange }: { front: FrontEnd; snap: SetupSnapshot; cards: Card[]; images: Asset[]; onChange: (f: FrontEnd) => void }) {
  const hub = hubOf(front);
  const usual = useHubStyle(snap, cards, front)?.backgrounds ?? USUAL;
  const [tab, setTab] = useState<HubTab>("home");
  const set = (patch: Partial<Hub>) => onChange({ ...front, hub: tidyHub({ ...hub, ...patch }) });
  const back = hub.backgrounds?.[tab];
  const setBack = (b: Backing | undefined) => set({ backgrounds: { ...hub.backgrounds, [tab]: b } });
  const shown = !hub.hidden?.includes(tab);
  return (
    <section className="panel stack" aria-label="Realms screens">
      <h3>Realms</h3>
      <p>These screens draw themselves from your game: Home, Play, Shop, Decks, Packs, Events and Profile. A tab your game has nothing for stays away by itself.</p>
      <StylePicker value={hub.style ?? ""} suits={autoStyle(snap, cards)} onChange={(style) => set({ style })} />
      <div className="hub-settings">
        <div className="hub-settings-tabs" role="group" aria-label="Screens">
          {TABS.map((t) => (
            <button key={t.id} type="button" aria-pressed={t.id === tab} onClick={() => setTab(t.id)}>
              <i style={{ backgroundImage: `url("${backingUrl(hub.backgrounds?.[t.id], usual[t.id])}")` }} />
              <span>{t.name}</span>
              {hub.hidden?.includes(t.id) && <small>Hidden</small>}
            </button>
          ))}
        </div>
        <div className="stack">
          <h4>{TABS.find((t) => t.id === tab)!.name}</h4>
          <div className="popups-scenes" role="group" aria-label="Background">
            {SCENES.map((s) => (
              <button key={s.id} type="button" aria-label={s.name} title={s.name} aria-pressed={!back?.imageAssetId && (back?.scene ?? usual[tab]) === s.id} style={{ backgroundImage: `url("${s.url}")` }} onClick={() => setBack(s.id === usual[tab] ? undefined : { scene: s.id })} />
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
