// The Front End tab: design what players see around the match in Homebrew
// Player (home screen, menus, extra pages, theme, collection, profile,
// settings and extra table looks). The canvas is the real screen renderer;
// handles on top move and resize the selected block. Saves `rules.frontEnd`
// (only that part of the rules).
import { applyStyle, StyleContext } from "../render/gameStyle";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, Navigate, useLocation, useSearchParams } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Asset, Card, FrontAction, FrontEnd, PlayerProfile, Screen, SetupSnapshot } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import { BinderSettings } from "../packs/BinderSettings";
import { ColorInput } from "../setup/controls";
import { useApp } from "../state/AppContext";
import { ButtonStyleEditor, FontSelect, MenuItemsEditor, col } from "../frontend/controls";
import { BackgroundFields } from "../frontend/BlockEditor";
import { ScreenDesigner } from "../frontend/ScreenDesigner";
import { ScreenThumb } from "../frontend/ScreenThumb";
import { TemplateGallery } from "../frontend/TemplateGallery";
import { unreachable } from "../frontend/templates";
import { FrontEndShell, type PlayerPage } from "../frontend/FrontEndShell";
import { cardsCanBeLocked } from "../campaigns/model";
import { LivePreview } from "./Events";
import { RewardsPreview } from "./Rewards";
import { TournamentsPreview } from "../progression/TournamentsView";
import type { PlayerStats } from "../progression/types";
import { WhatsNewPage, changesAsPreview } from "../progression/WhatsNew";
import { BackdropEditor, TransitionEditor } from "../frontend/MotionEditors";
import { newBlock, newScreen, newTableLook, startScreen, withButton, withFrontEnd } from "../frontend/model";
import { FrontRoot, ScreenView, useStoredState, type FrontHost } from "../frontend/ScreenRenderer";
import { CupChoices } from "../hub/Cups";
import { useHubMaybe } from "../hub/HubPage";
import { LoadingDesigner } from "../frontend/LoadingDesigner";
import { GiftsDesigner } from "../live/GiftsDesigner";
import { HubSettings } from "../hub/HubSettings";
import { Statistics } from "../hub/Statistics";
import { studioHub } from "../hub/studioHub";
import { NumberField } from "./TableDesigner";
import { loadTestCollection } from "./PackTest";
import { useUnsaved } from "../studio/unsaved";

const HISTORY = 100;
type Tab = "screens" | "gifts" | "loading" | "theme" | "menu" | "options" | "looks" | "preview";
const TABS: { id: Tab; label: string }[] = [
  { id: "screens", label: "Screens" },
  { id: "gifts", label: "Daily gifts" },
  { id: "loading", label: "Loading screen" },
  { id: "theme", label: "Theme" },
  { id: "menu", label: "Menu bar" },
  { id: "options", label: "Collection, profile and settings" },
  { id: "looks", label: "Table looks" },
  { id: "preview", label: "Preview as player" },
];

export function FrontEndStudio() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [doc, setDoc] = useState<FrontEnd>({});
  const [past, setPast] = useState<FrontEnd[]>([]);
  const [future, setFuture] = useState<FrontEnd[]>([]);
  const [dirty, setDirty] = useState(false);
  useUnsaved(dirty);
  const [tab, setTab] = useState<Tab>("screens");
  // Links from other pages, and from this one, name a tab.
  const [params] = useSearchParams();
  const { key: visit } = useLocation();
  const wanted = TABS.find((t) => t.id === params.get("tab"))?.id;
  useEffect(() => {
    if (wanted) setTab(wanted);
  }, [wanted, visit]);
  const [screenId, setScreenId] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState<Screen | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c, a] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets()]);
      setSnap(s);
      setCards(c);
      setAssets(a);
      return s;
    } catch (e) {
      setError(errorMessage(e));
      return null;
    }
  }, []);

  useEffect(() => {
    if (!project) return;
    void load().then((s) => {
      if (!s) return;
      setDoc(s.rules.frontEnd ?? {});
      setScreenId(startScreen(s.rules.frontEnd)?.id ?? null);
    });
  }, [project, load]);

  // Cards created or changed elsewhere show up when the window comes back.
  useEffect(() => {
    const h = () => void api.listCards({}).then(setCards).catch(() => undefined);
    window.addEventListener("focus", h);
    return () => window.removeEventListener("focus", h);
  }, []);

  useEffect(() => {
    if (!dirty) return;
    const h = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", h);
    return () => window.removeEventListener("beforeunload", h);
  }, [dirty]);

  const commit = useCallback(
    (next: FrontEnd) => {
      setPast((p) => [...p.slice(-HISTORY + 1), doc]);
      setFuture([]);
      setDoc(next);
      setDirty(true);
      setStatus(null);
    },
    [doc],
  );
  const undo = useCallback(() => {
    if (!past.length) return;
    setFuture((f) => [doc, ...f]);
    setDoc(past[past.length - 1]);
    setPast((p) => p.slice(0, -1));
    setDirty(true);
  }, [past, doc]);
  const redo = useCallback(() => {
    if (!future.length) return;
    setPast((p) => [...p, doc]);
    setDoc(future[0]);
    setFuture((f) => f.slice(1));
    setDirty(true);
  }, [future, doc]);

  const screens = doc.screens ?? [];
  const realmsOnly = !!doc.hub?.enabled && !screens.length;
  const screen = screens.find((s) => s.id === screenId) ?? screens[0];

  const setScreen = (id: string, patch: Partial<Screen>, base = doc): FrontEnd => ({ ...base, screens: (base.screens ?? []).map((s) => (s.id === id ? { ...s, ...patch } : s)) });
  const keys = useRef({ undo, redo });
  keys.current = { undo, redo };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
      const k = e.key.toLowerCase();
      if (k === "z") {
        e.preventDefault();
        if (e.shiftKey) keys.current.redo();
        else keys.current.undo();
      } else if (k === "y") {
        e.preventDefault();
        keys.current.redo();
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const [previewProfile, setPreviewProfile] = useStoredState<PlayerProfile>(`front-preview-profile:${project?.summary.id ?? ""}`, { name: "" });
  const [ownership, setOwnership] = useState<FrontHost["ownership"]>(null);
  useEffect(() => {
    if (!project || !snap || !cardsCanBeLocked(snap.rules)) {
      setOwnership(null);
      return;
    }
    void api
      .testPackStatus(loadTestCollection(project.summary.id))
      .then((s) => setOwnership(s.cards))
      .catch(() => setOwnership(null));
  }, [project, snap, tab]);

  // The preview shows unsaved changes through the same pretend player.
  const projectId = project?.summary.id ?? "";
  const sampleHub = useMemo(() => (snap ? studioHub(projectId, snap) : undefined), [projectId, snap]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const images = assets.filter((a) => a.mime.startsWith("image/"));
  // As drawn, with the colors and fonts of the game's style filled in.
  const styled = applyStyle(doc, snap?.rules.style);
  const shownScreen = styled.screens?.find((s) => s.id === screen?.id);
  const gameName = project.summary.name;
  const designHost: FrontHost = { gameName, snap, cards: cardMap, profile: previewProfile, ownership, run: () => {}, designing: true };

  const save = async () => {
    setStatus(null);
    try {
      const latest = await api.getSetup();
      await api.saveRules(withFrontEnd(latest.rules, doc));
      const s = await load();
      if (s) setDoc(s.rules.frontEnd ?? {});
      setDirty(false);
      setStatus({ kind: "success", text: doc.enabled ? "Front end saved. Homebrew Player shows it in the next published version." : "Front end saved. Turn it on to show it in Homebrew Player." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    }
  };

  // ------------------------------------------------------------ properties

  let properties;
  if (screen) {
    const s = screen;
    const set = (patch: Partial<Screen>) => commit(setScreen(s.id, patch));
    properties = (
      <div className="stack" role="group" aria-label="Screen properties">
        <h3>Screen</h3>
        <label>
          Name
          <input aria-label="Screen name" maxLength={60} value={s.name} onChange={(e) => set({ name: e.target.value })} />
        </label>
        <BackgroundFields screen={s} set={set} front={doc} images={images} />
        <TransitionEditor value={s.transition} inherit="As the theme says" onChange={(transition) => set({ transition })} />
        <label className="check">
          <input type="checkbox" checked={!!s.showMenu} onChange={(e) => set({ showMenu: e.target.checked })} />
          Show the menu bar on this screen
        </label>
        {(doc.startScreen || screens[0]?.id) === s.id ? (
          <p className="small muted">The game opens on this screen.</p>
        ) : (
          <button type="button" onClick={() => commit({ ...doc, startScreen: s.id })}>
            Open the game on this screen
          </button>
        )}
        <p className="small muted">Click anything on the screen to change it.</p>
      </div>
    );
  }

  // ------------------------------------------------------------ tabs

  let body;
  if (tab === "screens" || (tab === "menu" && realmsOnly)) {
    const showcase = cards.filter((c) => !c.deletedAt).map((c) => c.id);
    const pickTemplate = (next: FrontEnd) => {
      commit(next);
      setScreenId(startScreen(next)?.id ?? null);
      setPicking(false);
    };
    const gallery = <TemplateGallery front={doc} rules={snap.rules} host={designHost} cards={showcase} onPick={pickTemplate} />;
    const addScreen = () => {
      const s = newScreen(doc, screens.length === 0 ? "Home" : "New screen");
      commit({ ...doc, screens: [...screens, s], startScreen: doc.startScreen || s.id });
      setScreenId(s.id);
    };
    const missing = doc.enabled && screen ? unreachable(doc, snap.rules) : [];
    const hub = !!doc.hub?.enabled;
    const templates = picking && (
      <Modal title="Templates" onClose={() => setPicking(false)}>
        {gallery}
        <div className="modal-actions">
          <button type="button" onClick={() => setPicking(false)}>
            Cancel
          </button>
        </div>
      </Modal>
    );
    const realms = hub && (
      <>
        <HubSettings front={doc} snap={snap} cards={cards} images={images} onChange={commit} />
        <div className="row wrap">
          <button type="button" onClick={() => setPicking(true)}>
            Use another template
          </button>
          <span className="small muted">{screen ? "The screens below are extra: a pop-up's button can open them." : "You can also add screens of your own, for a pop-up's button to open."}</span>
          {!screen && (
            <button type="button" onClick={addScreen}>
              Add a screen
            </button>
          )}
        </div>
      </>
    );
    body = hub && !screen ? (
      <div className="stack">
        {realms}
        {templates}
      </div>
    ) : !screen ? (
      <section className="panel stack" aria-label="Start">
        <h3>Start with a template</h3>
        <p>No screens yet. Pick a look and a layout, then change anything you like.</p>
        {gallery}
        <div>
          <button type="button" onClick={addScreen}>
            Add a screen
          </button>{" "}
          <span className="small muted">to begin with an empty one.</span>
        </div>
      </section>
    ) : (
      <>
        {realms}
        {missing.length > 0 && (
          <Notice>
            No button leads to{" "}
            {missing.map((m) => (
              <button
                key={m.label}
                type="button"
                className="small"
                onClick={() => {
                  commit(withButton(doc, m.label, m.action));
                  setScreenId(startScreen(doc)?.id ?? null);
                }}
              >
                {m.label}: add one
              </button>
            ))}
          </Notice>
        )}
        <ScreenDesigner
          key={screen.id}
          screen={screen}
          onChange={(next) => commit(setScreen(screen.id, next))}
          front={doc}
          snap={snap}
          cards={cards}
          images={images}
          host={designHost}
          fields={properties}
          tools={
            <button type="button" onClick={() => setPicking(true)}>
              Templates
            </button>
          }
          before={
            <aside className="panel stack tight" aria-label="Screens">
              <h3>Screens</h3>
              <ul className="plain-list screens-list">
                {screens.map((s) => (
                  <li key={s.id}>
                    <ScreenThumb screen={s} front={doc} host={designHost} picked={screen.id === s.id} onPick={() => setScreenId(s.id)} />
                    <div className="row">
                      <button type="button" className="link" aria-pressed={screen.id === s.id} onClick={() => setScreenId(s.id)}>
                        {s.name}
                      </button>
                      {(doc.startScreen || screens[0]?.id) === s.id && <span className="muted small"> start</span>}
                      <span className="spacer" />
                      <button type="button" className="icon" aria-label={`Delete ${s.name}`} title="Delete" onClick={() => setRemoving(s)}>
                        ×
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
              <div className="row wrap">
                <button type="button" className="small" onClick={addScreen}>
                  Add a screen
                </button>
                <button
                  type="button"
                  className="small"
                  onClick={() => {
                    const s = { ...structuredClone(screen), id: newScreen(doc).id, name: `${screen.name} copy`.slice(0, 60) };
                    commit({ ...doc, screens: [...screens, s] });
                    setScreenId(s.id);
                  }}
                >
                  Duplicate screen
                </button>
              </div>
            </aside>
          }
        />
        {templates}
      </>
    );
  } else if (tab === "gifts") {
    body = <GiftsDesigner front={doc} snap={snap} cards={cards} images={images} host={designHost} onChange={commit} />;
  } else if (tab === "loading") {
    body = <LoadingDesigner front={doc} snap={snap} cards={cards} gameName={gameName} images={images} onChange={commit} />;
  } else if (tab === "theme") {
    // Realms brings its own colors: only the logo and the fonts are its to
    // take. The rest is for screens of the creator's own.
    const only = realmsOnly;
    const t = doc.theme ?? {};
    const set = (patch: Partial<NonNullable<FrontEnd["theme"]>>) => {
      const next = { ...t, ...patch };
      for (const k of Object.keys(next) as (keyof typeof next)[]) if (next[k] === undefined) delete next[k];
      commit({ ...doc, theme: Object.keys(next).length ? next : undefined });
    };
    body = (
      <div className="grid-2">
        <section className="panel stack" aria-label="Theme">
          <h3>Look</h3>
          {doc.hub?.enabled && <p className="small muted">The Realms screens use the logo and the fonts. {only ? "Their backgrounds are under Screens." : "The colors, background and buttons are for the screens you added."}</p>}
          {!only && (
            <>
              <div className="row wrap">
                <ColorInput label="Background color" value={t.backgroundColor ?? ""} onChange={(v) => set({ backgroundColor: col(v) })} />
                <ColorInput label="Text color" value={t.textColor ?? ""} onChange={(v) => set({ textColor: col(v) })} />
                <ColorInput label="Highlight color" value={t.accentColor ?? ""} onChange={(v) => set({ accentColor: col(v) })} />
              </div>
              <div className="row wrap">
                <ColorInput label="Panel color" value={t.panelColor ?? ""} onChange={(v) => set({ panelColor: col(v) })} />
                <ColorInput label="Panel outline" value={t.panelBorderColor ?? ""} onChange={(v) => set({ panelBorderColor: col(v) })} />
              </div>
              <label>
                Background image
                <ImageSelect label="Theme background" kind="backgrounds" value={t.backgroundAssetId ?? null} images={images} onChange={(id) => set({ backgroundAssetId: id ?? undefined })} />
              </label>
              {t.backgroundAssetId && (
                <label>
                  Fit
                  <select aria-label="Theme background fit" value={t.backgroundFit ?? "cover"} onChange={(e) => set({ backgroundFit: e.target.value as "cover" })}>
                    <option value="cover">Fill the window</option>
                    <option value="contain">Show the whole image</option>
                    <option value="tile">Repeat</option>
                  </select>
                </label>
              )}
            </>
          )}
          <label>
            Logo
            <ImageSelect label="Logo" kind="artwork" value={t.logoAssetId ?? null} images={images} emptyLabel="None (show the game's name)" onChange={(id) => set({ logoAssetId: id ?? undefined })} />
          </label>
          <FontSelect label="Font" value={t.fontAssetId} named={t.namedFont} assets={assets} onChange={(fontAssetId, namedFont) => set({ fontAssetId, namedFont })} />
          <FontSelect label="Heading font" value={t.headingFontAssetId} named={t.namedHeadingFont} assets={assets} onChange={(headingFontAssetId, namedHeadingFont) => set({ headingFontAssetId, namedHeadingFont })} />
          <label>
            Installed font name (used when no font file is chosen)
            <input aria-label="Installed font name" maxLength={60} value={t.fontFamily ?? ""} onChange={(e) => set({ fontFamily: e.target.value || undefined })} />
          </label>
          {!only && (
            <>
              <ButtonStyleEditor value={t.button} onChange={(button) => set({ button })} images={images} title="Buttons" theme />
              <h3>Movement</h3>
              <TransitionEditor value={doc.transition} onChange={(transition) => commit({ ...doc, transition })} />
              <BackdropEditor value={t.backdrop} images={images} hasPicture={!!t.backgroundAssetId} onChange={(backdrop) => set({ backdrop })} />
              <p className="small muted">Players who turn animations off, or whose computer asks for less motion, see everything standing still. Blocks have their own movement on the Screens tab.</p>
            </>
          )}
        </section>
        {!only && (
          <section className="panel stack" aria-label="Theme preview">
            <h3>Preview</h3>
            <FrontRoot front={styled}>
              <ScreenView
                screen={shownScreen ?? { id: "sample", name: "Sample", blocks: [newBlock("title", { id: "s", name: "s" }, doc), { ...newBlock("menu", { id: "s", name: "s" }, doc), id: "menu" }] }}
                front={styled}
                host={designHost}
              />
            </FrontRoot>
          </section>
        )}
      </div>
    );
  } else if (tab === "menu") {
    const m = doc.menu;
    body = (
      <section className="panel stack" aria-label="Menu bar">
        <p className="muted">A row of buttons shown on every screen that turns it on (Screen properties), and on the built-in screens if you like.</p>
        {!m ? (
          <button type="button" onClick={() => commit({ ...doc, menu: { items: [{ label: "Home", action: startScreen(doc) ? { type: "screen", screenId: startScreen(doc)!.id } : { type: "back" } }], onBuiltIn: true } })}>
            Add a menu bar
          </button>
        ) : (
          <>
            <div className="row wrap">
              <label>
                Position
                <select aria-label="Menu bar position" value={m.position ?? "top"} onChange={(e) => commit({ ...doc, menu: { ...m, position: e.target.value as "top" } })}>
                  <option value="top">Top</option>
                  <option value="bottom">Bottom</option>
                  <option value="left">Left side</option>
                </select>
              </label>
              <ColorInput label="Bar color" value={m.color ?? ""} onChange={(v) => commit({ ...doc, menu: { ...m, color: col(v) } })} />
            </div>
            <label className="check">
              <input type="checkbox" checked={!!m.onBuiltIn} onChange={(e) => commit({ ...doc, menu: { ...m, onBuiltIn: e.target.checked } })} />
              Also show it on Play, Decks, Collection, Profile and Settings
            </label>
            <MenuItemsEditor items={m.items} onChange={(items) => commit({ ...doc, menu: { ...m, items } })} front={doc} snap={snap} />
            <button type="button" className="danger" onClick={() => commit({ ...doc, menu: undefined })}>
              Remove the menu bar
            </button>
          </>
        )}
      </section>
    );
  } else if (tab === "options") {
    const c = doc.collection ?? {};
    const p = doc.profile ?? {};
    const st = doc.settings ?? {};
    const setC = (patch: Partial<NonNullable<FrontEnd["collection"]>>) => commit({ ...doc, collection: { ...c, ...patch } });
    const setP = (patch: Partial<NonNullable<FrontEnd["profile"]>>) => commit({ ...doc, profile: { ...p, ...patch } });
    const setS = (patch: Partial<NonNullable<FrontEnd["settings"]>>) => commit({ ...doc, settings: { ...st, ...patch } });
    const titlesText = (p.titles ?? []).join("\n");
    body = (
      <div className="grid-2">
        <section className="panel stack" aria-label="Collection options">
          <h3>Collection</h3>
          <p className="muted small">{cardsCanBeLocked(snap.rules) ? "Cards a player has not found yet are locked." : "This game has no card packs, so every card is unlocked."}</p>
          <label>
            Cards the player does not have
            <select aria-label="Locked cards" value={c.locked ?? "greyed"} onChange={(e) => setC({ locked: e.target.value as "greyed" })}>
              <option value="greyed">Shown faded</option>
              <option value="silhouette">Shown as a card back with the name</option>
              <option value="hidden">Not shown</option>
            </select>
          </label>
          <label className="check">
            <input type="checkbox" checked={c.showCounts ?? true} onChange={(e) => setC({ showCounts: e.target.checked })} />
            Show how many copies the player has
          </label>
          <label className="check">
            <input type="checkbox" checked={c.showCompletion ?? true} onChange={(e) => setC({ showCompletion: e.target.checked })} />
            Show how much of the collection is complete
          </label>
          <NumberField label="Card height (pixels)" value={c.cardSize ?? 180} min={80} max={400} step={10} onChange={(v) => setC({ cardSize: Math.min(400, Math.max(80, v)) })} />
          <BinderSettings value={c.binder} images={images} onChange={(binder) => setC({ binder })} />
        </section>
        <section className="panel stack" aria-label="Profile options">
          <h3>Profile</h3>
          <label className="check">
            <input type="checkbox" checked={p.enabled ?? true} onChange={(e) => setP({ enabled: e.target.checked })} />
            Players have a profile (name and avatar)
          </label>
          <p className="muted small">The name and avatar show on the player badge and at the table. They are kept on the player's computer and will carry over to online play later.</p>
          <div className="stack">
            <span>Avatars to pick from</span>
            <ul className="front-avatar-choices" aria-label="Avatars offered">
              {(p.avatarAssetIds ?? []).map((a) => (
                <li key={a}>
                  <img className="front-avatar-thumb" src={assetUrl(a)} alt="" />
                  <span className="small">{images.find((i) => i.id === a)?.originalFilename ?? "Missing image"}</span>
                  <button type="button" className="small danger" aria-label={`Remove avatar ${images.find((i) => i.id === a)?.originalFilename ?? a}`} onClick={() => setP({ avatarAssetIds: (p.avatarAssetIds ?? []).filter((x) => x !== a) })}>
                    ×
                  </button>
                </li>
              ))}
            </ul>
            <ImageSelect label="Add an avatar" kind="artwork" value={null} images={images.filter((i) => !(p.avatarAssetIds ?? []).includes(i.id))} emptyLabel="Add an avatar…" onChange={(id) => id && setP({ avatarAssetIds: [...(p.avatarAssetIds ?? []), id] })} />
          </div>
          <label className="check">
            <input type="checkbox" checked={p.cardAvatars ?? true} onChange={(e) => setP({ cardAvatars: e.target.checked })} />
            A card the player has can be their avatar
          </label>
          <p className="muted small">Outlines to wear around it are looks: add them on the Rewards screen.</p>
          <label className="check">
            <input type="checkbox" checked={!!p.favoriteCard} onChange={(e) => setP({ favoriteCard: e.target.checked })} />
            Players pick a favorite card
          </label>
          <label>
            Titles players can pick (one per line)
            <textarea
              aria-label="Titles"
              rows={4}
              key={titlesText}
              defaultValue={titlesText}
              onBlur={(e) => {
                const titles = [...new Set(e.target.value.split("\n").map((x) => x.trim()).filter(Boolean))];
                if (titles.join("\n") !== titlesText) setP({ titles: titles.length ? titles : undefined });
              }}
            />
          </label>
        </section>
        <section className="panel stack" aria-label="Settings options">
          <h3>Settings players get</h3>
          <label className="check">
            <input type="checkbox" checked={st.animations ?? true} onChange={(e) => setS({ animations: e.target.checked })} />
            Turn table animations on or off
          </label>
          <label className="check">
            <input type="checkbox" checked={st.hoverZoom ?? true} onChange={(e) => setS({ hoverZoom: e.target.checked })} />
            Turn enlarging cards on or off
          </label>
          <label className="check">
            <input type="checkbox" checked={st.tableLook ?? true} onChange={(e) => setS({ tableLook: e.target.checked })} />
            Pick a table look (when the game has more than one)
          </label>
        </section>
      </div>
    );
  } else if (tab === "looks") {
    const looks = doc.tableLooks ?? [];
    body = (
      <section className="panel stack" aria-label="Table looks">
        <p className="muted">
          The main table is the one in Game setup &gt; Table. Extra looks are other designs of the same table that players can pick in Settings (a different background, playmat, card back or layout). Each is edited in the table designer.
        </p>
        {dirty && looks.length > 0 && <Notice kind="info">Save the front end before opening a new look in the table designer.</Notice>}
        <ul className="plain-list stack">
          {looks.map((l) => (
            <li key={l.id} className="row wrap">
              <input aria-label={`Look name ${l.name}`} maxLength={60} value={l.name} onChange={(e) => commit({ ...doc, tableLooks: looks.map((x) => (x.id === l.id ? { ...x, name: e.target.value } : x)) })} />
              <Link className="button-link" to={`/table-designer?look=${encodeURIComponent(l.id)}`}>
                Open in the table designer
              </Link>
              <button type="button" onClick={() => commit({ ...doc, tableLooks: [...looks, { ...newTableLook(doc, l.table, `${l.name} copy`) }] })}>
                Duplicate
              </button>
              <button type="button" className="danger" onClick={() => commit({ ...doc, tableLooks: looks.filter((x) => x.id !== l.id) })}>
                Delete
              </button>
            </li>
          ))}
        </ul>
        <button type="button" disabled={looks.length >= 12} onClick={() => commit({ ...doc, tableLooks: [...looks, newTableLook(doc, snap.rules.table, `Table look ${looks.length + 1}`)] })}>
          Add a look (a copy of the main table)
        </button>
      </section>
    );
  } else {
    body = (
      <div className="stack">
        <p className="muted small">
          Click through the front end the way a player will. Your profile here is a test profile, and the collection is the one in Pack test. {doc.hub?.enabled ? "Nothing is bought or saved here." : "Play, Decks and Open packs open Homebrew's own screens in Homebrew Player."}
          {dirty ? " The preview shows your unsaved changes." : ""}
        </p>
        {(doc.screens ?? []).length === 0 && !doc.hub?.enabled ? (
          <Notice>Add a screen first.</Notice>
        ) : (
          <div className="front-preview">
            <FrontEndShell
              key={JSON.stringify(doc).length}
              front={doc}
              snap={{ ...snap, rules: { ...snap.rules, frontEnd: doc } }}
              cards={cards}
              gameName={gameName}
              gameKey={project.summary.id}
              profile={previewProfile}
              saveProfile={async (p) => {
                setPreviewProfile(p);
                return p;
              }}
              ownership={ownership}
              renderBuiltIn={(page, action, _back, run) => <BuiltInStandIn page={page} action={action} front={doc} run={run} />}
              music={false}
              hub={sampleHub}
              onQuit={() => setStatus({ kind: "success", text: "Quit closes Homebrew Player. The preview stays open." })}
            />
          </div>
        )}
      </div>
    );
  }

  return (
    <StyleContext.Provider value={snap.rules.style}>
    <div className="stack front-studio">
      <PageHeader
        title="Front End"
        subtitle="Design what players see around the match in Homebrew Player: the home screen, menus, extra pages, the look, the collection, profiles and table looks."
        actions={
          <div className="row wrap">
            <button type="button" onClick={undo} disabled={!past.length} title="Undo (Ctrl+Z)">
              Undo
            </button>
            <button type="button" onClick={redo} disabled={!future.length} title="Redo (Ctrl+Y)">
              Redo
            </button>
            <button
              type="button"
              disabled={!dirty}
              onClick={() => {
                setDoc(snap.rules.frontEnd ?? {});
                setPast([]);
                setFuture([]);
                setDirty(false);
              }}
            >
              Discard changes
            </button>
            <button type="button" className="primary" disabled={!dirty} onClick={() => void save()}>
              Save front end
            </button>
          </div>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      <label className="check">
        <input type="checkbox" checked={!!doc.enabled} onChange={(e) => commit({ ...doc, enabled: e.target.checked })} />
        Show this front end in Homebrew Player (off: the Player's plain screens)
      </label>
      {doc.enabled && !doc.hub?.enabled && screens.length === 0 && <Notice kind="warning">The front end is on but has no screens. Pick a template or add a home screen before saving.</Notice>}
      {status && <Notice kind={status.kind}>{status.text}</Notice>}
      <div className="segmented" role="tablist" aria-label="Front end parts">
        {TABS.filter((t) => t.id !== "menu" || !realmsOnly).map((t) => (
          <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} aria-pressed={tab === t.id} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      {body}
      {removing && (
        <ConfirmDialog
          title="Delete screen"
          message={`Delete the screen "${removing.name}"? Buttons that open it must be changed before the front end can be saved.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            const rest = screens.filter((s) => s.id !== removing.id);
            commit({ ...doc, screens: rest, startScreen: doc.startScreen === removing.id ? rest[0]?.id : doc.startScreen });
            if (screenId === removing.id) setScreenId(rest[0]?.id ?? null);
            setRemoving(null);
          }}
        />
      )}
    </div>
    </StyleContext.Provider>
  );
}

/** Nothing played yet, as every player starts. */
const NO_TALLY = { won: 0, lost: 0, drawn: 0 };
const NO_STATS: PlayerStats = { total: NO_TALLY, first: NO_TALLY, second: NO_TALLY, streak: 0, bestStreak: 0, turns: 0, damage: 0, decks: {}, opponents: {}, cards: {}, recent: [] };

/** What Play, Decks and Open packs open in the Player, said in the preview. */
function BuiltInStandIn({ page, action, front, run }: { page: PlayerPage; action: FrontAction; front: FrontEnd; run: (a: FrontAction) => void }) {
  const hub = useHubMaybe();
  // The ready-drawn front end has its own pages for these.
  if (hub && page === "tournaments") return <CupChoices list={hub.snap.rules.progression?.tournaments ?? []} history={[]} onEnter={() => hub.say("This is a preview. Tournaments are played in Homebrew Player.")} />;
  if (hub && page === "stats") return <Statistics stats={NO_STATS} />;
  if (page === "goals" || page === "looks") return <RewardsPreview page={page} />;
  if (page === "whatsNew")
    return (
      <div className="stack">
        <p className="muted">What changed since you last published, the way players will see it.</p>
        <WhatsNewPage load={changesAsPreview} />
      </div>
    );
  if (page === "events" || page === "gifts" || page === "tracks" || page === "unlocks") return <LivePreview page={page} front={front} run={run} />;
  if (page === "tournaments")
    return <TournamentsPreview />;
  if (page === "campaign" || page === "run" || page === "shop")
    return (
      <p>
        In Homebrew Player this opens {page === "shop" ? "the shop" : page === "run" ? "the runs" : "the campaign's map"}. {page === "shop" ? <Link to="/shop">See it on the Shop page</Link> : <Link to="/campaigns">Try it under Campaigns</Link>}
      </p>
    );
  if (page === "stats") return <p>In Homebrew Player this shows the player&apos;s record: matches won and lost, by deck and opponent, and the cards they play most.</p>;
  const where = page === "play" ? { to: "/game", name: "Game Studio" } : page === "decks" ? { to: "/decks", name: "the Deck Builder" } : page === "puzzles" || page === "tutorial" ? { to: "/scenarios", name: "Scenarios" } : page === "replays" ? { to: "/bench", name: "the test bench" } : page === "limited" ? { to: "/limited-test", name: "Sealed & draft test" } : { to: "/pack-test", name: "Pack test" };
  const what =
    page === "play"
      ? action.type === "play" && action.mode === "computer"
        ? "the match setup with the computer as Player 2"
        : action.type === "play" && action.mode === "hotseat"
          ? "the match setup for two players on one device"
          : "the match setup"
      : page === "decks"
        ? "the player's decks"
        : page === "tutorial"
          ? "the game's tutorials"
          : page === "puzzles"
          ? "the game's puzzles"
          : page === "replays"
            ? "the player's last matches"
        : page === "limited"
          ? "the game's sealed and draft events"
          : "the card packs to open";
  return (
    <div className="stack">
      <p>In Homebrew Player this opens {what}, in your theme.</p>
      <p>
        <Link to={where.to}>Try it in {where.name}</Link>
      </p>
    </div>
  );
}
