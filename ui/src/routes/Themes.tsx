// Themes: one click gives the menus, the shops, the campaign maps, the pack
// opening and the table one matching look. The pictures are the game's own
// screens, drawn the way players see them.
import { useCallback, useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { Navigate } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Card, Deck, FrontEnd, SetupSnapshot } from "../api/types";
import { CampaignMap } from "../campaigns/CampaignMap";
import { SingleShop } from "../campaigns/SingleShop";
import { freshView } from "../campaigns/model";
import { Notice, PageHeader } from "../components/ui";
import { ScreenThumb } from "../frontend/ScreenThumb";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { currentLook, restyle } from "../frontend/gameTheme";
import { startScreen } from "../frontend/model";
import { LOOKS, fromTemplate, type Look } from "../frontend/templates";
import { PreviewButton } from "../live/PreviewButton";
import { PackArt } from "../packs/PackArt";
import { DEFAULT_PACK_LOOK } from "../packs/model";
import { openingScene } from "../packs/scene";
import { currencies } from "../progression/goals";
import { applyStyle } from "../render/gameStyle";
import { Check } from "../setup/controls";
import { sampleDeals } from "../shop/Deals";
import { sampleStatus } from "../shop/model";
import { useApp } from "../state/AppContext";

export function Themes() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [look, setLook] = useState<Look | null>(null);
  const [all, setAll] = useState(false);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const load = useCallback(async () => {
    const [s, c, d] = await Promise.all([api.getSetup(), api.listCards({}), api.listDecks()]);
    setSnap(s);
    setCards(c);
    setDecks(d);
  }, []);
  useEffect(() => {
    void load().catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
    // Undo at the top of the window changes the game while this page is open.
    const again = () => void load().catch(() => undefined);
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [load]);
  const shown = useMemo<SetupSnapshot | null>(() => snap && (look ? { ...snap, rules: restyle(snap.rules, look, all) } : snap), [snap, look, all]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !shown) return <p className="muted">{status?.text ?? "Loading…"}</p>;
  const now = currentLook(snap.rules);

  async function apply() {
    if (!look) return;
    setBusy(true);
    setStatus(null);
    try {
      // The stored rules, so nothing else is changed.
      const latest = await api.getSetup();
      await api.saveRules(restyle(latest.rules, look, all));
      await load();
      setLook(null);
      setStatus({ kind: "success", text: `Your game now wears ${look.name}. Undo at the top of the window brings the old look back.` });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        title="Themes"
        subtitle="Give the whole game one look with one click: menus, shops, campaign maps, pack opening and the table. Pictures, layouts and texts stay as they are, and everything can be changed afterwards."
        actions={
          <>
            <PreviewButton unsaved={!!look} />
            <button type="button" className="primary" disabled={!look || busy || project.readOnly} onClick={() => void apply()}>
              {look ? `Use ${look.name} everywhere` : "Use it everywhere"}
            </button>
          </>
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      <div className="look-row" role="group" aria-label="Themes">
        <button type="button" className="look-chip" aria-pressed={!look} onClick={() => setLook(null)}>
          As it is{now ? `: ${now.name}` : ""}
        </button>
        {LOOKS.map((l) => (
          <button key={l.id} type="button" className="look-chip" aria-pressed={l.id === look?.id} onClick={() => setLook(l)}>
            <span className="dots" aria-hidden>
              {l.colors.map((c, i) => (
                <i key={i} style={{ background: c }} />
              ))}
            </span>
            {l.name}
          </button>
        ))}
      </div>
      <Check label="Also change what I colored by hand" checked={all} onChange={setAll} />
      <p className="small muted">{all ? "Screens, maps, stops, packs and the table lose the colors you chose for them. Pictures stay." : "Colors you chose yourself on single screens, maps, packs and the table stay."}</p>
      {shown.rules.frontEnd?.hub?.enabled && <p className="small muted">The Realms screens keep their own colors. A theme changes the campaign map, pack opening and the table.</p>}
      <GamePictures snap={shown} cards={cards} decks={decks} gameName={project.summary.name} />
    </>
  );
}

function GamePictures({ snap, cards, decks, gameName }: { snap: SetupSnapshot; cards: Card[]; decks: Deck[]; gameName: string }) {
  const rules = snap.rules;
  const front = applyStyle(rules.frontEnd ?? {}, rules.style);
  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const host: FrontHost = { gameName, snap, cards: byId, profile: null, ownership: null, run: () => undefined, designing: true };
  // A game without screens shows what a first one would look like.
  const home: FrontEnd = startScreen(front) ? front : fromTemplate("classic", front, rules, cards.slice(0, 5).map((c) => c.id));
  const shops = (rules.campaigns?.shops ?? []).filter((s) => !s.campaign);
  const shop = shops[0];
  const campaign = rules.campaigns?.list?.[0];
  const pack = rules.packs?.packs?.[0];
  const t = applyStyle(rules.table?.theme ?? {}, rules.style);
  return (
    <div className="theme-pictures" aria-label="Your game in this look">
      {!front.hub?.enabled && (
        <Picture title="Menus">
          <ScreenThumb screen={startScreen(home)!} front={home} host={host} />
        </Picture>
      )}
      {shop && (
        <Picture title="Shop">
          <div inert className="theme-screen">
            <SingleShop shop={shop} bought={{}} money={currencies(rules).map((c) => ({ id: c.id, name: c.name, icon: c.icon ?? "", amount: 500 }))} deals={sampleDeals(shop)} status={rules.packs?.enabled ? sampleStatus(snap, decks) : null} front={front} host={host} onBuy={() => undefined} onBack={() => undefined} />
          </div>
        </Picture>
      )}
      {campaign && (
        <Picture title="Campaign map">
          <div inert className="theme-screen">
            <CampaignMap campaign={applyStyle(campaign, rules.style)} view={freshView(campaign)} front={front} host={host} />
          </div>
        </Picture>
      )}
      <Picture title="Opening packs">
        <div className="theme-screen theme-packs" style={openingScene(snap)}>
          <PackArt look={applyStyle(pack?.look ?? DEFAULT_PACK_LOOK, rules.style)} name={pack?.name ?? "Booster"} imageUrl={pack?.look.imageAssetId ? assetUrl(pack.look.imageAssetId) : null} width={120} />
        </div>
      </Picture>
      <Picture title="Table">
        <div
          className="theme-screen theme-table"
          style={{ "--tb": t.backgroundColor, "--tm": t.matColor, "--tz": t.zoneColor, "--tl": t.zoneBorderColor, "--tt": t.textColor, "--ta": t.accentColor, "--tn": t.barColor, "--tbtn": t.buttonColor, "--tbt": t.buttonTextColor } as CSSProperties}
        >
          <span className="zone" />
          <span className="bar">
            Turn 1 <b>Player 1</b> <i>End turn</i>
          </span>
          <span className="zone" />
        </div>
      </Picture>
    </div>
  );
}

const Picture = ({ title, children }: { title: string; children: ReactNode }) => (
  <figure>
    {children}
    <figcaption>{title}</figcaption>
  </figure>
);
