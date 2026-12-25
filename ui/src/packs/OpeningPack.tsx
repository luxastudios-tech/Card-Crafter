// Tearing packs open and turning their cards over, on top of whatever asked
// for it: the Packs screen, a shop, or a campaign.
import { useState } from "react";
import { assetUrl } from "../api/client";
import type { Card, CardPack, CardVersion, PackOpening, SetupSnapshot } from "../api/types";
import { playEvent } from "../audio/player";
import { CardFace } from "../render/CardFace";
import { versionCard, versionsOf } from "../render/versions";
import { PackOpener } from "./PackOpener";
import { openingScene } from "./scene";
import { packRules, rarityLook } from "./model";

/** As large as fits the stage without scrolling. */
const bigCard = (n: number) => (n <= 5 ? 280 : n <= 10 ? 230 : 150);

export function OpeningPack({ pack, count, snap, cards, open, onDone, again, big }: { pack: CardPack; count: number; snap: SetupSnapshot; cards: Map<string, Card>; open: () => Promise<PackOpening>; onDone: () => void; /** The player can open as many once more. */ again?: boolean; /** Drawn on the ready-drawn front end's large stage. */ big?: boolean }) {
  const [round, setRound] = useState(0);
  const foils = packRules(snap).foils ?? [];
  const face = (id: string, version?: CardVersion | null) => (cards.has(id) ? versionCard(cards.get(id)!, version ?? undefined) : undefined);
  return (
    <div className="pack-overlay" style={openingScene(snap)} role="dialog" aria-label={`Opening ${pack.name}`}>
      <h2>
        {pack.name}
        {count > 1 ? ` × ${count}` : ""}
      </h2>
      <PackOpener
        onTear={() => playEvent(snap.rules.sound, "packOpen")}
        key={round}
        pack={pack}
        count={count}
        {...(big ? { width: 430, cardWidth: bigCard(count * pack.cardsPerPack) } : {})}
        backUrl={snap.rules.table?.cardBackAssetId ? assetUrl(snap.rules.table.cardBackAssetId) : null}
        imageUrl={pack.look.imageAssetId ? assetUrl(pack.look.imageAssetId) : null}
        open={async () => {
          const o = await open();
          return o.packs.map((cs) =>
            cs.map((c) => ({
              cardId: c.cardId,
              isNew: c.new,
              foil: foils.find((f) => f.id === c.foil) ?? null,
              version: c.version ? (versionsOf(cards.get(c.cardId)?.values).find((v) => v.id === c.version) ?? null) : null,
            })),
          );
        }}
        rarityOf={(id, version) => rarityLook(pack, face(id, version), snap)}
        renderCard={(id, foil, version) => (face(id, version) ? <CardFace card={face(id, version)!} snap={snap} width="100%" foil={foil} live /> : null)}
        onDone={onDone}
        onAgain={again ? () => setRound((r) => r + 1) : undefined}
      />
    </div>
  );
}
