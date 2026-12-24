// Packs: the ones a player has, one of them up close, and opening it.
import { useState } from "react";
import { assetUrl } from "../api/client";
import type { CardPack, PackPayment } from "../api/types";
import { MAX_OPEN_AT_ONCE } from "../packs/model";
import { OpeningPack } from "../packs/OpeningPack";
import { PackArt } from "../packs/PackArt";
import { packsToday, payments } from "../packs/pay";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { timeLeft } from "../shop/dates";
import { Coin, Cta, cx, Go } from "./bits";
import { useHub, type Hub } from "./context";

const art = (p: CardPack) => (p.look.imageAssetId ? assetUrl(p.look.imageAssetId) : null);

/** How the player can open a pack right now, and how many. */
export function readyToOpen(h: Pick<Hub, "snap" | "data">, p: CardPack): { n: number; pay: PackPayment; text: string } {
  const status = h.data.packs!;
  const pay = payments(h.snap.rules.packs!, status);
  const given = status.granted?.[p.id] ?? 0;
  if (given > 0) return { n: given, pay: "granted", text: given === 1 ? "1 to open" : `${given} to open` };
  const points = pay.mostWithPoints(p);
  if (points > 0) return { n: points, pay: "points", text: pay.left === null ? "Open as many as you like" : `Costs ${pay.pointText(pay.pointCost(p) ?? 0)}` };
  return { n: 0, pay: "granted", text: "None left" };
}

export function Packs({ at }: { at?: string }) {
  const h = useHub();
  const { snap, data } = h;
  const status = data.packs;
  const all = status ? packsToday(snap.rules.packs?.packs ?? [], status).filter((p) => !p.campaignOnly || (status.granted?.[p.id] ?? 0) > 0) : [];
  const [id, setId] = useState(() => at ?? all.find((p) => (status?.granted?.[p.id] ?? 0) > 0)?.id ?? all[0]?.id);
  const [opening, setOpening] = useState<{ pack: CardPack; count: number; pay: PackPayment; round: number } | null>(null);
  const pack = all.find((p) => p.id === id) ?? all[0];
  if (!status || !pack)
    return (
      <>
        <h1 className="hub-title">Packs</h1>
        <p className="hub-text hub-nothing">There are no packs in this game right now.</p>
      </>
    );
  const now = readyToOpen(h, pack);
  const sold = h.goods.find((g) => g.buy.type === "pack" && g.buy.pack === pack.id);
  const many = Math.min(MAX_OPEN_AT_ONCE, now.n);
  const open = (count: number) => {
    if (h.driver.preview) return void h.act(async () => undefined);
    setOpening({ pack, count, pay: now.pay, round: 0 });
  };
  const facts = factsOf(pack, h);
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">Packs</h1>
        <span className="hub-space" />
        {h.tabs.includes("shop") && (
          <Cta onClick={() => h.go("shop", { at: "packs" })}>
            <Coin size={34} />
            Get more packs
          </Cta>
        )}
      </div>
      <div className="packs-body">
        <div className="hub-scroll packs-list" role="group" aria-label="Your packs">
          {all.map((p) => {
            const r = readyToOpen(h, p);
            return (
              <button key={p.id} type="button" className={cx("packs-row", !r.n && "nil")} aria-pressed={p.id === pack.id} onClick={() => setId(p.id)}>
                <PackArt look={p.look} name={p.name} imageUrl={art(p)} width={92} />
                <span>
                  <b>{p.name}</b>
                  <em>{r.text}</em>
                </span>
              </button>
            );
          })}
        </div>
        <div className="packs-big">
          <i className="hub-halo" />
          <div className="packs-float">
            <PackArt look={pack.look} name={pack.name} imageUrl={art(pack)} width={440} />
          </div>
        </div>
        <section className="packs-info" aria-label={pack.name}>
          <h2>{pack.name}</h2>
          {pack.description && <p className="hub-text">{pack.description}</p>}
          <div className="packs-facts">
            <b>In every pack</b>
            {facts.map((f, i) => (
              <span key={i}>{f}</span>
            ))}
          </div>
          {timeLeft(pack.dates) && <p className="hub-text">{timeLeft(pack.dates)} to get it.</p>}
          {now.n > 0 ? (
            <>
              <Go onClick={() => open(1)} style={{ width: "100%", height: 108 }}>
                Open
              </Go>
              {many > 1 && <Cta onClick={() => open(many)}>Open {many} at once</Cta>}
            </>
          ) : sold ? (
            <Cta hot onClick={() => h.buy(sold)} style={{ height: 76, fontSize: 32 }}>
              Buy some
            </Cta>
          ) : (
            <p className="hub-text">Win matches and finish quests to get more.</p>
          )}
        </section>
      </div>
      {opening && (
        <OpeningPack
          big
          key={opening.round}
          pack={opening.pack}
          count={opening.count}
          snap={snap}
          cards={h.cards}
          open={() => h.driver.openPack(opening.pack.id, opening.count, opening.pay)}
          onDone={() => {
            setOpening(null);
            void h.act(async () => newsMayHaveCome());
          }}
        />
      )}
    </>
  );
}

/** What a player finds in the pack, in a few short lines. */
export function factsOf(p: CardPack, h: Pick<Hub, "snap">): string[] {
  const names = (ids: string[]) => ids.flatMap((id) => h.snap.rarities.find((r) => r.id === id)?.name ?? []).join(" or ");
  const out = [`${p.cardsPerPack} ${p.cardsPerPack === 1 ? "card" : "cards"}${p.noDuplicates ? ", no two the same" : ""}`];
  for (const g of p.guarantees ?? []) {
    const what = names(g.rarityIds);
    if (what) out.push(g.every === 1 ? `At least ${g.count} ${what}` : `${what} at least once every ${g.every} packs`);
  }
  if (p.foilChance) out.push(`Each card has a ${p.foilChance}% chance of a foil`);
  return out;
}
