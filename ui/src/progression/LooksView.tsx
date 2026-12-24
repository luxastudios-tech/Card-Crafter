// The looks of a game as a player sees them: what they have, what they can
// buy and what they can still earn, and their decks to dress.
import { timeLeft } from "../shop/dates";
import { useState } from "react";
import { errorMessage } from "../api/client";
import type { Deck, GameRules } from "../api/types";
import { Notice } from "../components/ui";
import { DeckStyleEditor } from "./DeckStyleEditor";
import { LOOK_KINDS, STYLE_SLOTS, priceText } from "./goals";
import type { DeckStyle, Goal, Look, ProgressView } from "./goalTypes";
import { LookArt } from "./lookArt";

/** The achievements and quests that give a look, by name (secret ones stay secret). */
function givenBy(rules: GameRules, look: Look): string {
  const p = rules.progression ?? {};
  const gives = (g: Goal) => !g.secret && g.rewards?.some((r) => r.type === "look" && r.lookId === look.id);
  const names = [...(p.achievements ?? []).filter(gives).map((g) => `"${g.name}"`), ...[...(p.quests?.daily ?? []), ...(p.quests?.weekly ?? [])].filter(gives).map((g) => `the quest "${g.name}"`)];
  return names.length ? `Reach ${names.join(" or ")}` : "Can be earned";
}

export function LooksView({
  rules,
  progress,
  onBuy,
  decks = [],
  onStyle,
  tableLook,
  onTableLook,
}: {
  rules: GameRules;
  progress: ProgressView;
  onBuy?: (lookId: string) => Promise<void>;
  decks?: (Deck & { style?: DeckStyle })[];
  onStyle?: (deckId: string, style: DeckStyle) => Promise<void>;
  /** The table design in use, by table look id; empty: the standard one. */
  tableLook?: string;
  onTableLook?: (id: string) => void;
}) {
  const looks = rules.progression?.looks ?? [];
  const owned = new Set(progress.looks);
  const [deckId, setDeckId] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const deck = decks.find((d) => d.id === deckId) ?? decks[0];
  const dressable = looks.some((l) => STYLE_SLOTS.some((s) => s.kind === l.kind));
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const canPay = (l: Look) => (progress.money.find((m) => m.id === (l.price?.currency ?? ""))?.amount ?? 0) >= (l.price?.amount ?? 0);
  return (
    <div className="stack looks" aria-label="Looks">
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {progress.money.length > 0 && <Balances money={progress.money} />}
      {dressable && deck && onStyle && (
        <section className="stack" aria-label="Dress a deck">
          <div className="row wrap">
            <h3>Dress a deck</h3>
            <select aria-label="Deck to dress" value={deck.id} onChange={(e) => setDeckId(e.target.value)}>
              {decks.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>
          <DeckStyleEditor rules={rules} name={deck.name} value={deck.style ?? {}} owned={owned} disabled={busy} onChange={(s) => void run(() => onStyle(deck.id, s))} />
        </section>
      )}
      {LOOK_KINDS.map(({ kind, many }) => {
        const list = looks.filter((l) => l.kind === kind);
        return (
          list.length > 0 && (
            <section key={kind} className="stack" aria-label={many}>
              <div className="row">
                <h3>{many}</h3>
                <span className="small muted">
                  {list.filter((l) => owned.has(l.id)).length} of {list.length}
                </span>
              </div>
              <ul className="look-grid">
                {list.map((l) => {
                  const have = owned.has(l.id);
                  const inUse = kind === "table" && have && !!l.tableLookId && tableLook === l.tableLookId;
                  return (
                    <li key={l.id} className={have ? "look" : "look locked"} aria-label={l.name}>
                      <span className="look-art">
                        <LookArt look={l} defaultBack={rules.table?.cardBackAssetId} />
                      </span>
                      <strong>{l.name}</strong>
                      {l.description && <span className="small">{l.description}</span>}
                      {!have && l.price && onBuy && (
                        <button type="button" className="small" aria-label={`Buy ${l.name}`} disabled={busy || !canPay(l)} onClick={() => void run(() => onBuy(l.id))}>
                          Buy for {priceText(rules, l.price)}
                        </button>
                      )}
                      {!have && !l.price && <span className="small muted">{givenBy(rules, l)}</span>}
                      {have && kind === "table" && onTableLook && (
                        <button type="button" className="small" aria-pressed={inUse} aria-label={inUse ? `Stop using ${l.name}` : `Use ${l.name}`} onClick={() => onTableLook(inUse ? "" : (l.tableLookId ?? ""))}>
                          {inUse ? "In use" : "Use"}
                        </button>
                      )}
                      {have && kind !== "table" && <span className="small muted">Yours</span>}
                    </li>
                  );
                })}
              </ul>
            </section>
          )
        );
      })}
      {looks.length === 0 && <p className="muted">This game has no looks to unlock.</p>}
    </div>
  );
}

export function Balances({ money }: { money: ProgressView["money"] }) {
  return (
    <div className="row wrap balances" aria-label="Your balances">
      {money.filter((m) => !m.closed).map((m) => (
        <span key={m.id} className="badge balance" title={timeLeft(m.until ? { until: m.until } : undefined) ?? undefined}>
          {m.name}: <strong>{m.amount}</strong>
          {m.icon ? ` ${m.icon}` : ""}
        </span>
      ))}
    </div>
  );
}
