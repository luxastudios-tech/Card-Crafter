// The combat system at the table: picking attackers, blockers and how
// damage is split. The match says who can do what; this only offers it.
import { useEffect, useState } from "react";
import type { FightTarget, MatchCardView, MatchCommand, MatchView } from "../api/types";

type Act = (cmd: MatchCommand, player?: number) => void;

const cardOf = (view: MatchView, id: number) => view.zones.flatMap((z) => z.cards ?? []).find((c) => c.instance === id);
const nameOfCard = (view: MatchView, id: number) => {
  const c = cardOf(view, id);
  return c ? (c.hidden ? "Face-down card" : c.name) : "a card that is gone";
};
export const seatName = (view: MatchView, p: number) => view.players.find((x) => x.index === p)?.name || `Player ${p + 1}`;
const targetName = (view: MatchView, t: FightTarget) => (t.type === "player" ? seatName(view, t.player) : nameOfCard(view, t.instance));
const keyOf = (t: FightTarget) => (t.type === "player" ? `p${t.player}` : `c${t.instance}`);
const sameTarget = (a: FightTarget, b: FightTarget) => keyOf(a) === keyOf(b);

/** Names with a number behind them where two would read the same. */
function labelled(view: MatchView, ids: number[]): Map<number, string> {
  const names = ids.map((id) => nameOfCard(view, id));
  return new Map(ids.map((id, i) => [id, names.filter((n) => n === names[i]).length > 1 ? `${names[i]} (#${id})` : names[i]]));
}

/** What a card does in the attack going on, for a badge on it: "attacks Player 2". */
export function fightBadge(view: MatchView, instance: number): string | null {
  const a = view.fight?.attacks.find((x) => x.attacker === instance);
  if (a) return `attacks ${targetName(view, a.target)}`;
  const b = view.fight?.attacks.find((x) => x.blockers.includes(instance));
  return b ? `blocks ${nameOfCard(view, b.attacker)}` : null;
}

/** The command for a card dragged onto a card or player, if it can fight it. */
export function fightDrop(view: MatchView, dragged: number | null, on: FightTarget): MatchCommand | null {
  const c = view.combat;
  if (!c || dragged === null) return null;
  if (c.attack.some((a) => a.instance === dragged && a.targets.some((t) => sameTarget(t, on)))) return { type: "attack", instance: dragged, target: on };
  if (on.type === "card" && c.block.some((b) => b.instance === dragged && b.attackers.includes(on.instance))) return { type: "block", instance: dragged, attacker: on.instance };
  return null;
}

/** Whether a card can be dragged into the fight now. */
export const canFight = (view: MatchView, instance: number) => !!view.combat && (view.combat.attack.some((a) => a.instance === instance) || view.combat.block.some((b) => b.instance === instance));

/** Buttons in the card details: attack this, block that. */
export function FightButtons({ card, view, act }: { card: MatchCardView; view: MatchView; act: Act }) {
  const c = view.combat;
  const attack = c?.attack.find((a) => a.instance === card.instance);
  const block = c?.block.find((b) => b.instance === card.instance);
  if (!c || (!attack && !block)) return null;
  const now = view.fight?.attacks.find((a) => a.attacker === card.instance);
  const blocking = view.fight?.attacks.find((a) => a.blockers.includes(card.instance));
  const names = labelled(view, attack ? attack.targets.flatMap((t) => (t.type === "card" ? [t.instance] : [])) : (block?.attackers ?? []));
  return (
    <div className="stack tight">
      <h4>{attack ? "Attack" : "Block"}</h4>
      <div className="row wrap">
        {attack?.targets.map((t) => (
          <button key={keyOf(t)} type="button" aria-pressed={now ? sameTarget(now.target, t) : undefined} onClick={() => act({ type: "attack", instance: card.instance, target: t }, c.player)}>
            {t.type === "player" ? seatName(view, t.player) : names.get(t.instance)}
          </button>
        ))}
        {now && view.fight?.step === "attackers" && (
          <button type="button" onClick={() => act({ type: "attack", instance: card.instance, target: null }, c.player)}>
            Don&apos;t attack
          </button>
        )}
        {block?.attackers.map((id) => (
          <button key={id} type="button" aria-pressed={blocking?.attacker === id || undefined} onClick={() => act({ type: "block", instance: card.instance, attacker: id }, c.player)}>
            {names.get(id)}
          </button>
        ))}
        {blocking && view.fight?.step === "blockers" && (
          <button type="button" onClick={() => act({ type: "block", instance: card.instance, attacker: null }, c.player)}>
            Don&apos;t block
          </button>
        )}
      </div>
    </div>
  );
}

function Split({ view, attack, busy, act }: { view: MatchView; attack: NonNullable<MatchView["fight"]>["attacks"][number]; busy: boolean; act: Act }) {
  const set = attack.split.join(",");
  const [amounts, setAmounts] = useState(attack.split);
  useEffect(() => setAmounts(set === "" ? [] : set.split(",").map(Number)), [set]);
  const names = labelled(view, attack.blockers);
  const left = attack.power - amounts.reduce((n, x) => n + x, 0);
  const changed = amounts.join(",") !== set;
  return (
    <fieldset>
      <legend>
        {nameOfCard(view, attack.attacker)} deals {attack.power}
      </legend>
      <div className="row wrap">
        {attack.blockers.map((id, i) => (
          <label key={id}>
            To {names.get(id)}
            <input type="number" className="narrow" min={0} max={attack.power} value={amounts[i] ?? 0} disabled={busy} onChange={(e) => setAmounts(amounts.map((x, j) => (j === i ? Math.max(0, Math.round(Number(e.target.value)) || 0) : x)))} />
          </label>
        ))}
        {changed && (
          <button type="button" disabled={busy || left !== 0} onClick={() => act({ type: "splitDamage", attacker: attack.attacker, amounts }, view.combat!.player)}>
            Split it like this
          </button>
        )}
      </div>
      {left !== 0 && <p className="small danger-text">{left > 0 ? `${left} left to give out.` : `${-left} too many.`}</p>}
    </fieldset>
  );
}

/** The attack going on, and what the player who has to act can pick. */
export function FightPanel({ view, act, busy = false }: { view: MatchView; act: Act; busy?: boolean }) {
  const c = view.combat;
  const f = view.fight;
  if (!c || view.status.type !== "playing" || view.choice || (!f && c.attack.length === 0)) return null;
  const attackers = labelled(view, c.attack.map((a) => a.instance));
  const step = f?.step;
  const mine = c.fightOn;
  const heading = !f ? "Attack" : step === "attackers" ? `${seatName(view, f.player)} picks attackers` : step === "blockers" && f.waitsFor !== undefined ? `${seatName(view, f.waitsFor)} picks blockers` : step === "split" ? `${seatName(view, f.player)} splits the damage` : `${seatName(view, f.player)} attacks`;
  return (
    <div className="panel bench-choice fight-panel" role="region" aria-label="Attack">
      <strong>{heading}</strong>
      {f && f.attacks.length > 0 && (
        <ul className="plain-list small">
          {f.attacks.map((a) => (
            <li key={a.attacker}>
              <strong>{nameOfCard(view, a.attacker)}</strong> attacks {targetName(view, a.target)}
              {a.blockers.length > 0 ? `, blocked by ${a.blockers.map((b) => nameOfCard(view, b)).join(" and ")}` : a.blocked ? ", blocked" : ""}
            </li>
          ))}
        </ul>
      )}
      {(!f || step === "attackers") && c.attack.length > 0 && (
        <>
          <p className="muted small">Pick what each card attacks here, or drag a card onto its target.</p>
          <div className="fight-picks">
            {c.attack.map((a) => {
              const now = f?.attacks.find((x) => x.attacker === a.instance);
              const names = labelled(view, a.targets.flatMap((t) => (t.type === "card" ? [t.instance] : [])));
              return (
                <label key={a.instance}>
                  {attackers.get(a.instance)}
                  <select
                    aria-label={`${attackers.get(a.instance)} attacks`}
                    value={now ? keyOf(now.target) : ""}
                    disabled={busy}
                    onChange={(e) => act({ type: "attack", instance: a.instance, target: a.targets.find((t) => keyOf(t) === e.target.value) ?? null }, c.player)}
                  >
                    <option value="">Doesn&apos;t attack</option>
                    {a.targets.map((t) => (
                      <option key={keyOf(t)} value={keyOf(t)}>
                        {t.type === "player" ? seatName(view, t.player) : names.get(t.instance)}
                      </option>
                    ))}
                  </select>
                </label>
              );
            })}
          </div>
        </>
      )}
      {step === "blockers" && mine && (
        <>
          <p className="muted small">{c.block.length ? "Pick what each card blocks here, or drag a card onto an attacker." : "None of these cards can block."}</p>
          <div className="fight-picks">
            {c.block.map((b) => {
              const now = f!.attacks.find((x) => x.blockers.includes(b.instance));
              const names = labelled(view, b.attackers);
              const own = labelled(view, c.block.map((x) => x.instance));
              return (
                <label key={b.instance}>
                  {own.get(b.instance)}
                  <select aria-label={`${own.get(b.instance)} blocks`} value={now?.attacker ?? ""} disabled={busy} onChange={(e) => act({ type: "block", instance: b.instance, attacker: e.target.value ? Number(e.target.value) : null }, c.player)}>
                    <option value="">Doesn&apos;t block</option>
                    {b.attackers.map((id) => (
                      <option key={id} value={id}>
                        {names.get(id)}
                      </option>
                    ))}
                  </select>
                </label>
              );
            })}
          </div>
        </>
      )}
      {step === "split" && mine && f!.attacks.filter((a) => a.blockers.length > 1).map((a) => <Split key={a.attacker} view={view} attack={a} busy={busy} act={act} />)}
      {mine && f && (
        <div className="row wrap">
          <button type="button" data-tutorial-button="fightOn" className="primary" disabled={busy} onClick={() => act({ type: "fightOn" }, c.player)}>
            {step === "attackers" ? "Attack" : step === "blockers" ? (f.attacks.some((a) => a.blockers.length) ? "Done blocking" : "No blocks") : "Deal the damage"}
          </button>
          {step === "attackers" && f.attacks.length > 0 && (
            <span className="muted small">
              {f.attacks.length} {f.attacks.length === 1 ? "attacker" : "attackers"}
            </span>
          )}
        </div>
      )}
      {f && !mine && f.waitsFor !== undefined && f.waitsFor !== c.player && <p className="muted small">Waiting for {seatName(view, f.waitsFor)}.</p>}
    </div>
  );
}
