// A shop for single things outside campaigns, as a page of its own.
import type { FrontEnd } from "../api/types";
import { FrontButton, FrontRoot, ScreenView, type CampaignBlock, type FrontHost } from "../frontend/ScreenRenderer";
import type { Money } from "../progression/goalTypes";
import { Goods, MoneyRow } from "./StopScreen";
import { stopScreen } from "./model";
import type { Shop, ShopItem } from "./types";

export function SingleShop({ shop, bought, money, front, host, busy, onBuy, onBack }: { shop: Shop; bought: Record<string, number>; money: Money[]; front: FrontEnd; host: FrontHost; busy?: boolean; onBuy: (i: ShopItem) => void; onBack?: () => void }) {
  const renderPart = (b: CampaignBlock) => {
    if (b.part === "name") return <h2 className="heading">{shop.name}</h2>;
    if (b.part === "money") return money.length ? <MoneyRow money={money} /> : null;
    if (b.part === "goods") return <Goods shop={shop} bought={bought} money={money} snap={host.snap} cards={host.cards} busy={busy} block={b} onBuy={onBuy} />;
    if (b.part === "continue" && onBack) return <FrontButton label={b.label || "Leave"} style={b.style} onClick={onBack} />;
    return null;
  };
  return (
    <FrontRoot front={front} className="camp-root">
      <ScreenView screen={{ ...(shop.screen ?? stopScreen("shop")), name: shop.name }} front={front} host={{ ...host, renderPart, run: (a) => (a.type === "back" ? onBack?.() : host.run(a)) }} />
    </FrontRoot>
  );
}
