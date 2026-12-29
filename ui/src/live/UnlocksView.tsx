// "Enter a code" and the Unlock Packs a player has, with opening them.
// Homebrew Player shows it, and the studio previews it with a pretend player.
import { useEffect, useRef, useState } from "react";
import { assetUrl, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { playEvent } from "../audio/player";
import { Prize } from "../campaigns/StopScreen";
import { PackArt } from "../packs/PackArt";
import { PackOpener } from "../packs/PackOpener";
import { openingScene } from "../packs/scene";
import type { ProgressView, Reward } from "../progression/goalTypes";
import { Inside } from "./Inside";
import { sellsForMoney } from "../sales/paid";
import { Purchases } from "../sales/PaidSteps";
import type { Purchase, StoreView } from "../sales/types";
import { hasUnlockPacks, itemName } from "./model";
import { MAX_TYPED, waitingPacks } from "./unlocks";
import type { Redeemed, UnlockPack, Unlocked } from "./types";

interface Game {
  snap: SetupSnapshot;
  cards: Map<string, Card>;
}
const picture = (p: UnlockPack) => (p.look.imageAssetId ? assetUrl(p.look.imageAssetId) : null);

export function UnlocksView({ snap, cards, progress, onRedeem, onOpen, onChange, big, store }: Game & {
  progress: ProgressView | null;
  onRedeem: (code: string) => Promise<Redeemed>;
  onOpen: (pack: string) => Promise<Unlocked>;
  /** Something was given. */
  onChange?: (p: ProgressView) => void;
  /** The game's store, to list what was bought. */
  store?: () => Promise<StoreView | null>;
  /** On the ready-drawn front end's large stage. */
  big?: boolean;
}) {
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [got, setGot] = useState<Redeemed | null>(null);
  const [opening, setOpening] = useState<UnlockPack | null>(null);
  const [bought, setBought] = useState<Purchase[]>([]);
  const sells = sellsForMoney(snap.rules);
  useEffect(() => {
    if (sells) void store?.().then((s) => setBought(s?.bought ?? []), () => undefined);
  }, [sells, store, got]);
  const nameOf = (id: string) => {
    const i = snap.rules.campaigns?.shops?.flatMap((s) => (s.items ?? []).filter((x) => `${s.id}/${x.id}` === id))[0];
    return i && itemName(snap.rules, i, (c) => cards.get(c)?.name);
  };
  const packs = waitingPacks(snap.rules, progress);
  const redeem = async () => {
    setBusy(true);
    setError(null);
    setGot(null);
    try {
      const r = await onRedeem(typed.trim());
      setGot(r);
      setTyped("");
      onChange?.(r.progress);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className={big ? "unlocks big" : "unlocks"} aria-label="Codes and Unlock Packs">
      <form
        className="unlock-code"
        onSubmit={(e) => {
          e.preventDefault();
          if (!busy && typed.trim()) void redeem();
        }}
      >
        <label>
          Enter a code
          <input value={typed} maxLength={MAX_TYPED} autoComplete="off" autoCapitalize="characters" spellCheck={false} onChange={(e) => setTyped(e.target.value)} />
        </label>
        <button type="submit" className="unlock-go" disabled={busy || !typed.trim()}>
          Use code
        </button>
      </form>
      {error && (
        <p className="unlock-error" role="alert">
          {error[0].toUpperCase() + error.slice(1)}{/[.!?]$/.test(error) ? "" : "."}
        </p>
      )}
      {got && (
        <section className="unlock-got" role="status" aria-label="What you got">
          <strong>{got.message || "The code worked!"}</strong>
          {got.rewards.length > 0 && (
            <ul>
              {got.rewards.map((r, i) => (
                <li key={i}>
                  <Prize reward={r} snap={snap} cards={cards} />
                </li>
              ))}
            </ul>
          )}
        </section>
      )}
      {packs.length > 0 ? (
        <ul className="unlock-packs" aria-label="Your Unlock Packs">
          {packs.map(({ pack, count }) => (
            <li key={pack.id}>
              <PackArt look={pack.look} name={pack.name} imageUrl={picture(pack)} width={big ? 190 : 130} />
              <div>
                <strong>
                  {pack.name}
                  {count > 1 ? ` × ${count}` : ""}
                </strong>
                {pack.description && <p>{pack.description}</p>}
                <Inside pack={pack} snap={snap} cards={cards} />
                <button type="button" className="unlock-go" aria-label={`Open ${pack.name}`} onClick={() => setOpening(pack)}>
                  Open
                </button>
              </div>
            </li>
          ))}
        </ul>
      ) : (
        hasUnlockPacks(snap.rules) && <p className="unlock-none">You have no Unlock Packs right now.</p>
      )}
      <Purchases list={bought} name={nameOf} />
      {opening && <OpeningUnlock pack={opening} snap={snap} cards={cards} big={big} open={() => onOpen(opening.id)} onOpened={(u) => onChange?.(u.progress)} onDone={() => setOpening(null)} />}
    </div>
  );
}

/** Tearing it open and turning over what is in it. */
export function OpeningUnlock({ pack, snap, cards, open, onOpened, onDone, big, again }: Game & { pack: UnlockPack; open: () => Promise<Unlocked>; onOpened?: (u: Unlocked) => void; onDone: () => void; big?: boolean; /** The studio tries it as often as it likes. */ again?: () => void }) {
  const got = useRef<Reward[]>([]);
  return (
    <div className="pack-overlay" style={openingScene(snap)} role="dialog" aria-label={`Opening ${pack.name}`}>
      <h2>{pack.name}</h2>
      <PackOpener
        pack={pack}
        thing="Prize"
        imageUrl={picture(pack)}
        backUrl={null}
        {...(big ? { width: 430, cardWidth: 250 } : {})}
        onTear={() => playEvent(snap.rules.sound, "packOpen")}
        open={async () => {
          const u = await open();
          got.current = u.rewards;
          onOpened?.(u);
          return [u.rewards.map((_, i) => ({ cardId: String(i) }))];
        }}
        renderCard={(i) => (
          <span className="unlock-prize">
            <Prize reward={got.current[Number(i)]} snap={snap} cards={cards} />
          </span>
        )}
        onDone={onDone}
        onAgain={again}
        againLabel="Try again"
      />
    </div>
  );
}
