// The Shop page: build the game's shops by sight, with tabs for card packs,
// single cards and decks, and set what everything costs. It edits four
// parts of the rules at once: the shops, the packs' prices, the currencies,
// and (for the button that leads there) the front end.
import { useCallback, useEffect, useMemo, useState } from "react";
import { Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, Deck, FrontEnd, GameRules, PackRules, SetupSnapshot } from "../api/types";
import { ShopList } from "../campaigns/ShopEditor";
import { tidyCampaigns } from "../campaigns/model";
import type { CampaignRules, Shop as ShopData } from "../campaigns/types";
import { useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { actionsOf, startScreen, withButton } from "../frontend/model";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { PreviewButton } from "../live/PreviewButton";
import { CurrencyFields, NO_SHOP } from "../packs/ShopSettings";
import { tidyPacks } from "../packs/tidy";
import { EventDays } from "../shop/dates";
import { canSell, turnSellingOn } from "../shop/model";
import { CurrencyEditor } from "../progression/CurrencyEditor";
import { currencies, tidyProgression, usesOf } from "../progression/goals";
import type { ProgressionRules } from "../progression/goalTypes";
import { useApp } from "../state/AppContext";
import { useDraft } from "../studio/useDraft";
import { useUnsaved } from "../studio/unsaved";

interface Doc {
  campaigns: CampaignRules;
  packs?: PackRules;
  frontEnd?: FrontEnd;
  progression?: ProgressionRules;
}
const docOf = (r: GameRules): Doc => ({ campaigns: r.campaigns ?? {}, packs: r.packs, frontEnd: r.frontEnd, progression: r.progression });
const written = (d: Doc) => ({ campaigns: tidyCampaigns(d.campaigns), packs: d.packs && tidyPacks(d.packs), frontEnd: d.frontEnd, progression: tidyProgression(d.progression) });

export function Shop() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const { doc, commit, reset, undo, redo, canUndo, canRedo } = useDraft<Doc>({ campaigns: {} });
  const [open, setOpen] = useState<string | null>(null);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [removing, setRemoving] = useState<ShopData | null>(null);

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
        reset(docOf(s.rules));
        const shops = s.rules.campaigns?.shops ?? [];
        setOpen((shops.find((x) => !x.campaign) ?? shops[0])?.id ?? null);
      })
      .catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [load, reset]);

  const images = useMemo(() => assets.filter((a) => a.mime.startsWith("image/")), [assets]);
  const now = useMemo<SetupSnapshot | null>(() => snap && { ...snap, rules: { ...snap.rules, ...doc } }, [snap, doc]);
  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const dirty = !!snap && JSON.stringify(written(doc)) !== JSON.stringify(written(docOf(snap.rules)));
  useUnsaved(dirty);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !now) return <p className="muted">{status?.text ?? "Loading…"}</p>;
  const readOnly = project.readOnly;
  const host: FrontHost = { gameName: project.summary.name, snap: now, cards: cardMap, profile: null, ownership: null, run: () => {} };
  const sells = canSell(now.rules);
  const money = currencies(now.rules);
  const shops = doc.campaigns.shops ?? [];

  async function save() {
    setBusy(true);
    setStatus(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const next: GameRules = { ...(await api.getSetup()).rules };
      const parts = written(doc);
      for (const k of ["campaigns", "packs", "frontEnd", "progression"] as const) {
        if (parts[k]) Object.assign(next, { [k]: parts[k] });
        else delete next[k];
      }
      await api.saveRules(next);
      reset(docOf((await load()).rules));
      setStatus({ kind: "success", text: "Shop saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  const way = (s: ShopData) => {
    if (s.campaign || !doc.frontEnd?.enabled || doc.frontEnd.hub?.enabled || actionsOf(doc.frontEnd).some((a) => a.type === "shop" && a.shop === s.id)) return null;
    const start = startScreen(doc.frontEnd);
    if (!start) return null;
    return (
      <Notice kind="warning">
        No button leads to this shop yet.{" "}
        <button type="button" className="small" disabled={readOnly} onClick={() => commit({ ...doc, frontEnd: withButton(doc.frontEnd!, s.name, { type: "shop", shop: s.id }) })}>
          Add one to {start.name}
        </button>
      </Notice>
    );
  };

  return (
    <EventDays.Provider value={now.rules.live}>
      <PageHeader
        title="Shop"
        subtitle="Shops players of your published game browse: card packs, single cards, decks and more, on tabs you arrange."
        actions={
          <>
            <PreviewButton unsaved={dirty} />
            <button type="button" disabled={!canUndo} onClick={undo}>
              Undo
            </button>
            <button type="button" disabled={!canRedo} onClick={redo}>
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
      {shops.length > 0 && !sells && (
        <Notice kind="warning">
          {doc.packs?.enabled ? "The shop's currency is off" : "Card packs are off"}, so packs and decks cannot be sold.{" "}
          <button type="button" className="small" disabled={readOnly} onClick={() => commit({ ...doc, packs: turnSellingOn(now.rules) })}>
            Turn {doc.packs?.enabled ? "it" : "them"} on
          </button>
        </Notice>
      )}
      <details className="panel">
        <summary>
          Money: {money.length ? <strong>{money.map((m) => m.name || "No name").join(", ")}</strong> : "the game has no currency yet"}
        </summary>
        <div className="stack">
          {sells && (
            <fieldset className="stack tight" aria-label="The shop's own currency">
              <CurrencyFields value={doc.packs!.shop ?? NO_SHOP} images={images} disabled={readOnly} onChange={(shop) => commit({ ...doc, packs: { ...doc.packs!, shop } })} />
            </fieldset>
          )}
          <p className="small muted">Anything in a shop can cost any of these. An event currency is earned only on the days you choose, and can run out with the event.</p>
          <CurrencyEditor
            list={doc.progression?.currencies ?? []}
            images={images}
            disabled={readOnly}
            onChange={(currencies) => commit({ ...doc, progression: { ...doc.progression, currencies } })}
            onRemove={(c) => {
              const uses = usesOf(now.rules, { currency: c.id });
              if (uses.length) return setStatus({ kind: "error", text: `"${c.currency.name}" is still used by ${uses.slice(0, 4).join(", ")}${uses.length > 4 ? " and more" : ""}. Change that first.` });
              commit({ ...doc, progression: { ...doc.progression, currencies: doc.progression!.currencies!.filter((x) => x.id !== c.id) } });
            }}
          />
        </div>
      </details>
      <ShopList
        rules={doc.campaigns}
        snap={now}
        cards={cards}
        decks={decks}
        images={images}
        host={host}
        disabled={readOnly}
        open={open}
        onOpen={setOpen}
        onChange={(campaigns) => {
          // The first shop with packs and decks turns on what they need.
          const first = !shops.length && campaigns.shops?.[0]?.tabs?.length && !sells;
          commit({ ...doc, campaigns, ...(first ? { packs: turnSellingOn(now.rules) } : {}) });
        }}
        onDelete={setRemoving}
        onPacks={(packs) => commit({ ...doc, packs })}
        about={way}
      />
      {removing && (
        <ConfirmDialog
          title="Delete"
          message={`Delete the shop ${removing.name}? Undo brings it back until you leave this screen.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            const c = doc.campaigns;
            const gone = removing.id;
            commit({ ...doc, campaigns: { ...c, shops: shops.filter((s) => s.id !== gone), list: c.list?.map((x) => ({ ...x, stops: x.stops?.map((s) => (s.does.type === "shop" && s.does.shop === gone ? { ...s, does: { type: "shop", shop: "" } } : s)) })) } });
            setRemoving(null);
          }}
        />
      )}
    </EventDays.Provider>
  );
}
