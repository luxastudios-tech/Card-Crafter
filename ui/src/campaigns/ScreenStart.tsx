// The start of a stop's own screen: a ready one to pick, and what the
// living parts look like while designing.
import type { ReactNode } from "react";
import type { Deck, Screen } from "../api/types";
import { Storefront } from "../shop/Storefront";
import { sampleStatus } from "../shop/model";
import { FrontButton, type CampaignBlock, type FrontHost } from "../frontend/ScreenRenderer";
import { MoneyRow, StopScreenParts } from "./StopScreen";
import { SCREEN_PRESETS, lacksPart, neededPart, stopScreen } from "./model";
import { PART_LABELS } from "../frontend/model";
import type { Money } from "../progression/goalTypes";
import type { Shop, Stop, StopType } from "./types";

/** Pick a screen to start from; then `children` design it. */
export function ScreenStart({ type, screen, map, onChange, children }: { type: StopType; screen: Screen | undefined; /** The campaign's map, to start from its look. */ map?: Screen; onChange: (s: Screen | undefined) => void; children: (s: Screen) => ReactNode }) {
  const start = (id: string) => onChange(id === "map" ? stopScreen(type, "plain", map) : stopScreen(type, SCREEN_PRESETS.find((p) => p.id === id)!.id));
  return (
    <>
      <div className="row wrap">
        <label>
          {screen ? "Start again from" : "Start from"}
          <select value="" onChange={(e) => e.target.value && start(e.target.value)}>
            <option value="">Choose a look…</option>
            {map && <option value="map">Like the map</option>}
            {SCREEN_PRESETS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        {screen && (
          <button type="button" onClick={() => onChange(undefined)}>
            Use the plain screen
          </button>
        )}
        {lacksPart(screen, type) && <span className="small danger-text">Add {PART_LABELS[neededPart(type)].toLowerCase()}, or players cannot go on.</span>}
      </div>
      {screen ? children(screen) : <p className="muted">This stop shows a plain screen in the map&apos;s colors. Choose a look to design your own: pictures, moving scenery, texts and the stop&apos;s own parts can be placed anywhere.</p>}
    </>
  );
}

const PRETEND: Money[] = [];

/** The parts as they look in the designer. */
export function sampleParts(s: { kind: "shop"; name: string; shop: Shop; host: FrontHost; decks: Deck[] } | { kind: "stop"; stop: Stop; shop?: Shop; host: FrontHost }): (b: CampaignBlock) => ReactNode {
  const { snap, cards } = s.host;
  const money = (snap.rules.progression?.currencies ?? []).map((c) => ({ id: c.id, name: c.currency.name, icon: c.currency.icon ?? "", amount: 100 }));
  return (b) => {
    if (b.part === "money") return money.length ? <MoneyRow money={money} /> : <span className="camp-empty">Player&apos;s money</span>;
    if (s.kind === "shop") {
      if (b.part === "name") return <h2 className="heading">{s.name}</h2>;
      if (b.part === "goods") return <Storefront status={snap.rules.packs?.enabled ? sampleStatus(snap, s.decks) : null} shop={s.shop} bought={{}} money={null} snap={snap} cards={cards} block={b} onBuy={() => undefined} />;
      if (b.part === "continue") return <FrontButton label={b.label || "Leave"} style={b.style} />;
      return null;
    }
    const inner = StopScreenParts({ stop: s.stop, state: { id: s.stop.id, state: "open" }, shop: s.shop, host: s.host, bought: {}, money: PRETEND, line: 0, setLine: () => undefined, picks: [], setPicks: () => undefined, onStep: () => undefined, onFight: () => undefined, onBack: () => undefined })(b);
    return inner ?? <span className="camp-empty">{PART_LABELS[b.part]}</span>;
  };
}
