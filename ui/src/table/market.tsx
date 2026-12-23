// Buying from a market: the price on a card that is for sale, and the button.
import type { GameRules, MatchCardView, MatchCommand, MatchView, SetupSnapshot, ZoneRole } from "../api/types";

/** How a zone looks on the table: a market's common deck looks like a deck. */
export const looksLike = (zone: string, role: ZoneRole, rules: GameRules): ZoneRole => (rules.markets?.some((m) => m.deck === zone) ? "deck" : role);

function priceText(card: MatchCardView, snap: SetupSnapshot): string {
  if (!card.price) return "";
  if (card.price.amount === 0) return "free";
  return `${card.price.amount} ${snap.resources.find((r) => r.id === card.price!.resource)?.name ?? ""}`.trim();
}

export function PriceBadge({ card, snap }: { card: MatchCardView; snap: SetupSnapshot }) {
  if (!card.price) return null;
  return <span className="badge price-badge">{priceText(card, snap)}</span>;
}

/** Buy it: for the viewing player, or in the developer view for the player whose turn it is. */
export function BuyCard({ card, view, snap, act }: { card: MatchCardView; view: MatchView; snap: SetupSnapshot; act: (cmd: MatchCommand, player?: number) => void }) {
  if (!card.price) return null;
  const can = !view.actions || (view.actions.buy ?? []).includes(card.instance);
  const buyer = view.actions ? undefined : view.activePlayer;
  return (
    <div className="row wrap">
      <button type="button" className="primary" disabled={!can} onClick={() => act({ type: "buy", instance: card.instance }, buyer)}>
        Buy ({priceText(card, snap)})
      </button>
      {!can && <span className="muted small">You can&apos;t buy it right now.</span>}
    </div>
  );
}
