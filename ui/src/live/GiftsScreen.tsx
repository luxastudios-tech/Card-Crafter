// The daily gifts page the way its creator designed it. The Front End tab
// designs it with the same parts Homebrew Player shows.
import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { CardOwnership, FrontAction, PlayerProfile } from "../api/types";
import { FrontButton, FrontRoot, ScreenView, type FrontHost, type GiftBlock } from "../frontend/ScreenRenderer";
import { rewardArt } from "../hub/goods";
import { STAR } from "../hub/scenes";
import { useSize } from "../hub/Scaled";
import { PackArt } from "../packs/PackArt";
import { currencies, rewardText } from "../progression/goals";
import { timeUntil } from "../progression/GoalsView";
import type { Reward } from "../progression/goalTypes";
import { LookArt } from "../progression/lookArt";
import { applyStyle } from "../render/gameStyle";
import { CardFace } from "../render/CardFace";
import { clock } from "../shop/dates";
import { onlyUseful, ownGifts } from "./giftsDesign";
import type { LiveView } from "./types";

type Game = Pick<FrontHost, "snap" | "cards">;
export interface GiftPartsProps extends Game {
  state: NonNullable<LiveView["login"]>;
  busy?: boolean;
  onTake?: () => void;
}

/** What a player reads about a day. */
export const dayState = (i: number, s: GiftPartsProps["state"]) => (i < s.taken ? "taken" : i === s.taken && s.ready ? "ready" : "later");
export const DAY_WORDS = { taken: "taken", ready: "ready to take", later: "not yet" };

/** Draws each part of the page; the designer shows them the same way. */
export function giftParts(p: GiftPartsProps): (b: GiftBlock) => ReactNode {
  const login = p.snap.rules.live?.login;
  const days = login?.days ?? [];
  const words = (list: Reward[] | undefined) => (list ?? []).map((r) => rewardText(p.snap.rules, r, (id) => p.cards.get(id)?.name)).join(", ") || "nothing";
  const { taken, ready } = p.state;
  const over = !ready && taken >= days.length && !login?.again;
  return (b) => {
    switch (b.part) {
      case "name":
        return <h2 className="heading">{login?.name || "Daily gifts"}</h2>;
      case "days":
        return <Calendar block={b} {...p} />;
      case "note": {
        if (over) return <p>You have every gift.</p>;
        if (ready) return <p>Today: {words(days[taken]?.rewards)}</p>;
        const midnight = clock();
        midnight.setHours(24, 0, 0, 0);
        return (
          <p>
            In {timeUntil(midnight, clock())}: {words(days[taken >= days.length ? 0 : taken]?.rewards)}
          </p>
        );
      }
      case "take":
        return <FrontButton label={ready ? b.label || "Take today's gift" : over ? "All taken" : "Taken"} style={b.style} disabled={!ready || p.busy} onClick={p.onTake} />;
    }
  };
}

function Calendar({ block: b, snap, cards, state }: GiftPartsProps & { block: GiftBlock }) {
  const login = snap.rules.live?.login;
  const d = b.days ?? {};
  const [measure, size] = useSize<HTMLElement>();
  const list = useRef<HTMLOListElement>(null);
  const columns = d.columns ?? 7;
  // The day to take is in sight, also in a calendar that scrolls.
  useEffect(() => {
    const ol = list.current;
    const day = ol?.children[state.taken] as HTMLElement | undefined;
    if (ol && day && size.h) ol.scrollTop = day.offsetTop - (size.h - day.offsetHeight) / 2;
  }, [state.taken, size.h, columns]);
  const vars: Record<string, string | undefined> = {
    "--day": d.fill,
    "--day-line": d.border,
    "--today": d.readyFill,
    "--today-line": d.readyBorder,
    "--day-image": d.imageAssetId && `url("${assetUrl(d.imageAssetId)}")`,
  };
  const style = { ...vars, gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`, gap: `${d.gap ?? 1.6}cqh`, "--day-round": `${d.radius ?? 1.2}cqh` } as CSSProperties;
  return (
    <ol
      ref={(el) => {
        list.current = el;
        measure(el);
      }}
      className="gift-cal"
      aria-label={login?.name || "Daily gifts"}
      style={style}
    >
      {(login?.days ?? []).map((day, i) => {
        const is = dayState(i, state);
        const gifts = day.rewards ?? [];
        return (
          <li key={i} className={is} aria-label={`Day ${i + 1}: ${DAY_WORDS[is]}`}>
            <strong>{(b.label || "Day #").replaceAll("#", String(i + 1))}</strong>
            <span className="gift-cal-art" style={{ "--n": Math.max(1, gifts.length) } as CSSProperties} aria-hidden={!d.noWords || undefined}>
              {gifts.map((r, k) => (
                <GiftArt key={k} reward={r} snap={snap} cards={cards} width={size.w / columns / Math.max(1, gifts.length)} />
              ))}
            </span>
            {!d.noWords && <small>{gifts.length ? gifts.map((r) => rewardText(snap.rules, r, (id) => cards.get(id)?.name)).join(", ") : "Nothing"}</small>}
            {is === "taken" && (
              <span className="gift-cal-tick" aria-hidden>
                ✓
              </span>
            )}
          </li>
        );
      })}
    </ol>
  );
}

/** A gift's own picture: the card, the pack, the look, or the currency's. */
function GiftArt({ reward: r, snap, cards, width }: Game & { reward: Reward; /** The room for it in pixels; a pack sizes its words by it. */ width: number }) {
  const art = rewardArt(r, snap);
  const name = rewardText(snap.rules, r, (id) => cards.get(id)?.name);
  const n = "amount" in r ? r.amount : "count" in r ? r.count : 0;
  const card = art.type === "card" ? cards.get(art.cardId) : undefined;
  const coin = art.type === "money" ? currencies(snap.rules).find((c) => c.id === art.currency) : undefined;
  return (
    <span className="gift-art" role="img" aria-label={name} title={name}>
      {card ? (
        <span className="card">
          <CardFace card={card} snap={snap} />
        </span>
      ) : art.type === "pack" ? (
        <PackArt look={{ ...art.pack.look, foil: false }} name={art.pack.name} imageUrl={art.pack.look.imageAssetId ? assetUrl(art.pack.look.imageAssetId) : null} width={Math.max(24, width * 0.6)} style={{ width: "var(--pack)" }} />
      ) : art.type === "look" ? (
        <LookArt look={art.look} defaultBack={snap.rules.table?.cardBackAssetId} />
      ) : coin?.iconAssetId ? (
        <img src={assetUrl(coin.iconAssetId)} alt="" draggable={false} />
      ) : art.type === "money" ? (
        <span className="coin">{coin?.icon || "●"}</span>
      ) : (
        <img src={STAR} alt="" draggable={false} />
      )}
      {n > 1 && <b>{n.toLocaleString("en-US")}</b>}
    </span>
  );
}

export interface GiftsScreenProps extends GiftPartsProps {
  gameName: string;
  profile?: PlayerProfile | null;
  ownership?: CardOwnership[] | null;
  /** What buttons do. Missing where nothing can be opened: those buttons stay away. */
  run?: (a: FrontAction) => void;
  /** Closes the page, where it stands in a window. */
  onBack?: () => void;
}

/** The page as designed; nothing in a game without one. */
export function GiftsScreen({ gameName, profile, ownership, run, onBack, ...p }: GiftsScreenProps) {
  const front = applyStyle(p.snap.rules.frontEnd ?? {}, p.snap.rules.style);
  const own = ownGifts(p.snap.rules) && front.gifts;
  if (!own) return null;
  const screen = run ? own : onlyUseful(own, (a) => a.type === "back" && !!onBack);
  const host: FrontHost = { gameName, snap: p.snap, cards: p.cards, profile: profile ?? null, ownership: ownership ?? null, run: (a) => (a.type === "back" && onBack ? onBack() : run?.(a)), renderGift: giftParts(p) };
  return (
    <FrontRoot front={front} className={`gifts-own${front.hub?.enabled ? " realms-fonts" : ""}`}>
      <ScreenView screen={screen} front={front} host={host} />
    </FrontRoot>
  );
}
