// The Pop-ups page, under Events: the banners that take turns on the Home
// screen of the ready-drawn front end. For each one the creator picks the
// words, the button, the background, and the five cards and pack it shows.
// Saves `rules.frontEnd.popups` and nothing else.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Asset, Card, FrontEnd, SetupSnapshot } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { ActionEditor } from "../frontend/controls";
import { withFrontEnd } from "../frontend/model";
import { BANNER, PopupBanner, type Place } from "../hub/PopupBanner";
import { Scaled } from "../hub/Scaled";
import { cx } from "../hub/bits";
import { KINDS, MAX_POPUPS, MAX_POPUP_CARDS, USUAL_SECONDS, newPopup, popupPacks, popupProblem, setPlace, sources, tidyPopups } from "../hub/model";
import { StyledGame, useHubStyle } from "../hub/Styled";
import { styleClass, styleVars } from "../hub/styles";
import { SCENES, backingUrl } from "../hub/scenes";
import type { Popup, PopupKind, PopupShows, Popups as PopupsData } from "../hub/types";
import { PreviewButton } from "../live/PreviewButton";
import { PackArt } from "../packs/PackArt";
import { CardFace } from "../render/CardFace";
import { Check, MoveButtons, moveItem } from "../setup/controls";
import { DatesField, isOn, whenText } from "../shop/dates";
import { useApp } from "../state/AppContext";
import { useDraft } from "../studio/useDraft";
import { useUnsaved } from "../studio/unsaved";

const SECONDS = [5, 7, 10, 15];
const SHOWS: [PopupShows, string][] = [
  ["cards", "Cards and a pack"],
  ["picture", "A picture"],
  ["nothing", "Nothing"],
];
/** Cards drawn in the tray at once; the search finds the others. */
const TRAY = 60;

export function Popups() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const { doc, commit, reset, undo, redo, canUndo, canRedo } = useDraft<PopupsData>({});
  const [at, setAt] = useState<string | null>(null);
  const [place, setPlaceAt] = useState<Place>(0);
  const [removing, setRemoving] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    const [s, c, a] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets()]);
    setSnap(s);
    setCards(c.filter((x) => !x.deletedAt).sort((x, y) => x.name.localeCompare(y.name)));
    setAssets(a);
    reset(s.rules.frontEnd?.popups ?? {});
  }, [reset]);
  useEffect(() => {
    void load().catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [load]);

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const images = useMemo(() => assets.filter((a) => a.mime.startsWith("image/")), [assets]);
  const from = useMemo(() => (snap ? sources(cards, snap) : []), [cards, snap]);
  const dirty = !!snap && JSON.stringify(tidyPopups(doc)) !== JSON.stringify(tidyPopups(snap.rules.frontEnd?.popups));
  useUnsaved(dirty);
  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return <p className="muted">{status?.text ?? "Loading…"}</p>;
  const readOnly = project.readOnly;
  const list = doc.list ?? [];
  const popup = list.find((p) => p.id === at) ?? list[0];
  const front: FrontEnd = snap.rules.frontEnd ?? {};
  const shown = front.enabled && front.hub?.enabled;
  const problem = list.map(popupProblem).find(Boolean);

  const setList = (next: Popup[]) => commit({ ...doc, list: next });
  const change = (id: string, patch: Partial<Popup>) => setList(list.map((p) => (p.id === id ? { ...p, ...patch } : p)));
  const add = (kind: PopupKind) => {
    const p = newPopup(kind, list.map((x) => x.id), snap.rules);
    // A new set begins with five of its cards.
    const source = p.shows === "cards" ? (from.find((s) => s.pack === p.pack) ?? from[0]) : undefined;
    setList([...list, source ? { ...p, cards: source.cards } : p]);
    setAt(p.id);
    setPlaceAt(0);
  };

  async function save(show = false) {
    setBusy(true);
    setStatus(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const latest = (await api.getSetup()).rules;
      const { popups: _old, ...rest } = latest.frontEnd ?? {};
      const popups = tidyPopups(doc);
      await api.saveRules(withFrontEnd(latest, { ...rest, ...(popups ? { popups } : {}), ...(show ? { enabled: true, hub: { ...rest.hub, enabled: true } } : {}) }));
      await load();
      setStatus({ kind: "success", text: "Pop-ups saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        title="Pop-ups"
        subtitle="Banners that take turns on the Home tab of your game: a new set, a video, a campaign, an event. Show up to five."
        actions={
          <>
            <PreviewButton unsaved={dirty} />
            <button type="button" disabled={!canUndo} onClick={undo}>
              Undo
            </button>
            <button type="button" disabled={!canRedo} onClick={redo}>
              Redo
            </button>
            <button type="button" className="primary" disabled={busy || readOnly || !dirty || !!problem} title={problem ?? undefined} onClick={() => void save()}>
              Save changes
            </button>
          </>
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      {problem && <Notice kind="warning">{problem}</Notice>}
      {!shown && (
        <Notice>
          Pop-ups show on the Home tab of the Realms template, which this game does not use yet.{" "}
          <button type="button" className="small" disabled={readOnly || busy || !!problem} onClick={() => void save(true)}>
            Use the Realms template
          </button>{" "}
          Your own screens are kept. <Link to="/front-end">See all templates</Link>
        </Notice>
      )}
      <div className="popups-page">
        <section className="stack tight" aria-label="All pop-ups">
          <ul className="plain-list popups-list">
            {list.map((p, i) => (
              <li key={p.id} className={`popups-row${p.id === popup?.id ? " on" : ""}${p.off ? " off" : ""}`}>
                <button type="button" className="popups-pick" aria-pressed={p.id === popup?.id} onClick={() => setAt(p.id)}>
                  <i style={{ backgroundImage: `url("${backingUrl(p.background, "dawn")}")` }} />
                  <span>
                    <strong>{p.title || "No heading"}</strong>
                    <small>{p.off ? "Off" : !isOn(p.dates) ? (whenText(p.dates) ?? "Not today") : KINDS.find((k) => k.id === p.kind)?.name}</small>
                  </span>
                </button>
                <button type="button" role="switch" className="switch" aria-checked={!p.off} aria-label={`Show ${p.title || "this pop-up"}`} disabled={readOnly} onClick={() => change(p.id, { off: p.off ? undefined : true })} />
                <MoveButtons index={i} length={list.length} label={p.title || "pop-up"} disabled={readOnly} onMove={(a, b) => setList(moveItem(list, a, b))} />
              </li>
            ))}
          </ul>
          {list.length < MAX_POPUPS ? (
            <div className="stack tight" role="group" aria-label="Add a pop-up">
              <span className="small muted">Add a pop-up about</span>
              <div className="row wrap">
                {KINDS.map((k) => (
                  <button key={k.id} type="button" className="small" disabled={readOnly} onClick={() => add(k.id)}>
                    {k.id === "custom" ? "Something else" : k.name}
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <p className="small muted">Five is the most. Remove one, or turn it off and change it for the next set.</p>
          )}
          {list.length > 1 && (
            <label>
              Each one stays for
              <select value={doc.seconds ?? USUAL_SECONDS} disabled={readOnly} onChange={(e) => commit({ ...doc, seconds: Number(e.target.value) })}>
                {[...new Set([...SECONDS, doc.seconds ?? USUAL_SECONDS])]
                  .sort((a, b) => a - b)
                  .map((s) => (
                    <option key={s} value={s}>
                      {s} seconds
                    </option>
                  ))}
              </select>
            </label>
          )}
        </section>
        {popup ? (
          <Editor key={popup.id} popup={popup} snap={snap} front={front} cards={cards} cardMap={cardMap} images={images} from={from} place={place} setPlaceAt={setPlaceAt} disabled={readOnly} onChange={(patch) => change(popup.id, patch)} onRemove={() => setRemoving(true)} />
        ) : (
          <p className="muted">No pop-ups yet. Pick what the first one is about: its words, picture and cards are filled in for you to change.</p>
        )}
      </div>
      {removing && popup && (
        <ConfirmDialog
          title="Remove the pop-up"
          message={`Remove ${popup.title || "this pop-up"}? Undo brings it back until you leave this screen.`}
          confirmLabel="Remove"
          danger
          onCancel={() => setRemoving(false)}
          onConfirm={() => {
            setList(list.filter((p) => p.id !== popup.id));
            setRemoving(false);
          }}
        />
      )}
    </>
  );
}

function Editor({
  popup: p,
  snap,
  front,
  cards,
  cardMap,
  images,
  from,
  place,
  setPlaceAt,
  disabled,
  onChange,
  onRemove,
}: {
  popup: Popup;
  snap: SetupSnapshot;
  front: FrontEnd;
  cards: Card[];
  cardMap: Map<string, Card>;
  images: Asset[];
  from: ReturnType<typeof sources>;
  place: Place;
  setPlaceAt: (p: Place) => void;
  disabled?: boolean;
  onChange: (patch: Partial<Popup>) => void;
  onRemove: () => void;
}) {
  const style = useHubStyle(snap, cards);
  // A web page stays chosen while its address is still being typed.
  const [web, setWeb] = useState(!!p.link || (!p.go && (p.kind === "video" || !!p.button)));
  /** What the button did before it was to open a web page. */
  const was = useRef(p.go);
  const usual = p.background?.imageAssetId ? "" : (p.background?.scene ?? "dawn");
  return (
    <>
      <section className="panel stack" aria-label="Words and background">
        <label>
          Kind
          <select value={p.kind} disabled={disabled} onChange={(e) => onChange({ kind: e.target.value as PopupKind })}>
            {KINDS.map((k) => (
              <option key={k.id} value={k.id}>
                {k.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Small line above
          <input value={p.label ?? ""} maxLength={24} disabled={disabled} onChange={(e) => onChange({ label: e.target.value })} />
        </label>
        <label>
          Heading
          <input value={p.title} maxLength={40} disabled={disabled} onChange={(e) => onChange({ title: e.target.value })} />
        </label>
        <label>
          Text
          <textarea rows={3} value={p.text ?? ""} maxLength={160} disabled={disabled} onChange={(e) => onChange({ text: e.target.value })} />
        </label>
        <label>
          Button
          <input value={p.button ?? ""} maxLength={24} placeholder="No button" disabled={disabled} onChange={(e) => onChange({ button: e.target.value, ...(!web && !p.go ? { go: { type: "play" } } : {}) })} />
        </label>
        {!!p.button && (
          <>
            <div className="segmented" role="group" aria-label="The button opens">
              <button
                type="button"
                aria-pressed={!web}
                disabled={disabled}
                onClick={() => {
                  setWeb(false);
                  onChange({ link: undefined, go: p.go ?? was.current ?? { type: "play" } });
                }}
              >
                Part of the game
              </button>
              <button type="button" aria-pressed={web} disabled={disabled}
                onClick={() => {
                  setWeb(true);
                  was.current = p.go ?? was.current;
                  onChange({ go: undefined });
                }}
              >
                A web page
              </button>
            </div>
            {web ? (
              <label>
                Web address
                <input type="url" value={p.link ?? ""} maxLength={500} placeholder="https://www.youtube.com/watch?v=…" disabled={disabled} onChange={(e) => onChange({ link: e.target.value.trim() })} />
                {!p.link && <small className="danger-text">Players see no button until there is an address.</small>}
                <small className="muted">Players see the address and are asked before their browser opens it.</small>
              </label>
            ) : (
              <ActionEditor label="Button opens" value={p.go ?? { type: "play" }} front={front} snap={snap} onChange={(go) => onChange({ go })} />
            )}
          </>
        )}
        <div className="stack tight" role="group" aria-label="Background">
          <span>Background</span>
          <div className="popups-scenes">
            {SCENES.map((s) => (
              <button key={s.id} type="button" aria-label={s.name} title={s.name} aria-pressed={usual === s.id} disabled={disabled} style={{ backgroundImage: `url("${s.url}")` }} onClick={() => onChange({ background: { scene: s.id } })} />
            ))}
          </div>
          <label>
            Your own picture
            <ImageSelect label="Background picture" kind="backgrounds" value={p.background?.imageAssetId ?? null} images={images} disabled={disabled} emptyLabel="None" onChange={(id) => onChange({ background: id ? { imageAssetId: id } : undefined })} />
          </label>
        </div>
        <div className="stack tight">
          <Check label="Only on some days" checked={!!p.dates} disabled={disabled} onChange={(on) => onChange({ dates: on ? {} : undefined })} />
          {p.dates && <DatesField of={p.title || "the pop-up"} value={p.dates} fixed canRepeat disabled={disabled} onChange={(dates) => onChange({ dates: dates ?? {} })} />}
        </div>
        <div>
          <button type="button" className="danger" disabled={disabled} onClick={onRemove}>
            Remove this pop-up
          </button>
        </div>
      </section>
      <div className="stack">
        <StyledGame style={style} snap={snap} cards={cards}>
          <section className={cx("popups-preview hub", styleClass(style))} style={styleVars(style)} aria-label="Preview">
            <Scaled {...BANNER}>
              <PopupBanner popup={p} snap={snap} cards={cardMap} edit={{ place: p.shows === "cards" ? place : null, onPlace: setPlaceAt }} />
            </Scaled>
          </section>
        </StyledGame>
        <section className="panel stack" aria-label="Beside the words">
          <div className="segmented" role="group" aria-label="What stands beside the words">
            {SHOWS.map(([id, name]) => (
              <button key={id} type="button" aria-pressed={p.shows === id} disabled={disabled} onClick={() => onChange({ shows: id })}>
                {name}
              </button>
            ))}
          </div>
          {p.shows === "cards" && <Places popup={p} snap={snap} cards={cards} cardMap={cardMap} from={from} place={place} setPlaceAt={setPlaceAt} disabled={disabled} onChange={onChange} />}
          {p.shows === "picture" && (
            <>
              <label>
                Picture
                <ImageSelect label="Picture beside the words" kind="artwork" value={p.pictureAssetId ?? null} images={images} disabled={disabled} onChange={(id) => onChange({ pictureAssetId: id })} />
              </label>
              <p className="small muted">A character with a see-through background looks best: it stands in front of the frame. Any picture works.</p>
            </>
          )}
        </section>
      </div>
    </>
  );
}

/** The five cards and the pack: pick a place, then what goes there. */
function Places({ popup: p, snap, cards, cardMap, from, place, setPlaceAt, disabled, onChange }: { popup: Popup; snap: SetupSnapshot; cards: Card[]; cardMap: Map<string, Card>; from: ReturnType<typeof sources>; place: Place; setPlaceAt: (p: Place) => void; disabled?: boolean; onChange: (patch: Partial<Popup>) => void }) {
  const [find, setFind] = useState("");
  const packs = popupPacks(snap.rules);
  const pack = packs.find((x) => x.id === p.pack);
  const art = (x: (typeof packs)[number], width: number) => <PackArt look={{ ...x.look, foil: false }} name={x.name} imageUrl={x.look.imageAssetId ? assetUrl(x.look.imageAssetId) : null} width={width} />;
  const found = cards.filter((c) => c.name.toLowerCase().includes(find.trim().toLowerCase()));
  const number = (id: string) => (p.cards ?? []).indexOf(id) + 1;
  return (
    <>
      <div className="popups-places" role="group" aria-label="Places">
        {Array.from({ length: MAX_POPUP_CARDS }, (_, i) => {
          const c = cardMap.get(p.cards?.[i] ?? "");
          return (
            <button key={i} type="button" aria-pressed={place === i} aria-label={`Place ${i + 1}: ${c?.name ?? "empty"}`} onClick={() => setPlaceAt(i)}>
              <span>{c ? <CardFace card={c} snap={snap} fallback={c.name} /> : "Empty"}</span>
              Card {i + 1}
            </button>
          );
        })}
        <button type="button" aria-pressed={place === "pack"} aria-label={`Pack: ${pack?.name ?? "empty"}`} onClick={() => setPlaceAt("pack")}>
          <span>{pack ? art(pack, 78) : "Empty"}</span>
          Pack
        </button>
      </div>
      {from.length > 0 && (
        <label>
          Fill all of them from a set or pack
          <select
            value=""
            disabled={disabled}
            onChange={(e) => {
              const s = from.find((x) => x.id === e.target.value);
              if (s) onChange({ cards: s.cards, ...(s.pack ? { pack: s.pack } : {}) });
            }}
          >
            <option value="">Choose…</option>
            {from.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
      )}
      <div className="row wrap">
        <strong>{place === "pack" ? "Pick the pack" : `Pick card ${place + 1}`}</strong>
        <span className="spacer" />
        {place !== "pack" && <input type="search" aria-label="Find a card" placeholder="Find a card" value={find} onChange={(e) => setFind(e.target.value)} />}
        <button type="button" disabled={disabled} onClick={() => onChange(place === "pack" ? { pack: undefined } : setPlace(p, place, ""))}>
          Leave empty
        </button>
      </div>
      <div className="popups-tray" role="group" aria-label="Choices">
        {place === "pack" ? (
          packs.length ? (
            packs.map((x) => (
              <button key={x.id} type="button" title={x.name} aria-label={x.name} aria-pressed={p.pack === x.id} disabled={disabled} onClick={() => onChange({ pack: x.id })}>
                {art(x, 84)}
              </button>
            ))
          ) : (
            <span className="muted">
              The game has no card packs. <Link to="/packs">Make one</Link>
            </span>
          )
        ) : found.length ? (
          <>
            {found.slice(0, TRAY).map((c) => (
              <button key={c.id} type="button" title={c.name} aria-label={c.name} aria-pressed={p.cards?.[place] === c.id} data-n={number(c.id) || undefined} disabled={disabled} onClick={() => onChange(setPlace(p, place, c.id))}>
                <CardFace card={c} snap={snap} fallback={c.name} />
              </button>
            ))}
            {found.length > TRAY && <span className="small muted">and {found.length - TRAY} more: type part of a name to find them.</span>}
          </>
        ) : (
          <span className="muted">No card has that in its name.</span>
        )}
      </div>
    </>
  );
}
