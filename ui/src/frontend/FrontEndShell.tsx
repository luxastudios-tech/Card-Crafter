// A game's front end as players use it: the creator's screens, and the
// built-in screens (play, decks, packs, collection, profile, settings) in
// the game's theme, with Back. Homebrew Player shows it; the Front End tab
// previews it with a test profile and the Pack test collection.
import { applyStyle } from "../render/gameStyle";
import { useMemo, useState, type ReactNode } from "react";
import { assetUrl, errorMessage } from "../api/client";
import type { Card, CardOwnership, FrontAction, FrontEnd, PlayerProfile, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { animationsEnabled, setAnimationsEnabled } from "../vfx/useTableVisuals";
import { hoverZoomEnabled, setHoverZoomEnabled } from "../table/battle";
import { GameSoundContext, useMusic } from "../audio/useGameSounds";
import { SoundSettingsPanel } from "../audio/SoundSettingsPanel";
import { CollectionView } from "./CollectionView";
import { CreditsView } from "./CreditsView";
import { chosenTableLook, collectionEntries, setChosenTableLook, startScreen } from "./model";
import { Avatar, FrontButton, FrontRoot, MenuBarView, ScreenView, type FrontHost } from "./ScreenRenderer";

export type BuiltInPage = "play" | "decks" | "packs" | "limited" | "puzzles" | "tutorial" | "replays" | "collection" | "profile" | "settings" | "credits";

type Page = { type: "screen"; id: string } | { type: "builtin"; page: BuiltInPage; action: FrontAction };

const PAGE_TITLES: Record<BuiltInPage, string> = {
  play: "Play",
  decks: "Decks",
  packs: "Open packs",
  limited: "Sealed & draft",
  puzzles: "Puzzles",
  tutorial: "Tutorial",
  replays: "Replays",
  collection: "Collection",
  profile: "Profile",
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
  renderBuiltIn: (page: "play" | "decks" | "packs" | "limited" | "puzzles" | "tutorial" | "replays", action: FrontAction, back: () => void) => ReactNode;
  onQuit?: () => void;
  /** Drawn in the top left corner over every page (the Player's way back to its library). */
  corner?: ReactNode;
  /** Play the game's menu music (default true; off in the Front End tab's preview). */
  music?: boolean;
}

export function FrontEndShell(props: ShellProps) {
  const { snap, cards, gameName } = props;
  const front = applyStyle(props.front, snap.rules.style);
  const first = startScreen(front);
  const [stack, setStack] = useState<Page[]>(first ? [{ type: "screen", id: first.id }] : [{ type: "builtin", page: "play", action: { type: "play" } }]);
  const [profile, setProfile] = useState<PlayerProfile | null>(props.profile);
  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const page = stack[stack.length - 1];
  useMusic(snap.rules.sound?.menuMusic, props.music !== false);

  const back = () => setStack((s) => (s.length > 1 ? s.slice(0, -1) : s));
  const go = (p: Page) => setStack((s) => [...s.slice(-30), p]);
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
      case "settings":
      case "credits":
        go({ type: "builtin", page: a.type, action: a });
    }
  };
  const host: FrontHost = { gameName, snap, cards: cardMap, profile, ownership: props.ownership, run };

  let body: ReactNode;
  if (page.type === "screen") {
    const screen = front.screens?.find((s) => s.id === page.id) ?? first;
    body = screen ? <ScreenView screen={screen} front={front} host={host} /> : null;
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
    else inner = props.renderBuiltIn(page.page, page.action, back);
    body = (
      <div className="front-page">
        {front.menu?.onBuiltIn && front.menu.items.length > 0 && <MenuBarView menu={front.menu} host={host} front={front} />}
        <div className="front-page-head row">
          <FrontButton label="← Back" onClick={back} disabled={stack.length < 2} className="front-back" />
          <h2 className="heading">{PAGE_TITLES[page.page]}</h2>
        </div>
        <div className="front-page-body front-panel">{inner}</div>
      </div>
    );
  }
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
    const ids = [...cards.values()].filter((c) => !c.deletedAt).map((c) => c.id);
    const have = new Set(collectionEntries(ids, ownership).filter((e) => e.owned).map((e) => e.cardId));
    return [...cards.values()].filter((c) => have.has(c.id)).sort((a, b) => a.name.localeCompare(b.name));
  }, [cards, ownership]);
  const set = (patch: Partial<PlayerProfile>) => {
    setDraft({ ...draft, ...patch });
    setStatus(null);
  };
  if (o.enabled === false) return <p className="muted">This game has no player profiles.</p>;
  const avatars = o.avatarAssetIds ?? [];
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
  const any = hasSound || o.animations !== false || o.hoverZoom !== false || (o.tableLook !== false && looks.length > 0);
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
          Animations on the table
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
    </div>
  );
}
