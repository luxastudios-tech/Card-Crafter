// The Campaigns screen: maps of battles, conversations, rewards, shops and
// choices for the published game. Everything is part of the game rules
// (`rules.campaigns`) and edited by sight: the map, and every stop's screen.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, Deck, GameRules, SetupSnapshot } from "../api/types";
import { CampaignSettings } from "../campaigns/CampaignSettings";
import { CampaignTest } from "../campaigns/CampaignTest";
import { MapEditor, type StopPiece } from "../campaigns/MapEditor";
import { NewCampaign } from "../campaigns/NewCampaign";
import { packStop, tidyMap } from "../campaigns/ready";
import { ScreenStart, sampleParts } from "../campaigns/ScreenStart";
import { ShopList, newShop } from "../campaigns/ShopEditor";
import { StopInspector } from "../campaigns/StopInspector";
import { Paths, MapStops } from "../campaigns/CampaignMap";
import { cleanPaths, freshView, newStop, partsOf, placeFor, problemsOf, removeStop, tidyCampaigns } from "../campaigns/model";
import type { Campaign, CampaignRules, Shop, Stop } from "../campaigns/types";
import { useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { ScreenDesigner } from "../frontend/ScreenDesigner";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { newId } from "../progression/goals";
import { newRun, runProblems } from "../runs/model";
import { useUnsaved } from "../studio/unsaved";
import { RunEditor, RunLook } from "../runs/RunEditor";
import { RunTest } from "../runs/RunTest";
import type { Run } from "../runs/types";
import { useApp } from "../state/AppContext";

type Tab = "map" | "ground" | "stop" | "settings" | "test";
const TABS: [Tab, string][] = [
  ["map", "Map and stops"],
  ["ground", "Map picture"],
  ["settings", "Settings and deck"],
  ["test", "Test"],
];
const RUN_TABS: [Tab, string][] = [
  ["map", "Fights and offers"],
  ["ground", "Look"],
  ["test", "Test"],
];
const HISTORY = 100;

export function Campaigns() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [doc, setDoc] = useState<CampaignRules>({});
  const [past, setPast] = useState<CampaignRules[]>([]);
  const [future, setFuture] = useState<CampaignRules[]>([]);
  /** The id of a campaign or a run, or "shops". */
  const [open, setOpen] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>("map");
  const [sel, setSel] = useState<string | null>(null);
  const [shopOpen, setShopOpen] = useState<string | null>(null);
  const [from, setFrom] = useState<string | null>(null);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  /** The dialog with ready-made maps. */
  const [starting, setStarting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState<{ what: string; then: () => void } | null>(null);

  const load = useCallback(async () => {
    const [s, c, a, d] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets(), api.listDecks()]);
    setSnap(s);
    setCards([...c].sort((x, y) => x.name.localeCompare(y.name)));
    setAssets(a);
    setDecks(d);
    return s;
  }, []);
  useEffect(() => {
    load()
      .then((s) => {
        setDoc(s.rules.campaigns ?? {});
        setOpen((o) => o ?? s.rules.campaigns?.list?.[0]?.id ?? s.rules.campaigns?.runs?.[0]?.id ?? null);
      })
      .catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [load]);

  const commit = useCallback(
    (next: CampaignRules) => {
      setPast((p) => [...p.slice(-HISTORY + 1), doc]);
      setFuture([]);
      setDoc(next);
      setStatus(null);
    },
    [doc],
  );
  const undo = () => {
    if (!past.length) return;
    setFuture((f) => [doc, ...f]);
    setDoc(past[past.length - 1]);
    setPast((p) => p.slice(0, -1));
  };
  const redo = () => {
    if (!future.length) return;
    setPast((p) => [...p, doc]);
    setDoc(future[0]);
    setFuture((f) => f.slice(1));
  };
  const keys = useRef({ undo, redo });
  keys.current = { undo, redo };
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || (e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
      const k = e.key.toLowerCase();
      if (k !== "z" && k !== "y") return;
      e.preventDefault();
      if (k === "y" || e.shiftKey) keys.current.redo();
      else keys.current.undo();
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  const images = useMemo(() => assets.filter((a) => a.mime.startsWith("image/")), [assets]);
  /** The game with the unsaved changes. */
  const now = useMemo<SetupSnapshot | null>(() => snap && { ...snap, rules: { ...snap.rules, campaigns: doc } }, [snap, doc]);
  const game = useMemo(() => ({ snap: now!, cards, decks }), [now, cards, decks]);
  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const deckIds = useMemo(() => new Set(decks.map((d) => d.id)), [decks]);
  const list = doc.list ?? [];
  const campaign = list.find((c) => c.id === open);
  const runs = doc.runs ?? [];
  const run = runs.find((r) => r.id === open);
  const problems = useMemo(() => (campaign ? problemsOf(campaign, doc, deckIds) : new Map<string, string[]>()), [campaign, doc, deckIds]);
  const dirty = !!snap && JSON.stringify(tidyCampaigns(doc)) !== JSON.stringify(tidyCampaigns(snap.rules.campaigns));
  useUnsaved(dirty);
  useEffect(() => {
    if (!dirty) return;
    const h = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", h);
    return () => window.removeEventListener("beforeunload", h);
  }, [dirty]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !now) return <p className="muted">{status?.text ?? "Loading…"}</p>;
  const readOnly = project.readOnly;
  const front = snap.rules.frontEnd ?? {};
  const host: FrontHost = { gameName: project.summary.name, snap: now, cards: cardMap, profile: null, ownership: null, run: () => {} };
  const stops = campaign?.stops ?? [];
  const stop = stops.find((s) => s.id === sel);
  const shopOf = (s: Stop | undefined): Shop | undefined => (s?.does.type === "shop" ? doc.shops?.find((x) => x.id === (s.does as { shop: string }).shop) : undefined);

  const setCampaign = (c: Campaign, base = doc): CampaignRules => ({ ...base, list: (base.list ?? []).map((x) => (x.id === c.id ? { ...c, stops: cleanPaths(c.stops ?? []) } : x)) });
  const setRun = (r: Run) => commit({ ...doc, runs: runs.map((x) => (x.id === r.id ? r : x)) });
  const setStops = (next: Stop[]) => commit(setCampaign({ ...campaign!, stops: next }));
  const setStop = (s: Stop) => setStops(stops.map((x) => (x.id === s.id ? s : x)));
  const setShop = (s: Shop) => commit({ ...doc, shops: doc.shops!.map((x) => (x.id === s.id ? s : x)) });
  const show = (id: string | null) => {
    setOpen(id);
    setTab("map");
    setSel(null);
    setFrom(null);
  };

  async function save(): Promise<boolean> {
    setBusy(true);
    setStatus(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const fresh = (await api.getSetup()).rules;
      const next: GameRules = { ...fresh, campaigns: tidyCampaigns(doc) };
      if (!next.campaigns) delete next.campaigns;
      await api.saveRules(next);
      const s = await load();
      setDoc(s.rules.campaigns ?? {});
      setStatus({ kind: "success", text: "Campaigns saved." });
      return true;
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
      return false;
    } finally {
      setBusy(false);
    }
  }
  /** The test plays what is saved. */
  const play = async (at: string | null) => {
    if (dirty && !(await save())) return;
    setFrom(at);
    setTab("test");
  };
  const addStop = (piece: StopPiece, at?: { x: number; y: number }, from?: string | null) => {
    const near = from ? stops.find((s) => s.id === from) : from === null ? undefined : (stop ?? stops[stops.length - 1]);
    const made = piece === "pack" ? packStop(now)! : newStop(piece);
    const s: Stop = { ...made, ...(at ?? placeFor(stops, near)), ...(near ? { after: [{ stop: near.id }] } : {}) };
    setStops([...stops, s]);
    setSel(s.id);
  };
  const addCampaign = () => setStarting(true);
  const addRun = () => {
    const r = newRun(runs.length + 1, snap);
    commit({ ...doc, runs: [...runs, r] });
    show(r.id);
  };
  const copyCampaign = (c: Campaign) => {
    // Its shops belong to it alone, so the copy gets its own.
    const shops = (doc.shops ?? []).filter((s) => s.campaign === c.id).map((s) => ({ old: s.id, shop: { ...structuredClone(s), id: newId() } }));
    const copy: Campaign = { ...structuredClone(c), id: newId(), name: `${c.name} (copy)`.slice(0, 60) };
    for (const s of copy.stops ?? []) if (s.does.type === "shop") s.does.shop = shops.find((x) => x.old === (s.does as { shop: string }).shop)?.shop.id ?? "";
    commit({ ...doc, list: [...list, copy], shops: [...(doc.shops ?? []), ...shops.map((x) => ({ ...x.shop, campaign: copy.id }))] });
    show(copy.id);
  };

  // ------------------------------------------------------------ the tabs

  let body;
  if (open === "shops")
    body = (
      <ShopList
        rules={doc}
        snap={now}
        cards={cards}
        decks={decks}
        images={images}
        host={host}
        disabled={readOnly}
        open={shopOpen}
        onOpen={setShopOpen}
        onChange={commit}
        onDelete={(s) =>
          setRemoving({
            what: `the shop ${s.name}`,
            then: () => commit({ ...doc, shops: doc.shops!.filter((x) => x.id !== s.id), list: list.map((c) => ({ ...c, stops: c.stops?.map((x) => (x.does.type === "shop" && x.does.shop === s.id ? { ...x, does: { type: "shop", shop: "" } } : x)) })) }),
          })
        }
      />
    );
  else if (run)
    body =
      tab === "test" ? (
        dirty ? (
          <div className="panel stack">
            <p>The test plays the saved run.</p>
            <div>
              <button type="button" className="primary" disabled={busy || readOnly} onClick={() => void play(null)}>
                Save and test
              </button>
            </div>
          </div>
        ) : (
          <RunTest key={run.id} projectId={project.summary.id} run={run} snap={now} decks={decks} host={host} />
        )
      ) : tab === "ground" ? (
        <RunLook run={run} onChange={setRun} disabled={readOnly}>
          {(s) => <ScreenDesigner screen={s} onChange={(x) => setRun({ ...run, screen: x })} front={front} snap={now} cards={cards} images={images} host={host} />}
        </RunLook>
      ) : (
        <RunEditor
          run={run}
          snap={now}
          cards={cards}
          decks={decks}
          images={images}
          problems={runProblems(run, deckIds)}
          disabled={readOnly}
          onChange={setRun}
          onlyCards={doc.onlyCards ?? []}
          onOnlyCards={(onlyCards, r) => commit({ ...doc, onlyCards, runs: runs.map((x) => (x.id === r.id ? r : x)) })}
          onDuplicate={() => {
            const copy = { ...structuredClone(run), id: newId(), name: `${run.name} (copy)`.slice(0, 60) };
            commit({ ...doc, runs: [...runs, copy] });
            show(copy.id);
          }}
          onDelete={() =>
            setRemoving({
              what: run.name,
              then: () => {
                commit({ ...doc, runs: runs.filter((r) => r.id !== run.id) });
                show(list[0]?.id ?? runs.find((r) => r.id !== run.id)?.id ?? null);
              },
            })
          }
        />
      );
  else if (!campaign)
    body = (
      <div className="panel stack">
        <p>A campaign is a map players travel through in your published game: battles, conversations, rewards, shops and choices that split the path. You draw the map, place the stops and design the screen of each one.</p>
        <div>
          <button type="button" className="primary" disabled={readOnly} onClick={addCampaign}>
            Make the first campaign
          </button>
        </div>
        <p>A run is a row of fights with a deck that grows on the way. After each win the player takes a card, removes one or takes an upgrade, and one loss ends it.</p>
        <div>
          <button type="button" disabled={readOnly} onClick={addRun}>
            Make the first run
          </button>
        </div>
      </div>
    );
  else if (tab === "test")
    body = dirty ? (
      <div className="panel stack">
        <p>The test plays the saved campaign.</p>
        <div>
          <button type="button" className="primary" disabled={busy || readOnly} onClick={() => void play(from)}>
            Save and test
          </button>
        </div>
      </div>
    ) : (
      <CampaignTest key={`${campaign.id}:${from ?? ""}`} projectId={project.summary.id} campaign={campaign} snap={now} cards={cards} decks={decks} host={host} at={from} />
    );
  else if (tab === "settings") body = <CampaignSettings campaign={campaign} snap={now} cards={cards} decks={decks} images={images} disabled={readOnly} onChange={(c) => commit(setCampaign(c))} />;
  else if (tab === "ground")
    body = (
      <ScreenDesigner
        screen={campaign.map}
        onChange={(map) => commit(setCampaign({ ...campaign, map }))}
        front={front}
        snap={now}
        cards={cards}
        images={images}
        host={host}
        over={
          <>
            <Paths campaign={campaign} all />
            <MapStops campaign={campaign} view={{ ...freshView(campaign), stops: stops.map((s) => ({ id: s.id, state: "open" })) }} />
          </>
        }
      />
    );
  else if (tab === "stop" && stop) {
    const shop = shopOf(stop);
    const type = stop.does.type;
    const screen = type === "shop" ? shop?.screen : stop.screen;
    const setScreen = (x: Stop["screen"]) => (type === "shop" ? shop && setShop({ ...shop, screen: x }) : setStop({ ...stop, screen: x }));
    body = (
      <div className="stack">
        <div className="row wrap">
          <button type="button" onClick={() => setTab("map")}>
            ← Back to the map
          </button>
          <h3>{stop.name}</h3>
          <button type="button" onClick={() => void play(stop.id)}>
            Play from here
          </button>
        </div>
        <ScreenStart type={type} screen={screen} map={campaign.map} onChange={setScreen}>
          {(s) => <ScreenDesigner screen={s} onChange={setScreen} front={front} snap={now} cards={cards} images={images} parts={partsOf(type)} host={{ ...host, renderPart: sampleParts({ kind: "stop", stop, shop, host }) }} />}
        </ScreenStart>
      </div>
    );
  } else
    body = (
      <>
        <div className="camp-studio">
          <MapEditor
            campaign={campaign}
            selected={sel}
            onSelect={setSel}
            onChange={setStops}
            onOpen={(id) => {
              setSel(id);
              setTab("stop");
            }}
            front={front}
            host={host}
            problems={problems}
            disabled={readOnly}
            onRefused={(text) => setStatus({ kind: "error", text })}
            onAdd={addStop}
            onRemove={(id) => {
              setStops(removeStop(stops, id));
              setSel(null);
            }}
            packs={!!packStop(now)}
          />
          {stop ? (
            <StopInspector
              key={stop.id}
              campaign={campaign}
              stop={stop}
              rules={doc}
              snap={now}
              cards={cards}
              decks={decks}
              images={images}
              problems={problems.get(stop.id) ?? []}
              disabled={readOnly}
              onChange={setStop}
              onlyCards={doc.onlyCards ?? []}
              onOnlyCards={(onlyCards) => commit({ ...doc, onlyCards })}
              onDesign={() => setTab("stop")}
              onPlay={() => void play(stop.id)}
              onDuplicate={() => {
                const copy: Stop = { ...structuredClone(stop), id: newId(), name: `${stop.name} (copy)`.slice(0, 60), ...placeFor(stops, stop) };
                setStops([...stops, copy]);
                setSel(copy.id);
              }}
              onDelete={() => {
                setStops(removeStop(stops, stop.id));
                setSel(null);
              }}
              onNewShop={() => {
                const s = newShop((doc.shops?.length ?? 0) + 1, campaign.id);
                s.name = stop.name;
                const next = setCampaign({ ...campaign, stops: stops.map((x) => (x.id === stop.id ? { ...x, does: { type: "shop", shop: s.id } } : x)) });
                commit({ ...next, shops: [...(doc.shops ?? []), s] });
                setShopOpen(s.id);
                setOpen("shops");
              }}
              onEditShop={(s) => {
                setShopOpen(s.id);
                setOpen("shops");
              }}
            />
          ) : (
            <div className="panel stack">
              <h3>{campaign.name}</h3>
              <p className="small muted">Click a stop to change it. Drag new ones onto the map, or double-click an empty place. Drag a stop&apos;s → to make paths.</p>
              {problems.size > 0 ? (
                <div className="stack tight" role="group" aria-label="Still to do">
                  <h4>Still to do</h4>
                  <ul className="plain-list camp-todo">
                    {[...problems].flatMap(([id, texts]) =>
                      texts.map((t) => (
                        <li key={id + t}>
                          {id ? (
                            <button type="button" className="link" onClick={() => setSel(id)}>
                              {stops.find((s) => s.id === id)?.name || "No name"}
                            </button>
                          ) : (
                            <strong>The campaign</strong>
                          )}
                          <span className="small">{t}</span>
                        </li>
                      )),
                    )}
                  </ul>
                </div>
              ) : (
                <p className="small camp-ready">Everything is in place. The campaign can be played from start to end.</p>
              )}
              <button type="button" disabled={readOnly || stops.length < 2} title="Spread the stops out in the order they open" onClick={() => setStops(tidyMap(stops))}>
                Tidy up the map
              </button>
              <button type="button" onClick={() => setTab("ground")}>
                Draw what lies under the stops
              </button>
              <button type="button" onClick={() => void play(null)}>
                Play the campaign
              </button>
              <button type="button" disabled={readOnly || list.length >= 20} onClick={() => copyCampaign(campaign)}>
                Duplicate the campaign
              </button>
              <button
                type="button"
                className="danger"
                disabled={readOnly}
                onClick={() =>
                  setRemoving({
                    what: `${campaign.name} with its stops and shops`,
                    then: () => {
                      commit({ ...doc, list: list.filter((c) => c.id !== campaign.id), shops: (doc.shops ?? []).filter((s) => s.campaign !== campaign.id) });
                      show(list.find((c) => c.id !== campaign.id)?.id ?? null);
                    },
                  })
                }
              >
                Delete the campaign
              </button>
            </div>
          )}
        </div>
      </>
    );

  return (
    <>
      <PageHeader
        title="Campaigns"
        subtitle="Maps of battles, conversations, shops and choices, and runs of fights with a growing deck, for players of your published game. Progress is kept when the game updates."
        actions={
          <>
            <button type="button" disabled={!past.length} onClick={undo}>
              Undo
            </button>
            <button type="button" disabled={!future.length} onClick={redo}>
              Redo
            </button>
            <button type="button" className="primary" disabled={busy || readOnly || !dirty} onClick={() => void save()}>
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
      {(list.length > 0 || runs.length > 0 || (doc.shops?.length ?? 0) > 0) && (
        <div className="row wrap">
          <div className="segmented" role="group" aria-label="Campaigns">
            {list.map((c) => (
              <button key={c.id} type="button" aria-pressed={open === c.id} onClick={() => show(c.id)}>
                {c.name || "No name"}
              </button>
            ))}
            {runs.map((r) => (
              <button key={r.id} type="button" aria-pressed={open === r.id} onClick={() => show(r.id)}>
                {r.name || "No name"}
              </button>
            ))}
            <button type="button" aria-pressed={open === "shops"} onClick={() => show("shops")}>
              Shops
            </button>
          </div>
          <button type="button" className="small" disabled={readOnly || list.length >= 20} onClick={addCampaign}>
            Add a campaign
          </button>
          <button type="button" className="small" disabled={readOnly || runs.length >= 20} onClick={addRun}>
            Add a run
          </button>
        </div>
      )}
      {(campaign || run) && (
        <div className="segmented" role="group" aria-label={run ? "Parts of the run" : "Parts of the campaign"}>
          {(run ? RUN_TABS : TABS).map(([id, label]) => (
            <button
              key={id}
              type="button"
              aria-pressed={tab === id || (id === "map" && tab === "stop")}
              onClick={() => {
                if (id === "test") setFrom(null);
                setTab(id);
              }}
            >
              {label}
            </button>
          ))}
        </div>
      )}
      {body}
      {starting && (
        <NewCampaign
          n={list.length + 1}
          game={game}
          host={host}
          onClose={() => setStarting(false)}
          onPick={(c, shops) => {
            commit({ ...doc, list: [...list, c], shops: [...(doc.shops ?? []), ...shops] });
            show(c.id);
            setStarting(false);
          }}
        />
      )}
      {removing && (
        <ConfirmDialog
          title="Delete"
          message={`Delete ${removing.what}? Undo brings it back until you leave this screen.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            removing.then();
            setRemoving(null);
          }}
        />
      )}
    </>
  );
}
