// A game's front end as players use it: the creator's screens, and the
// built-in screens (play, decks, packs, collection, profile, settings) in
// the game's theme, with Back. Homebrew Player shows it; the Front End tab
// previews it with a test profile and the Pack test collection.
import { applyStyle } from "../render/gameStyle";
import { Fragment, useContext, useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { assetUrl, errorMessage } from "../api/client";
import { outlineLook } from "../progression/goals";
import type { Card, CardOwnership, FrontAction, FrontEnd, PlayerProfile, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { animationsEnabled, setAnimationsEnabled } from "../vfx/useTableVisuals";
import { hoverZoomEnabled, setHoverZoomEnabled } from "../table/battle";
import { GameSoundContext, useMusic } from "../audio/useGameSounds";
import { SoundSettingsPanel } from "../audio/SoundSettingsPanel";
import { ExtraSettings } from "./extraSettings";
import { CollectionView } from "./CollectionView";
import type { Transition, TransitionKind } from "./motionTypes";
import { CreditsView } from "./CreditsView";
import { chosenTableLook, collectionEntries, setChosenTableLook, startScreen, hasWayOut } from "./model";
import { motionOn } from "./motion";
import type { HubDriver } from "../hub/driver";
import { HubShell } from "../hub/HubShell";
import { Avatar, FrontButton, FrontRoot, MenuBarView, ScreenView, type FrontHost } from "./ScreenRenderer";
import { keptOut } from "../cards/keptOut";

export type BuiltInPage = "play" | "decks" | "packs" | "limited" | "puzzles" | "tutorial" | "replays" | "collection" | "profile" | "stats" | "goals" | "looks" | "tournaments" | "campaign" | "run" | "shop" | "events" | "gifts" | "tracks" | "unlocks" | "whatsNew" | "settings" | "credits";

/** Pages the Player draws itself. */
export type PlayerPage = Exclude<BuiltInPage, "collection" | "profile" | "settings" | "credits">;

/** `key`: one visit to a page; it stays the same while the page is on its way out. */
type Page = ({ type: "screen"; id: string } | { type: "builtin"; page: BuiltInPage; action: FrontAction }) & { key: number };
type NewPage = { type: "screen"; id: string } | { type: "builtin"; page: BuiltInPage; action: FrontAction };
/** A page that is making room for the next one. */
interface Leaving {
  page: Page;
  kind: TransitionKind;
  ms: number;
  back: boolean;
}

/** The front end changes screens with movement somewhere. */
const hasTransitions = (f: FrontEnd) => [f.transition, ...(f.screens ?? []).map((s) => s.transition), f.gifts?.transition].some((t) => t && t.kind !== "none");

export const PAGE_TITLES: Record<BuiltInPage, string> = {
  play: "Play",
  decks: "Decks",
  packs: "Open packs",
  limited: "Sealed & draft",
  puzzles: "Puzzles",
  tutorial: "Tutorial",
  replays: "Replays",
  collection: "Collection",
  profile: "Profile",
  stats: "Statistics",
  goals: "Achievements and quests",
  looks: "Looks",
  tournaments: "Tournaments",
  campaign: "Campaigns",
  run: "Runs",
  shop: "Shop",
  events: "Events",
  gifts: "Daily gifts",
  tracks: "Reward tracks",
  unlocks: "Codes and Unlock Packs",
  whatsNew: "What's new",
  settings: "Settings",
  credits: "Credits",
};

export interface ShellProps {
  front: FrontEnd;
  snap: SetupSnapshot;
  cards: Card[];
  gameName: string;
  /** Game id (Player) or project id (preview): keys the player's table look choice. */
  gameKey: string;
  profile: PlayerProfile | null;
  saveProfile: (p: PlayerProfile) => Promise<PlayerProfile>;
  ownership: CardOwnership[] | null;
  /** Play, Decks and Open packs: the program's own screens. */
  renderBuiltIn: (page: PlayerPage, action: FrontAction, back: () => void, run: (a: FrontAction) => void) => ReactNode;
  onQuit?: () => void;
  /** Drawn in the top left corner over every page (the Player's way back to its library). */
  corner?: ReactNode;
  /** Play the game's menu music (default true; off in the Front End tab's preview). */
  music?: boolean;
  /** What the ready-drawn screens show and do; they are used when the front end turns them on. */
  hub?: HubDriver;
}

export function FrontEndShell(props: ShellProps) {
  const front = applyStyle(props.front, props.snap.rules.style);
  if (props.hub && front.hub?.enabled)
    return (
      <GameSoundContext.Provider value={props.snap.rules.sound ?? null}>
        <FrontRoot front={front} className="front-shell">
          <HubShell {...props} front={front} hub={props.hub} />
        </FrontRoot>
      </GameSoundContext.Provider>
    );
  return <DesignedShell {...props} />;
}

/** The screens a creator drew. */
function DesignedShell(props: ShellProps) {
  const { snap, cards, gameName } = props;
  const front = applyStyle(props.front, snap.rules.style);
  const first = startScreen(front);
  const [stack, setStack] = useState<Page[]>(first ? [{ type: "screen", id: first.id, key: 0 }] : [{ type: "builtin", page: "play", action: { type: "play" }, key: 0 }]);
  const [leaving, setLeaving] = useState<Leaving | null>(null);
  const [profile, setProfile] = useState<PlayerProfile | null>(props.profile);
  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const page = stack[stack.length - 1];
  useMusic(snap.rules.sound?.menuMusic, props.music !== false);

  const layered = hasTransitions(front);
  useEffect(() => {
    if (!leaving) return;
    const timer = setTimeout(() => setLeaving(null), leaving.ms);
    return () => clearTimeout(timer);
  }, [leaving]);
  /** How this page opens; going back plays the way it opened in reverse. */
  const wayOf = (p: NewPage): Transition | undefined => (p.type === "screen" ? front.screens?.find((s) => s.id === p.id)?.transition : p.page === "gifts" ? front.gifts?.transition : undefined) ?? front.transition;
  const leave = (t: Transition | undefined, goingBack: boolean) => setLeaving(t && t.kind !== "none" && motionOn() ? { page, kind: t.kind, ms: t.ms, back: goingBack } : null);
  const back = () => {
    if (stack.length < 2) return;
    leave(wayOf(page), true);
    // A new visit: the page appears afresh.
    setStack([...stack.slice(0, -2), { ...stack[stack.length - 2], key: page.key + 1 }]);
  };
  const go = (p: NewPage) => {
    leave(wayOf(p), false);
    setStack([...stack.slice(-30), { ...p, key: page.key + 1 }]);
  };
  const run = (a: FrontAction) => {
    switch (a.type) {
      case "screen":
        if (front.screens?.some((s) => s.id === a.screenId)) go({ type: "screen", id: a.screenId });
        return;
      case "back":
        back();
        return;
      case "quit":
        props.onQuit?.();
        return;
      case "play":
      case "decks":
      case "packs":
      case "limited":
      case "puzzles":
      case "tutorial":
      case "replays":
      case "collection":
      case "profile":
      case "stats":
      case "goals":
      case "looks":
      case "tournaments":
      case "campaign":
      case "run":
      case "shop":
      case "events":
      case "gifts":
      case "tracks":
      case "unlocks":
      case "whatsNew":
      case "settings":
      case "credits":
        go({ type: "builtin", page: a.type, action: a });
    }
  };
  const host: FrontHost = { gameName, snap, cards: cardMap, profile, ownership: props.ownership, run };

  const draw = (page: Page): ReactNode => {
    if (page.type === "screen") {
      const screen = front.screens?.find((s) => s.id === page.id) ?? first;
      return screen ? <ScreenView screen={screen} front={front} host={host} /> : null;
    } else {
      let inner: ReactNode;
      if (page.page === "collection") inner = <CollectionView snap={snap} cards={cardMap} ownership={props.ownership} options={front.collection} />;
      else if (page.page === "profile")
        inner = (
          <ProfileEditor
            front={front}
            snap={snap}
            cards={cardMap}
            ownership={props.ownership}
            profile={profile}
            onSave={async (p) => {
              const saved = await props.saveProfile(p);
              setProfile(saved);
              return saved;
            }}
          />
        );
      else if (page.page === "settings") inner = <SettingsView front={front} gameKey={props.gameKey} hasSound={!!snap.rules.sound} />;
      else if (page.page === "credits") inner = <CreditsView snap={snap} cards={cardMap} />;
      else inner = props.renderBuiltIn(page.page, page.action, back, run);
      // The creator drew the whole page; a way back is added if they left it out.
      if (page.page === "gifts" && front.enabled && front.gifts)
        return (
          <div className="front-page gifts-page">
            {!hasWayOut(front.gifts, front) && <FrontButton label="← Back" onClick={back} disabled={stack.length < 2} className="front-back" />}
            {inner}
          </div>
        );
      return (
        <div className="front-page">
          {front.menu?.onBuiltIn && front.menu.items.length > 0 && <MenuBarView menu={front.menu} host={host} front={front} />}
          <div className="front-page-head row">
            <FrontButton label="← Back" onClick={back} disabled={stack.length < 2} className="front-back" />
            <h2 className="heading">{(page.page === "gifts" && snap.rules.live?.login?.name) || PAGE_TITLES[page.page]}</h2>
          </div>
          <div className="front-page-body front-panel">{inner}</div>
        </div>
      );
    }
  };
  const layer = (p: Page, cls: string, out: boolean) => (
    <div key={p.key} className={`fm-page${cls}`} style={leaving ? ({ "--ms": `${leaving.ms}ms` } as CSSProperties) : undefined} aria-hidden={out || undefined} inert={out || undefined}>
      {draw(p)}
    </div>
  );
  const way = leaving ? ` ${leaving.kind}${leaving.back ? " back" : ""}` : "";
  const body = layered ? (
    <div className="fm-pages">
      {leaving && layer(leaving.page, ` leaving${way}`, true)}
      {layer(page, leaving ? ` entering${way}` : "", false)}
    </div>
  ) : (
    <Fragment key={page.key}>{draw(page)}</Fragment>
  );
  return (
    <GameSoundContext.Provider value={snap.rules.sound ?? null}>
      <FrontRoot front={front} className="front-shell">
        {props.corner && <div className="front-shell-corner">{props.corner}</div>}
        {body}
      </FrontRoot>
    </GameSoundContext.Provider>
  );
}

// ------------------------------------------------------------ profile

export function ProfileEditor({
  front,
  snap,
  cards,
  ownership,
  profile,
  onSave,
}: {
  front: FrontEnd;
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  ownership: CardOwnership[] | null;
  profile: PlayerProfile | null;
  onSave: (p: PlayerProfile) => Promise<PlayerProfile>;
}) {
  const o = front.profile ?? {};
  const [draft, setDraft] = useState<PlayerProfile>(profile ?? { name: "" });
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const owned = useMemo(() => {
    const ids = [...cards.values()].filter((c) => !c.deletedAt && !keptOut(c, snap)).map((c) => c.id);
    const have = new Set(collectionEntries(ids, ownership).filter((e) => e.owned).map((e) => e.cardId));
    return [...cards.values()].filter((c) => have.has(c.id)).sort((a, b) => a.name.localeCompare(b.name));
  }, [cards, ownership, snap]);
  const set = (patch: Partial<PlayerProfile>) => {
    setDraft({ ...draft, ...patch });
    setStatus(null);
  };
  if (o.enabled === false) return <p className="muted">This game has no player profiles.</p>;
  const avatars = o.avatarAssetIds ?? [];
  const outlines = (o.outlineIds ?? []).flatMap((id) => outlineLook(snap.rules, id) ?? []);
  const fav = draft.favoriteCardId ? cards.get(draft.favoriteCardId) : undefined;
  return (
    <div className="stack front-profile" aria-label="Profile">
      <div className="row front-profile-head">
        <Avatar profile={draft} host={{ cards, snap }} size="96px" />
        <div className="stack">
          <label>
            Your name
            <input aria-label="Your name" maxLength={40} value={draft.name} placeholder="Player" onChange={(e) => set({ name: e.target.value })} />
          </label>
          {(o.titles?.length ?? 0) > 0 && (
            <label>
              Title
              <select aria-label="Title" value={draft.title ?? ""} onChange={(e) => set({ title: e.target.value || undefined })}>
                <option value="">No title</option>
                {o.titles!.map((t) => (
                  <option key={t} value={t.trim()}>
                    {t}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
      </div>
      {(avatars.length > 0 || o.cardAvatars !== false) && (
        <section className="stack" aria-label="Avatar">
          <h3>Avatar</h3>
          {avatars.length > 0 && (
            <ul className="front-avatar-choices" aria-label="Avatars">
              {avatars.map((a) => (
                <li key={a}>
                  <button type="button" aria-pressed={draft.avatarAssetId === a} aria-label="Pick this avatar" onClick={() => set({ avatarAssetId: a, avatarCardId: undefined })}>
                    <img src={assetUrl(a)} alt="" />
                  </button>
                </li>
              ))}
            </ul>
          )}
          {o.cardAvatars !== false && (
            <label>
              A card you have
              <select aria-label="Card avatar" value={draft.avatarCardId ?? ""} onChange={(e) => set({ avatarCardId: e.target.value || undefined, avatarAssetId: e.target.value ? undefined : draft.avatarAssetId })}>
                <option value="">None</option>
                {owned.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          {(draft.avatarAssetId || draft.avatarCardId) && (
            <button type="button" className="link" onClick={() => set({ avatarAssetId: undefined, avatarCardId: undefined })}>
              No avatar
            </button>
          )}
        </section>
      )}
      {outlines.length > 0 && (
        <section className="stack" aria-label="Outline">
          <h3>Outline</h3>
          <ul className="front-avatar-choices front-outline-choices" aria-label="Outlines">
            {[undefined, ...outlines].map((l) => (
              <li key={l?.id ?? ""}>
                <button type="button" aria-pressed={(draft.outlineId ?? undefined) === l?.id} aria-label={l?.name ?? "No outline"} title={l?.name ?? "No outline"} onClick={() => set({ outlineId: l?.id })}>
                  <Avatar profile={{ ...draft, outlineId: l?.id }} host={{ cards, snap }} size="56px" />
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      {o.favoriteCard && (
        <section className="stack" aria-label="Favorite card">
          <h3>Favorite card</h3>
          <select aria-label="Favorite card" value={draft.favoriteCardId ?? ""} onChange={(e) => set({ favoriteCardId: e.target.value || undefined })}>
            <option value="">None</option>
            {owned.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
          {fav && (
            <div className="front-favorite">
              <CardFace card={fav} snap={snap} />
            </div>
          )}
        </section>
      )}
      <div className="row">
        <FrontButton
          label="Save profile"
          onClick={() =>
            void onSave(draft)
              .then((p) => {
                setDraft(p);
                setStatus({ kind: "success", text: "Profile saved." });
              })
              .catch((e) => setStatus({ kind: "error", text: errorMessage(e) }))
          }
        />
      </div>
      {status && <Notice kind={status.kind}>{status.text}</Notice>}
    </div>
  );
}

// ------------------------------------------------------------ settings

export function SettingsView({ front, gameKey, hasSound = false }: { front: FrontEnd; gameKey: string; hasSound?: boolean }) {
  const o = front.settings ?? {};
  const [anim, setAnim] = useState(animationsEnabled);
  const [zoom, setZoom] = useState(hoverZoomEnabled);
  const [look, setLook] = useState(() => chosenTableLook(gameKey) ?? "");
  const looks = front.tableLooks ?? [];
  const extra = useContext(ExtraSettings);
  const any = !!extra || hasSound || o.animations !== false || o.hoverZoom !== false || (o.tableLook !== false && looks.length > 0);
  return (
    <div className="stack" aria-label="Settings">
      {!any && <p className="muted">This game has no settings to change.</p>}
      {hasSound && <SoundSettingsPanel />}
      {o.animations !== false && (
        <label className="check">
          <input
            type="checkbox"
            checked={anim}
            onChange={(e) => {
              setAnimationsEnabled(e.target.checked);
              setAnim(e.target.checked);
            }}
          />
          Animations
        </label>
      )}
      {o.hoverZoom !== false && (
        <label className="check">
          <input
            type="checkbox"
            checked={zoom}
            onChange={(e) => {
              setHoverZoomEnabled(e.target.checked);
              setZoom(e.target.checked);
            }}
          />
          Enlarge cards the pointer rests on
        </label>
      )}
      {o.tableLook !== false && looks.length > 0 && (
        <label>
          Table
          <select
            aria-label="Table look"
            value={look}
            onChange={(e) => {
              setChosenTableLook(gameKey, e.target.value || null);
              setLook(e.target.value);
            }}
          >
            <option value="">Standard table</option>
            {looks.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {extra}
    </div>
  );
}
