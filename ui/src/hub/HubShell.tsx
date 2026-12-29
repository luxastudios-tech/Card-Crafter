// The ready-drawn front end ("Realms"): Home, Play, Shop, Decks, Packs,
// Events and Profile, drawn from what the game has. Everything else a game
// offers opens in a frame of the same look. See docs/front-end.md.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { assetUrl, errorMessage } from "../api/client";
import type { Card, FrontAction, PlayerProfile } from "../api/types";
import { useMusic } from "../audio/useGameSounds";
import { CollectionView } from "../frontend/CollectionView";
import { CreditsView } from "../frontend/CreditsView";
import { PAGE_TITLES, type BuiltInPage, type PlayerPage, type ShellProps } from "../frontend/FrontEndShell";
import { motionOn } from "../frontend/motion";
import { actionAvailable } from "../frontend/model";
import { ScreenView } from "../frontend/ScreenRenderer";
import { hasUnlocks } from "../live/model";
import { waitingPacks } from "../live/unlocks";
import { cardRarity } from "../packs/model";
import { currencies } from "../progression/goals";
import { onNews } from "../progression/NewsToasts";
import { Arrow, Coin, Cta, cx, HubCard, Me, num } from "./bits";
import { Ask } from "./Ask";
import { BuyDialog } from "./BuyDialog";
import { HUB_HEAD as HEAD, HubContext, type Hub, type HubPlace } from "./context";
import { Decks } from "./Decks";
import type { HubData, HubDriver, HubMatch } from "./driver";
import { Events } from "./Events";
import { goodsOf, purse, type Good } from "./goods";
import { Home } from "./Home";
import { HUB_TABS, hubOf } from "./model";
import { Packs } from "./Packs";
import { Play } from "./Play";
import { Profile } from "./Profile";
import { EmblemMark, StyledGame, useHubStyle } from "./Styled";
import { styleClass, styleVars } from "./styles";
import { backingUrl, USUAL } from "./scenes";
import { useSize } from "./Scaled";
import { Shop } from "./Shop";
import type { HubTab } from "./types";
import { onTrack } from "./ways";

/** The design's size: never lower than this, and never narrower. */
const DESIGN = { width: 1700, height: 1080 };

const ICONS: Record<string, string> = {
  home: "M4 17L18 5l14 12v14H22v-9h-8v9H4z",
  profile: "M18 4a7 7 0 1 1 0 14 7 7 0 0 1 0-14zM5 32c1-8 6-12 13-12s12 4 13 12z",
  decks: "M5 9l13-4 3 1v23l-3 2-13-4zM23 7l8 3v18l-8 3z",
  packs: "M8 4h20v4H8zM9 10h18v16H9zm9 2l1.6 4.4 4.4 1.6-4.4 1.6L18 24l-1.6-4.4L12 18l4.4-1.6zM8 28h20v4H8z",
  shop: "M12 11a6 6 0 0 1 12 0h6l2 21H4l2-21zm3 0h6a3 3 0 0 0-6 0z",
  events: "M18 3l4 10 11 1-8 7 3 11-10-6-10 6 3-11-8-7 11-1z",
};

type View = { type: "tab"; tab: HubTab; place?: HubPlace } | { type: "page"; page: BuiltInPage; action: FrontAction; at?: string } | { type: "table"; match: HubMatch | null } | { type: "screen"; id: string };

/** The tabs this game has something for, and the creator did not hide. */
export function tabsOf(p: Pick<ShellProps, "front" | "snap">): HubTab[] {
  const r = p.snap.rules;
  const hidden = new Set(hubOf(p.front).hidden);
  const live = (r.live?.events?.length ?? 0) + (r.live?.tracks?.length ?? 0) + (r.live?.login?.enabled ? 1 : 0) + (hasUnlocks(r) ? 1 : 0) + (r.progression?.tournaments?.length ?? 0) + (r.campaigns?.runs?.length ?? 0);
  const there: Partial<Record<HubTab, boolean>> = {
    packs: !!r.packs?.enabled && (r.packs.packs ?? []).some((x) => !x.campaignOnly),
    shop: (!!r.packs?.enabled && !!r.packs.shop?.enabled) || (r.campaigns?.shops ?? []).some((s) => !s.campaign) || (r.progression?.looks ?? []).some((l) => l.price),
    events: live > 0,
  };
  return HUB_TABS.map((t) => t.id).filter((t) => t === "home" || (there[t] !== false && !hidden.has(t)));
}

/** Where an action of a button leads: a tab, or a page of its own. */
export function placeOf(a: FrontAction, tabs: HubTab[]): { tab: HubTab; place?: HubPlace } | null {
  const to = (tab: HubTab, at?: string) => (tab === "play" || tabs.includes(tab) ? { tab, ...(at ? { place: { at } } : {}) } : null);
  switch (a.type) {
    case "play":
      return to("play", a.mode === "hotseat" ? "split" : a.mode === "computer" ? (a.opponent ? `opp:${a.opponent}` : "computer") : undefined);
    case "shop":
      return to("shop");
    case "decks":
      return to("decks");
    case "collection":
      return to("decks", "cards");
    case "packs":
      return to("packs", a.packs?.[0]);
    case "events":
      return to("events");
    case "tracks":
      return to("events", "tracks");
    case "gifts":
      return to("events", "gifts");
    case "unlocks":
      return to("events", "unlocks");
    case "tournaments":
      return to("events", "tournaments");
    case "run":
      return a.run ? null : to("events", "runs");
    case "campaign":
      return a.campaign ? null : to("play", "campaign");
    case "profile":
      return to("profile");
    case "looks":
      return to("profile", "icon");
    case "settings":
      return to("profile", "settings");
    case "goals":
      return to("profile", "goals");
    default:
      return null;
  }
}

export function HubShell(props: ShellProps & { hub: HubDriver }) {
  const { front, snap, hub: driver } = props;
  const style = useHubStyle(snap, props.cards, front);
  const scenes = style?.backgrounds ?? USUAL;
  const vars = styleVars(style);
  const [ref, size] = useSize<HTMLDivElement>();
  const scale = Math.min((size.h || DESIGN.height) / DESIGN.height, (size.w || 1920) / DESIGN.width);
  const stage = { width: (size.w || 1920) / scale, height: (size.h || DESIGN.height) / scale };

  const [data, setData] = useState<HubData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>({ type: "tab", tab: "home" });
  const from = useRef<View>({ type: "tab", tab: "home" });
  const [visit, setVisit] = useState(0);
  const [toast, setToast] = useState("");
  const [busy, setBusy] = useState(false);
  const [buying, setBuying] = useState<{ good: Good; count: number } | null>(null);
  const [asking, setAsking] = useState<HubMatch | null>(null);
  const [zoomed, zoom] = useState<Card | null>(null);
  const [profile, setProfile] = useState<PlayerProfile | null>(props.profile);
  const stored = useRef(props.profile);
  const saves = useRef(0);
  useMusic(snap.rules.sound?.menuMusic, props.music !== false && view.type !== "table");

  const live = useRef(true);
  const load = useCallback(async () => {
    try {
      const d = await driver.load();
      if (live.current) setData(d);
    } catch (e) {
      if (live.current) setError(errorMessage(e));
    }
  }, [driver]);
  // Windows the app opens over the game take the same dark look. The
  // studio's preview is only a part of its page, so nothing changes there.
  const inPreview = !!driver.preview;
  useEffect(() => {
    if (inPreview) return;
    const page = document.documentElement;
    page.dataset.frontEnd = "realms";
    const set = Object.entries((vars ?? {}) as Record<string, string>);
    for (const [k, v] of set) page.style.setProperty(k, v);
    return () => {
      delete page.dataset.frontEnd;
      for (const [k] of set) page.style.removeProperty(k);
    };
  }, [inPreview, vars]);
  useEffect(() => {
    live.current = true;
    void load();
    const stop = onNews(() => void load());
    return () => {
      live.current = false;
      stop();
    };
  }, [load]);
  // Backgrounds are fetched ahead, so changing tabs never shows a dark page.
  const backings = HUB_TABS.map((t) => backingUrl(hubOf(front).backgrounds?.[t.id], scenes[t.id])).join("\n");
  useEffect(() => {
    for (const url of backings.split("\n")) new Image().src = url;
  }, [backings]);
  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(() => setToast(""), 3200);
    return () => clearTimeout(t);
  }, [toast]);

  const cards = useMemo(() => new Map(props.cards.map((c) => [c.id, c])), [props.cards]);
  const tabs = useMemo(() => tabsOf({ front, snap }), [front, snap]);
  const rank = useMemo(() => {
    const at = new Map(snap.rarities.map((r, i) => [r.id, i]));
    return (c: Card) => at.get(cardRarity(c, snap) ?? "") ?? -1;
  }, [snap]);
  const goods = useMemo(() => (data ? goodsOf(snap, data, (id) => cards.get(id)?.name) : []), [snap, data, cards]);

  if (!data)
    return (
      <div ref={ref} className="hub hub-window">
        <p className="hub-wait">{error ?? "Loading…"}</p>
      </div>
    );

  const show = (v: View) => {
    // A page or a match may have changed what the player has.
    if (view.type !== "tab" && v.type === "tab") void load();
    if (v.type === "tab") from.current = v;
    setView(v);
    setVisit((n) => n + 1);
  };
  const home = () => show({ type: "tab", tab: "home" });
  const act: Hub["act"] = async (f, done) => {
    if (busy) return false;
    if (driver.preview) {
      setToast("This is a preview. Press “Try as a player” to do it for real.");
      return false;
    }
    setBusy(true);
    try {
      await f();
      await load();
      if (done) setToast(done);
      return true;
    } catch (e) {
      setToast(errorMessage(e));
      return false;
    } finally {
      setBusy(false);
    }
  };
  /** Back to the tab a page was opened from. */
  const back = () => show(from.current);
  const run: Hub["run"] = (a) => {
    if (a.type === "back") return home();
    if (a.type === "quit") return props.onQuit?.();
    if (a.type === "screen") return front.screens?.some((s) => s.id === a.screenId) ? show({ type: "screen", id: a.screenId }) : undefined;
    if (!actionAvailable(a, snap)) return setToast("There is nothing here yet.");
    const at = placeOf(a, tabs);
    if (at) return show({ type: "tab", ...at });
    show({ type: "page", page: a.type, action: a });
  };
  const hub: Hub = {
    front,
    snap,
    cards,
    gameName: props.gameName,
    gameKey: props.gameKey,
    data,
    driver,
    profile,
    saveProfile: async (p) => {
      // Shown at once, so a change made before this one is stored builds on it.
      const n = ++saves.current;
      setProfile(p);
      try {
        stored.current = await props.saveProfile(p);
      } catch (e) {
        setToast(errorMessage(e));
      }
      if (n === saves.current) setProfile(stored.current);
    },
    goods,
    rank,
    tabs,
    go: (tab, place) => show({ type: "tab", tab, place }),
    run,
    open: (a, at) => show({ type: "page", page: a.type as BuiltInPage, action: a, at }),
    pageAt: view.type === "page" ? view.at : undefined,
    back,
    stage: { ...stage, scale },
    play: (m) => (m && data.match ? setAsking(m) : show({ type: "table", match: m })),
    say: setToast,
    buy: (good, count = 1) => (good.state === "owned" ? setToast(`${good.name} is already yours.`) : good.state === "gone" ? setToast(`${good.name} is sold out for now.`) : setBuying({ good, count })),
    act,
    busy,
    zoom,
  };

  const tab = view.type === "tab" ? view.tab : null;
  const leaveTable = () => show({ type: "tab", tab: "play" });
  const place = view.type === "tab" ? view.place : undefined;
  const screens: Record<HubTab, () => ReactNode> = {
    home: () => <Home />,
    play: () => <Play at={place?.at} deck={place?.deck} />,
    shop: () => <Shop at={place?.at} />,
    decks: () => <Decks at={place?.at} />,
    packs: () => <Packs at={place?.at} />,
    events: () => <Events at={place?.at} />,
    profile: () => <Profile at={place?.at} onQuit={props.onQuit} corner={props.corner} />,
  };
  const page = () => {
    if (view.type !== "page") return null;
    if (view.page === "collection") return <CollectionView snap={snap} cards={cards} ownership={data.packs?.cards ?? props.ownership} options={front.collection} />;
    if (view.page === "credits") return <CreditsView snap={snap} cards={cards} />;
    return props.renderBuiltIn(view.page as PlayerPage, view.action, back, run);
  };
  const framed = view.type !== "tab";

  const header = (
    <header className="hub-head">
      <button type="button" className="hub-name" aria-label={`${props.gameName}, Home`} onClick={home}>
        {front.theme?.logoAssetId ? (
          <img src={assetUrl(front.theme.logoAssetId)} alt="" />
        ) : style ? (
          <EmblemMark style={style} size={54} />
        ) : (
          <svg width="46" height="46" viewBox="0 0 46 46" aria-hidden>
            <path d="M23 1l5 17 17 5-17 5-5 17-5-17-17-5 17-5z" fill="#f0c878" />
            <path d="M23 1v44l-5-17-17-5 17-5z" fill="#a8641f" opacity=".75" />
          </svg>
        )}
        <span className={props.gameName.length > 22 ? "long" : undefined}>{props.gameName}</span>
      </button>
      <nav aria-label="Main">
        {HUB_TABS.filter((t) => tabs.includes(t.id)).map((t) => (
          <button key={t.id} type="button" className={cx("hub-tab", hasNews(t.id, hub) && "new")} aria-current={tab === t.id ? "page" : undefined} onClick={() => hub.go(t.id)}>
            <svg width="36" height="36" viewBox="0 0 36 36" fill="currentColor" fillRule="evenodd" aria-hidden>
              <path d={ICONS[t.id]} />
            </svg>
            {t.name}
          </button>
        ))}
      </nav>
      <div className="hub-purses" aria-label="Your money">
        <Purses />
      </div>
      <button type="button" className="hub-me" aria-label="Open player settings" onClick={() => (tabs.includes("profile") ? hub.go("profile") : show({ type: "page", page: "settings", action: { type: "settings" } }))}>
        <Me size={68} />
        <Level />
      </button>
    </header>
  );

  return (
    <HubContext.Provider value={hub}>
      <StyledGame style={style} snap={snap} cards={props.cards}>
        <div ref={ref} className={cx("hub hub-window", styleClass(style), !motionOn() && "still")} style={{ ...vars, ["--hub-scale" as string]: scale }}>
          {view.type === "tab" && (
            <div className="hub-backdrop">
              <i style={{ backgroundImage: `url("${backingUrl(hubOf(front).backgrounds?.[view.tab], scenes[view.tab])}")` }} className={view.tab === "home" ? "home" : undefined} />
            </div>
          )}
          <div className="hub-stage" style={{ ...stage, ...(framed ? { height: HEAD } : {}), transform: `scale(${scale})` }}>
            {header}
            {view.type === "tab" && (
              <div key={visit} className={`hub-page ${view.tab}`} style={{ top: HEAD }}>
                {screens[view.tab]()}
              </div>
            )}
          </div>
          {framed && (
            <div className="hub-frame" style={{ top: view.type === "table" ? 0 : HEAD * scale }}>
              <div className="hub-frame-head">
                <button type="button" className="hub-back" aria-label="Back" onClick={view.type === "table" ? leaveTable : back}>
                  <Arrow left />
                </button>
                <h1>{view.type === "page" ? (view.page === "gifts" && snap.rules.live?.login?.name) || (view.at === "craft" && "Craft cards") || PAGE_TITLES[view.page] : view.type === "table" ? "Match" : front.screens?.find((s) => s.id === view.id)?.name}</h1>
              </div>
              {view.type === "screen" ? (
                <div className="hub-frame-screen">
                  <ScreenView screen={front.screens!.find((s) => s.id === view.id)!} front={front} host={{ gameName: props.gameName, snap, cards, profile, ownership: data.packs?.cards ?? props.ownership, run }} />
                </div>
              ) : (
                <div className="hub-frame-body front-page-body front-panel">{view.type === "table" ? driver.table(view.match, leaveTable) : page()}</div>
              )}
            </div>
          )}
          {(buying || asking || zoomed || toast) && (
            <div className="hub-over" style={{ ...stage, transform: `scale(${scale})` }}>
              {buying && <BuyDialog good={buying.good} count={buying.count} onClose={() => setBuying(null)} />}
              {asking && (
                <Ask
                  title="Start a new match?"
                  text="You have a match that is not over yet. Starting a new one ends it."
                  yes="End it and start"
                  onNo={() => setAsking(null)}
                  onYes={() => {
                    const m = asking;
                    setAsking(null);
                    void act(driver.endMatch).then((ok) => ok && show({ type: "table", match: m }));
                  }}
                />
              )}
              {zoomed && <CardDialog card={zoomed} onClose={() => zoom(null)} />}
              {toast && (
                <div className="hub-toast" role="status">
                  {toast}
                </div>
              )}
            </div>
          )}
        </div>
      </StyledGame>
    </HubContext.Provider>
  );
}

function Purses() {
  return (
    <HubContext.Consumer>
      {(h) => {
        const known = currencies(h!.snap.rules);
        const earn = h!.data.packs?.earning;
        const points = h!.data.packs?.packsToOpen;
        return (
          <>
            {purse(h!.data)
              .filter((m) => !m.closed)
              .slice(0, 5)
              .map((m) => (
                <span key={m.id} className="hub-purse" title={known.find((c) => c.id === m.id)?.name ?? m.name}>
                  <Coin id={m.id} size={42} />
                  <span>{num(m.amount)}</span>
                </span>
              ))}
            {points != null && earn && (
              <span className="hub-purse" title={earn.name || "Packs to open"}>
                <span className="hub-coin" aria-hidden style={{ fontSize: 28, width: 42, height: 42 }}>
                  {earn.icon || "★"}
                </span>
                <span>{num(points)}</span>
              </span>
            )}
          </>
        );
      }}
    </HubContext.Consumer>
  );
}

/** The step of the reward track the player has reached, on their picture. */
function Level() {
  return (
    <HubContext.Consumer>
      {(h) => {
        const v = h!.data.progress?.live?.tracks[0];
        const t = v && h!.snap.rules.live?.tracks?.find((x) => x.id === v.id);
        return t ? <b title={`Prizes reached on ${t.name}`}>{onTrack(t, v.points).level}</b> : null;
      }}
    </HubContext.Consumer>
  );
}

/** Something waits behind a tab. */
function hasNews(tab: HubTab, h: Hub): boolean {
  if (tab === "packs") return Object.values(h.data.packs?.granted ?? {}).some((n) => n > 0);
  if (tab === "events") return !!h.data.progress?.live?.login?.ready || waitingPacks(h.snap.rules, h.data.progress).length > 0;
  return false;
}

function CardDialog({ card, onClose }: { card: Card; onClose: () => void }) {
  return (
    <HubContext.Consumer>
      {(h) => {
        const good = h!.goods.find((g) => g.buy.type === "item" && g.art.type === "card" && g.art.cardId === card.id && g.state === "sale");
        return (
          <div className="hub-veil" role="dialog" aria-modal="true" aria-label={card.name} onClick={onClose} onKeyDown={(e) => e.key === "Escape" && onClose()}>
            <HubCard card={card} w={560} h={780} />
            <div className="hub-row" onClick={(e) => e.stopPropagation()}>
              <button type="button" className="hub-cta" autoFocus onClick={onClose}>
                Close
              </button>
              {good && (
                <Cta
                  hot
                  onClick={() => {
                    onClose();
                    h!.buy(good);
                  }}
                >
                  Buy a copy
                </Cta>
              )}
            </div>
          </div>
        );
      }}
    </HubContext.Consumer>
  );
}
