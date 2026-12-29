// "Buy this?": what it is, what the player has, and what is left after.
import { useState } from "react";
import { Inside } from "../live/Inside";
import { currencies } from "../progression/goals";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { ArtBox, Coin, Cta, num, sceneFor } from "./bits";
import { PaidSteps } from "../sales/PaidSteps";
import { useHub } from "./context";
import { costText, has, type Good } from "./goods";

const HOW_MANY = [1, 5, 10];

export function BuyDialog({ good: g, count, onClose }: { good: Good; count: number; onClose: () => void }) {
  const h = useHub();
  const [n, setN] = useState(count);
  const cost = g.price.amount * n;
  const have = has(h.data, g.price.currency);
  const left = have - cost;
  const money = currencies(h.snap.rules).find((c) => c.id === (g.price.currency ?? ""))?.name ?? "";
  const { buy } = g;
  const doIt = () => {
    onClose();
    const d = h.driver;
    const what = n > 1 ? `${n} × ${g.name}` : g.name;
    const packs = g.art.type === "pack" && g.buy.type !== "deck";
    void h
      .act(
        () => (buy.type === "pack" ? d.buyPacks(buy.pack, n) : buy.type === "deck" ? d.buyDeck(buy.deck) : buy.type === "look" ? d.buyLook(buy.look) : d.buyItem(buy.shop, buy.item, buy.deal)),
        g.unlocks ? `${what} ${n > 1 ? "are" : "is"} yours. Open it under Events.` : packs ? `${what} ${n > 1 ? "are" : "is"} waiting in Packs.` : `${what} is yours.`,
      )
      .then((ok) => ok && newsMayHaveCome());
  };
  return (
    <div className="hub-veil" onClick={(e) => e.target === e.currentTarget && onClose()} onKeyDown={(e) => e.key === "Escape" && onClose()}>
      <div className="hub-box buy" role="dialog" aria-modal="true" aria-label={`Buy ${g.name}`}>
        <div className="hub-buy-art">
          <i style={{ backgroundImage: `url("${sceneFor(g.id)}")` }} />
          <ArtBox art={g.art} w={300} h={420} />
        </div>
        <div className="hub-buy-words">
          <h2>{g.name}</h2>
          <p className="hub-text">{g.paid ? `${costText(h.snap, g)}. ${g.line}` : g.line}</p>
          {g.holds && (
            <ul className="hub-holds" aria-label="In it">
              {g.holds.map((x, i) => (
                <li key={i}>{x}</li>
              ))}
            </ul>
          )}
          {h.snap.rules.live?.unlockPacks?.filter((p) => g.unlocks?.includes(p.id)).map((p) => <Inside key={p.id} pack={p} snap={h.snap} cards={h.cards} />)}
          {g.many && (
            <div className="hub-qty" role="group" aria-label="How many">
              {HOW_MANY.map((q) => (
                <button key={q} type="button" aria-pressed={q === n} onClick={() => setN(q)}>
                  × {q}
                </button>
              ))}
            </div>
          )}
          {g.paid && buy.type === "item" ? (
            <PaidSteps item={`${buy.shop}/${buy.item}`} paid={g.paid} snap={h.snap} cards={h.cards} store={h.driver.store} openPage={h.driver.openStorePage} redeem={h.driver.redeemCode} onGot={() => void h.act(async () => newsMayHaveCome())} />
          ) : (
          <dl>
            <div>
              <dt>You have</dt>
              <dd>
                {num(have)} {money}
              </dd>
            </div>
            <div>
              <dt>{left >= 0 ? "After buying" : "You still need"}</dt>
              <dd>
                {num(Math.abs(left))} {money}
              </dd>
            </div>
          </dl>
          )}
          <div className="hub-row">
            <button type="button" className="hub-cta" autoFocus onClick={onClose}>
              {g.paid ? "Close" : "Not now"}
            </button>
            {!g.paid && <Cta hot disabled={left < 0 || h.busy} onClick={doIt} style={{ flex: 1 }}>
              {cost > 0 && <Coin id={g.price.currency} size={34} />}
              <span className="hub-hidden">Buy for {costText(h.snap, g, n)}</span>
              <span aria-hidden>{cost ? num(cost) : "Take it"}</span>
            </Cta>}
          </div>
        </div>
      </div>
    </div>
  );
}
