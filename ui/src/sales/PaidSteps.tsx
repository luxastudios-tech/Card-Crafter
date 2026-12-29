// How a player buys something for real money: on the creator's page, and then
// with the code they got there. The same in the ready-drawn front end and in
// shops a creator designed.
import { useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import type { Paid } from "../campaigns/types";
import { Prize } from "../campaigns/StopScreen";
import { formatDate } from "../components/ui";
import { MAX_TYPED } from "../live/unlocks";
import type { Redeemed } from "../live/types";
import { siteOf } from "./paid";
import type { Purchase, StoreView } from "./types";
import "../styles/sales.css";

export interface PaidStepsProps {
  /** `<shop>/<item>`. */
  item: string;
  paid: Paid;
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  /** Missing or null: only looking, as in the studio's preview. */
  store?: () => Promise<StoreView | null>;
  openPage?: (item: string) => Promise<void>;
  redeem: (code: string) => Promise<Redeemed>;
  onGot: () => void;
}

const sentence = (e: unknown) => {
  const t = errorMessage(e);
  return t[0].toUpperCase() + t.slice(1) + (/[.!?]$/.test(t) ? "" : ".");
};

export function PaidSteps({ item, paid, snap, cards, store: load, openPage, redeem, onGot }: PaidStepsProps) {
  const [store, setStore] = useState<StoreView | null>(null);
  const [asked, setAsked] = useState(false);
  const [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [got, setGot] = useState<Redeemed | null>(null);
  useEffect(() => {
    let on = true;
    void (load?.() ?? Promise.resolve(null))
      .catch(() => null)
      .then((s) => {
        if (!on) return;
        setStore(s);
        setAsked(true);
      });
    return () => void (on = false);
  }, [load]);
  if (got)
    return (
      <section className="paid-steps" role="status" aria-label="What you got">
        <strong>{got.message}</strong>
        <ul className="paid-got">
          {got.rewards.map((r, i) => (
            <li key={i}>
              <Prize reward={r} snap={snap} cards={cards} />
            </li>
          ))}
        </ul>
      </section>
    );
  if (!asked) return <p className="paid-steps">Loading…</p>;
  if (!store)
    return (
      <p className="paid-steps">
        In the published game, players buy a code on your page here, and enter it to get this. In a preview nothing is sold.
      </p>
    );
  const page = paid.page || store.page;
  const use = async () => {
    setBusy(true);
    setError(null);
    try {
      setGot(await redeem(typed.trim()));
      onGot();
    } catch (e) {
      setError(sentence(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="paid-steps">
      <ol>
        <li>
          {page ? <>Buy a code on {siteOf(page)}, which opens in your browser.</> : <>Get a code from {store.seller}.</>}
          {page && (
            <button type="button" className="paid-go" onClick={() => openPage?.(item).catch((e) => setError(sentence(e)))}>
              Open the store page
            </button>
          )}
        </li>
        <li>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (!busy && typed.trim()) void use();
            }}
          >
            <label>
              Enter the code
              <input value={typed} maxLength={MAX_TYPED} placeholder="HB.ABCD-EFGH-JKMN-PQRS" autoComplete="off" spellCheck={false} onChange={(e) => setTyped(e.target.value)} />
            </label>
            <button type="submit" className="paid-go" disabled={busy || !typed.trim()}>
              {busy ? "Asking the store…" : "Use code"}
            </button>
          </form>
        </li>
      </ol>
      {error && (
        <p className="unlock-error" role="alert">
          {error}
        </p>
      )}
      <small>
        Sold by {store.seller}, not by LUXA Studios. If you are under 18, ask a parent first. The code is checked by {store.host}, which sees no name of yours; after a purchase the game asks there once a day whether it was refunded.
      </small>
    </div>
  );
}

/** What was bought with codes on this computer. */
export function Purchases({ list, name }: { list: Purchase[]; name: (item: string) => string | undefined }) {
  if (!list.length) return null;
  return (
    <section className="paid-list" aria-label="Your purchases">
      <strong>Your purchases</strong>
      <ul>
        {[...list].reverse().map((p) => (
          <li key={p.order}>
            {name(p.item) ?? "Something the game no longer sells"}, {formatDate(p.at)}
            {p.cancelled && " (cancelled by the seller)"}
          </li>
        ))}
      </ul>
    </section>
  );
}
