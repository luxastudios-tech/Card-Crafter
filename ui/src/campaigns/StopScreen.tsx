// The screen of one stop, and the living parts creators place on it: the
// conversation, the choices, the rewards, the shop's goods.
import { useState, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { Dates, Card, FrontEnd, Screen, SetupSnapshot } from "../api/types";
import { isOn, timeLeft, whenText } from "../shop/dates";
import { FormattedText, FrontButton, FrontRoot, ScreenView, type CampaignBlock, type FrontHost } from "../frontend/ScreenRenderer";
import { amount } from "../packs/ShopSettings";
import { Inside } from "../live/Inside";
import { PackArt } from "../packs/PackArt";
import { LookArt } from "../progression/lookArt";
import { currencies, priceText, rewardText } from "../progression/goals";
import { itemPrice } from "../sales/paid";
import type { Money, Reward } from "../progression/goalTypes";
import { CardFace } from "../render/CardFace";
import { itemName } from "../live/model";
import { Storefront } from "../shop/Storefront";
import { stopScreen } from "./model";
import type { Shop, ShopItem, Step, Stop, StopView } from "./types";

/** One reward or thing for sale: the card itself, or its name on a tile. */
export function Prize({ reward: r, snap, cards, quiet }: { /** Only the picture. */ quiet?: boolean; reward: Reward; snap: SetupSnapshot; cards: Map<string, Card> }) {
  const card = r.type === "card" ? cards.get(r.cardId) : r.type === "deck" && r.coverCardId ? cards.get(r.coverCardId) : undefined;
  const unlock = r.type === "unlockPack" ? snap.rules.live?.unlockPacks?.find((p) => p.id === r.packId) : undefined;
  const look = r.type === "look" ? snap.rules.progression?.looks?.find((l) => l.id === r.lookId) : undefined;
  const icon = r.type === "currency" ? currencies(snap.rules).find((c) => c.id === (r.currency ?? ""))?.icon : undefined;
  return (
    <span className={`camp-prize ${r.type}`}>
      {card ? (
        <span className="camp-prize-art card">
          <CardFace card={card} snap={snap} />
        </span>
      ) : look ? (
        <span className="camp-prize-art">
          <LookArt look={look} defaultBack={snap.rules.table?.cardBackAssetId} />
        </span>
      ) : unlock ? (
        <span className="camp-prize-art unlock">
          <PackArt look={{ ...unlock.look, foil: false }} name={unlock.name} imageUrl={unlock.look.imageAssetId ? assetUrl(unlock.look.imageAssetId) : null} width={80} style={{ width: "auto", height: "100%" }} />
        </span>
      ) : (
        <span className="camp-prize-art coin" aria-hidden>
          {icon || { currency: "●", points: "★", packs: "▣", title: "❝", card: "?", look: "?", deck: "▤", unlockPack: "▣" }[r.type]}
        </span>
      )}
      {!quiet && <span>{rewardText(snap.rules, r, (id) => cards.get(id)?.name)}</span>}
    </span>
  );
}

/** A thing for sale: what it is, or its own name and picture, and what else is in the bundle. */
export function ItemArt({ item: i, snap, cards, decks }: { item: ShopItem; snap: SetupSnapshot; cards: Map<string, Card>; /** Names of decks, by id. */ decks?: Record<string, string> }) {
  const card = (id: string) => cards.get(id)?.name;
  const goods = [i.sells, ...(i.with ?? [])].map((r) => rewardText(snap.rules, r, card));
  const packs = (snap.rules.live?.unlockPacks ?? []).filter((p) => [i.sells, ...(i.with ?? [])].some((r) => r.type === "unlockPack" && r.packId === p.id));
  const all = [...goods, ...(i.decks ?? []).flatMap((d) => (decks?.[d] ? [`The deck ${decks[d]}`] : []))];
  return (
    <>
      {i.imageAssetId || i.name ? (
        <span className="camp-prize">
          {i.imageAssetId ? (
            <span className="camp-prize-art picture">
              <img src={assetUrl(i.imageAssetId)} alt="" draggable={false} />
            </span>
          ) : (
            <Prize reward={i.sells} snap={snap} cards={cards} quiet />
          )}
          <span>{i.name || goods[0]}</span>
        </span>
      ) : (
        <Prize reward={i.sells} snap={snap} cards={cards} />
      )}
      {(all.length > 1 || (i.name && all[0] !== i.name)) && (
        <ul className="store-bundle" aria-label="In it">
          {(i.name ? all : all.slice(1)).map((x, k) => (
            <li key={k}>{x}</li>
          ))}
        </ul>
      )}
      {packs.map((p) => (
        <Inside key={p.id} pack={p} snap={snap} cards={cards} />
      ))}
    </>
  );
}

export function MoneyRow({ money }: { money: Money[] }) {
  return (
    <span className="camp-money" aria-label="Your money">
      {money.filter((m) => !m.closed).map((m) => (
        <span key={m.id} title={timeLeft(m.until ? { until: m.until } : undefined) ?? undefined}>{amount(m.amount, m.name, m.icon)}</span>
      ))}
    </span>
  );
}

/** How long something is still there; the studio also says when it was or will be. */
export function TimeTag({ dates, everyDay }: { dates: Dates | undefined; everyDay?: boolean }) {
  const text = everyDay ? whenText(dates) : timeLeft(dates);
  return text ? <span className="store-time">{text}</span> : null;
}

export interface GoodsProps {
  shop: Shop;
  bought: Record<string, number>;
  money: Money[] | null;
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  busy?: boolean;
  /** `deal`: at today's deal's price. */
  onBuy: (i: ShopItem, deal?: boolean) => void;
  /** Names of the decks in bundles, by id. */
  decks?: Record<string, string>;
  block?: CampaignBlock;
  /** Only these of the shop's things: what stands in one tab. */
  items?: ShopItem[];
  /** The studio shows what is not on sale today too. */
  everyDay?: boolean;
}

const leftText = (left: number, every: ShopItem["limitEvery"]) => {
  const span = every === "day" ? " today" : every === "week" ? " this week" : "";
  return left ? `${left} left${span}` : `Sold out${span}`;
};

export function Goods({ shop, bought, money, snap, cards, busy, onBuy, block, items: all = shop.items, everyDay, decks }: GoodsProps) {
  const dealOnly = new Set((shop.daily?.picks ?? []).filter((p) => p.only).map((p) => p.item));
  const items = everyDay ? all : all?.filter((i) => isOn(i.dates) && !dealOnly.has(i.id));
  if (!items?.length) return <p className="camp-empty">Nothing is for sale here.</p>;
  return (
    <ul className="camp-goods" aria-label="For sale" style={shop.columns ? { gridTemplateColumns: `repeat(${shop.columns}, minmax(0, 1fr))` } : undefined}>
      {items.map((i) => {
        const left = i.limit === undefined || i.paid ? null : Math.max(0, i.limit - (bought[`${shop.id}/${i.id}`] ?? 0));
        const have = money?.find((m) => m.id === (i.price.currency ?? ""))?.amount ?? 0;
        const poor = !i.paid && money !== null && have < i.price.amount;
        const name = itemName(snap.rules, i, (id) => cards.get(id)?.name);
        const price = itemPrice(snap.rules, i);
        return (
          <li key={i.id} className={left === 0 || !isOn(i.dates) ? "sold-out" : undefined}>
            <TimeTag dates={i.dates} everyDay={everyDay} />
            {i.badge && <span className="store-badge">{i.badge}</span>}
            <ItemArt item={i} snap={snap} cards={cards} decks={decks} />
            {everyDay && dealOnly.has(i.id) && <small>Only as a daily deal</small>}
            {(i.stays || left !== null) && <small>{[i.stays && "Only for this campaign", left !== null && leftText(left, i.limitEvery)].filter(Boolean).join(" · ")}</small>}
            <FrontButton label={price} style={block?.style} disabled={busy || left === 0 || poor} onClick={() => onBuy(i)} name={`Buy ${name} for ${price}`} />
          </li>
        );
      })}
    </ul>
  );
}

export interface StopScreenProps {
  stop: Stop;
  state: StopView;
  shop?: Shop;
  /** The map, so a stop without its own screen looks like part of it. */
  map?: Screen;
  front: FrontEnd;
  host: FrontHost;
  bought: Record<string, number>;
  /** Null: everything can be paid (the studio's test). */
  money: Money[] | null;
  busy?: boolean;
  /** The battle was left in the middle. */
  fighting?: boolean;
  /** Asks for the deck of a battle played with the player's own decks. */
  deckChoice?: ReactNode;
  onStep: (s: Step) => void;
  onFight: () => void;
  onBack: () => void;
}

export function StopScreen(p: StopScreenProps) {
  const { stop, shop, host, front, onBack } = p;
  const [line, setLine] = useState(0);
  const [picks, setPicks] = useState<number[]>([]);
  const own = stop.does.type === "shop" ? shop?.screen : stop.screen;
  const screen = { ...(own ?? stopScreen(stop.does.type, "plain", p.map)), name: stop.name };
  const renderPart = StopScreenParts({ ...p, line, setLine, picks, setPicks });
  return (
    <FrontRoot front={front} className="camp-root">
      <ScreenView screen={screen} front={front} host={{ ...host, renderPart, run: (a) => (a.type === "back" ? onBack() : host.run(a)) }} />
    </FrontRoot>
  );
}

type PartsProps = Omit<StopScreenProps, "front" | "map"> & { line: number; setLine: (n: number) => void; picks: number[]; setPicks: (p: number[]) => void };

/** Draws each part of a stop; the designer shows them the same way. */
export function StopScreenParts(p: PartsProps): (b: CampaignBlock) => ReactNode {
  const { stop, state, shop, host, busy, onStep, onBack, line, setLine, picks, setPicks } = p;
  const { snap, cards } = host;
  const does = stop.does;
  const done = state.state === "done";
  const toPick = does.type === "reward" && !done ? does.pick : undefined;
  const finish = () => (done && does.type !== "conversation" ? onBack() : onStep({ type: "finish", stop: stop.id, picks: toPick ? picks : [] }));

  return (b) => {
    switch (b.part) {
      case "name":
        return <h2 className="heading">{does.type === "shop" && shop ? shop.name : stop.name}</h2>;
      case "money":
        return p.money?.length ? <MoneyRow money={p.money} /> : null;
      case "conversation": {
        if (does.type !== "conversation") return null;
        const l = does.lines[line];
        const last = line >= does.lines.length - 1;
        if (!l) return <FrontButton label="Go on" style={b.style} disabled={busy} onClick={finish} />;
        return (
          <div className={`camp-talk${l.right ? " right" : ""}${l.portraitAssetId ? " with-portrait" : ""}`} aria-live="polite">
            {l.portraitAssetId && <img key={l.portraitAssetId + line} className="camp-portrait" src={assetUrl(l.portraitAssetId)} alt={l.speaker || "The speaker"} />}
            <div className="camp-bubble">
              {l.speaker && <strong className="camp-speaker">{l.speaker}</strong>}
              <p key={line}>
                <FormattedText text={l.text} snap={snap} />
              </p>
              <div className="camp-talk-foot">
                <small>
                  {line + 1} of {does.lines.length}
                </small>
                {line > 0 && <FrontButton label="Back" style={b.style} disabled={busy} onClick={() => setLine(line - 1)} />}
                <FrontButton label={last ? "Go on" : "Next"} style={b.style} disabled={busy} onClick={() => (last ? finish() : setLine(line + 1))} />
              </div>
            </div>
          </div>
        );
      }
      case "choices":
        if (does.type !== "choice") return null;
        return (
          <div className="camp-choices" role="group" aria-label="Choices">
            {does.options.map((o) => (
              <button key={o.id} type="button" className={`front-button camp-choice${state.chosen === o.id ? " chosen" : ""}`} aria-pressed={state.chosen === o.id} disabled={busy || done} onClick={() => onStep({ type: "choose", stop: stop.id, option: o.id })}>
                <strong>{o.label}</strong>
                {o.text && (
                  <span>
                    <FormattedText text={o.text} snap={snap} />
                  </span>
                )}
              </button>
            ))}
          </div>
        );
      case "rewards": {
        const list = stop.rewards ?? [];
        const pays = does.type === "battle" ? (does.everyWin ?? []).filter((x) => x.amount > 0) : [];
        if (!list.length && !pays.length) return null;
        return (
          <div className={`camp-rewards${done ? " taken" : ""}`}>
            {list.length > 0 && <p>{done ? "You have been here." : toPick ? `Choose ${toPick} of ${list.length}` : does.type === "battle" ? "Win to get" : "You get"}</p>}
            <ul aria-label="Rewards">
              {list.map((r, i) => (
                <li key={i}>
                  {toPick ? (
                    <button
                      type="button"
                      className="camp-pick"
                      aria-pressed={picks.includes(i)}
                      onClick={() => setPicks(picks.includes(i) ? picks.filter((x) => x !== i) : toPick === 1 ? [i] : [...picks, i].slice(-toPick))}
                    >
                      <Prize reward={r.reward} snap={snap} cards={cards} />
                    </button>
                  ) : (
                    <Prize reward={r.reward} snap={snap} cards={cards} />
                  )}
                </li>
              ))}
            </ul>
            {pays.length > 0 && <p>Every win pays {pays.map((x) => priceText(snap.rules, x)).join(" and ")}</p>}
          </div>
        );
      }
      case "goods":
        return does.type === "shop" && shop ? <Storefront status={null} shop={shop} bought={p.bought} money={p.money} snap={snap} cards={cards} busy={busy} block={b} onBuy={(i) => onStep({ type: "buy", stop: stop.id, item: i.id })} /> : null;
      case "continue": {
        if (does.type === "battle") {
          const retry = state.payAgain && does.retry ? does.retry : null;
          const label = p.fighting ? "Back to the battle" : retry ? `Try again for ${priceText(snap.rules, retry)}` : b.label || (done ? "Fight again" : "Fight");
          return (
            <div className="camp-fight">
              {p.deckChoice}
              <FrontButton label={label} style={b.style} disabled={busy} onClick={p.onFight} />
            </div>
          );
        }
        if (does.type === "choice" || does.type === "conversation") return null;
        const label = b.label || (does.type === "shop" ? "Leave" : done ? "Back to the map" : "Take it");
        return <FrontButton label={label} style={b.style} disabled={busy || (!!toPick && picks.length !== toPick)} onClick={finish} />;
      }
    }
  };
}
