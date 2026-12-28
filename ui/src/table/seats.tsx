// Matches with more than two players: the seats after the first two, on the
// start screens of the game table and the test bench.
import type { Card, Deck, DeckReport, MatchView, SetupItem, SetupSnapshot, BenchSetup } from "../api/types";
import { choiceOpponentId, type BossData, type OpponentData, type SeatChoice } from "../opponents/model";
import { DeckChoice, deckLooks, deckSize, expand, leaderOf, playerName, secondaryMismatch, secondaryOf } from "../routes/TestBench";
import { deckStyleOf } from "../progression/goals";
import { asSeatChoice, opponentDeck, OpponentPicker, seatsForStart } from "./computer";

export interface MoreSeat {
  deckId: string;
  secondaryId: string;
  name: string;
  computer: SeatChoice;
  /** The scenario the match starts from has a deck for this seat, so none is picked. */
  brought?: boolean;
}

const text = (x: unknown, max = 200) => (typeof x === "string" ? x.slice(0, max) : "");

/** The seats a saved setup has for the third player on, one for each the game needs. */
export function moreSeats(saved: unknown, players: number, brings?: (player: number) => boolean): MoreSeat[] {
  const list = Array.isArray(saved) ? (saved as Partial<MoreSeat>[]) : [];
  return Array.from({ length: Math.max(0, Math.min(8, players) - 2) }, (_, i) => ({
    deckId: text(list[i]?.deckId),
    secondaryId: text(list[i]?.secondaryId),
    name: text(list[i]?.name, 40),
    computer: asSeatChoice(list[i]?.computer),
    ...(brings?.(i + 2) ? { brought: true } : {}),
  }));
}

/** Most players one boss fights at once. */
export const MAX_BOSS_FIGHTERS = 3;

/** The seat among the first two that a boss plays, with its settings. */
export function bossAt(snap: SetupSnapshot, choices: SeatChoice[]): { seat: number; name: string; boss: BossData } | null {
  for (const [seat, c] of choices.entries()) {
    const o = (snap.aiOpponents as SetupItem<OpponentData>[]).find((x) => x.id === choiceOpponentId(c));
    if (o?.data.boss) return { seat, name: o.name, boss: o.data.boss };
  }
  return null;
}

/** How many players fight the boss: as chosen, else as many as the game has. */
export const bossFighters = (snap: SetupSnapshot, chosen: unknown): number => Math.min(MAX_BOSS_FIGHTERS, Math.max(1, typeof chosen === "number" && Number.isInteger(chosen) ? chosen : snap.rules.players - 1));

/**
 * The game as a match against a boss plays it: a seat for each player who
 * fights it, all on one team (as `engine::boss` in the core sets it up).
 * Without a boss, the game as it is.
 */
export function withBossSeats(snap: SetupSnapshot, choices: SeatChoice[], chosen: unknown): SetupSnapshot {
  const b = bossAt(snap, choices);
  // Two bosses against each other fight nobody together.
  if (!b || choices.every((c) => bossAt(snap, [c]))) return snap;
  const players = bossFighters(snap, chosen) + 1;
  const { teams: own, ...rules } = snap.rules;
  if (players === 2 && !own) return { ...snap, rules: { ...rules, players } };
  const teams = { ...own, seats: Array.from({ length: players }, (_, i) => (i === b.seat ? 1 : 0)), names: ["The team", b.name], turns: b.boss.turns ?? (own ? (own.turns ?? "alternate") : "together") };
  return { ...snap, rules: { ...rules, players, teams } };
}

/** Asks how many players fight the boss, when one is chosen. */
export function BossFighters({ snap, choices, value, onChange }: { snap: SetupSnapshot; choices: SeatChoice[]; value: unknown; onChange: (n: number) => void }) {
  if (withBossSeats(snap, choices, value) === snap) return null;
  return (
    <label title="They play together on this device. They win when the boss falls and lose when all of them are out.">
      Players against {bossAt(snap, choices)!.name}
      <select aria-label="Players against the boss" value={bossFighters(snap, value)} onChange={(e) => onChange(Number(e.target.value))}>
        {Array.from({ length: MAX_BOSS_FIGHTERS }, (_, i) => (
          <option key={i} value={i + 1}>
            {i === 0 ? "1 player" : `${i + 1} players together`}
          </option>
        ))}
      </select>
    </label>
  );
}

/** "Team 1" for a seat, in games with teams. */
export function seatTeam(snap: SetupSnapshot, seat: number): string | null {
  const t = snap.rules.teams;
  const team = t?.seats[seat];
  return t && team !== undefined ? t.names?.[team]?.trim() || `Team ${team + 1}` : null;
}

/** Which players are on which team, for the start screens. */
export function TeamsLine({ snap }: { snap: SetupSnapshot }) {
  const t = snap.rules.teams;
  if (!t) return null;
  const teams = [...new Set(t.seats)].sort();
  const parts = teams.map((team) => {
    const seats = t.seats.flatMap((s, i) => (s === team ? [i] : []));
    return `${seatTeam(snap, seats[0])} (${seats.map(playerName).join(", ")})`;
  });
  return <p className="small">Teams: {parts.join(" against ")}.</p>;
}

interface Props {
  snap: SetupSnapshot;
  decks: Deck[];
  cards: Map<string, Card>;
  reports: Record<string, DeckReport>;
  seats: MoreSeat[];
  onChange: (seats: MoreSeat[]) => void;
  editLink?: boolean;
  /** Ask for the players' names (the game table). */
  names?: boolean;
  /** Also list opponents hidden from players (the test bench). */
  showHidden?: boolean;
}

export function MoreSeats({ snap, decks, cards, reports, seats, onChange, editLink = true, names = false, showHidden = false }: Props) {
  if (seats.length === 0) return null;
  const set = (i: number, patch: Partial<MoreSeat>) => onChange(seats.map((s, k) => (k === i ? { ...s, ...patch } : s)));
  const pick = (id: string): Partial<MoreSeat> => {
    const paired = decks.find((d) => d.id === id)?.secondaryId;
    return { deckId: id, ...(paired && decks.some((d) => d.id === paired && d.kind === "secondary") ? { secondaryId: paired } : {}) };
  };
  return (
    <div className="grid-2">
      {seats.map((s, i) => {
        const player = playerName(i + 2);
        return (
          <div key={i} className="stack">
            {s.brought ? (
              <p className="muted">{player}&apos;s deck comes from the scenario.</p>
            ) : (
              <DeckChoice
                index={i + 2}
                decks={decks}
                cards={cards}
                reports={reports}
                value={s.deckId}
                editLink={editLink}
                onChange={(id) => set(i, pick(id))}
                secondary={snap.rules.deck.secondary ? { rule: snap.rules.deck.secondary, snap, value: s.secondaryId, onChange: (secondaryId) => set(i, { secondaryId }) } : undefined}
              />
            )}
            <div className="row wrap">
              {names && (
                <label>
                  {player} name
                  <input aria-label={`${player} name`} placeholder={s.computer ? "Computer" : player} maxLength={40} value={s.name} onChange={(e) => set(i, { name: e.target.value })} />
                </label>
              )}
              <OpponentPicker
                label={`${player} is played by`}
                value={s.computer}
                opponents={snap.aiOpponents as SetupItem<OpponentData>[]}
                nameOf={(id) => snap.resources.find((r) => r.id === id)?.name ?? snap.elements.find((e) => e.id === id)?.name ?? id}
                deckName={(id) => decks.find((d) => d.id === id)?.name}
                showHidden={showHidden}
                onChange={(computer, o) => {
                  const deck = opponentDeck(o);
                  set(i, { computer, ...(deck && decks.some((d) => d.id === deck) ? { deckId: deck } : {}) });
                }}
              />
            </div>
          </div>
        );
      })}
    </div>
  );
}

const decksOf = (seats: MoreSeat[], decks: Deck[], snap: SetupSnapshot) =>
  seats.map((s) => ({ brought: s.brought, main: s.brought ? undefined : decks.find((d) => d.id === s.deckId), second: s.brought ? null : secondaryOf(s.secondaryId, decks, snap) }));

/** Whether every seat has a deck it can start with. `scenario`: the match starts from one, which needs no secondary decks. */
export function moreSeatsReady(seats: MoreSeat[], decks: Deck[], snap: SetupSnapshot, scenario = false): boolean {
  return decksOf(seats, decks, snap).every(({ brought, main, second }) => brought || (!!main && deckSize(main) > 0 && (scenario || ((!snap.rules.deck.secondary?.required || !!second) && !secondaryMismatch(main, second ?? undefined, snap)))));
}

/** The seats' decks that break the deck rules. */
export function brokenDecks(seats: MoreSeat[], decks: Deck[], reports: Record<string, DeckReport>, snap: SetupSnapshot): Deck[] {
  return decksOf(seats, decks, snap)
    .flatMap(({ main, second }) => [main, second])
    .filter((d): d is Deck => !!d && !!reports[d.id] && !reports[d.id].valid);
}

/** A match start for the first two players, with the other seats added. */
export function withMoreSeats(start: BenchSetup, seats: MoreSeat[], decks: Deck[], cards: Card[], snap: SetupSnapshot): BenchSetup {
  if (seats.length === 0) return start;
  const chosen = decksOf(seats, decks, snap);
  const mains = chosen.map((c) => c.main);
  if (chosen.some((c) => !c.main && !c.brought)) throw new Error("A chosen deck no longer exists. Pick the decks again.");
  const who = seatsForStart(seats.map((s) => s.computer), snap.aiOpponents as SetupItem<OpponentData>[]);
  const first = start.decks.map((_, i) => i);
  const seconds = chosen.map((c) => (c.second ? expand(c.second.cards, cards) : []));
  const own = seats.map((s, i) => {
    const ai = who.levels[i];
    const name = s.name.trim() || (ai ? `Computer ${i + 3}` : "");
    return { ...(name ? { name } : {}), ...(ai ? { ai } : {}), ...deckStyleOf(mains[i], snap.rules), ...deckLooks(mains[i], chosen[i].second) };
  });
  const said = [...first.map((i) => start.seats?.[i] ?? {}), ...own];
  const opponents = [...first.map((i) => start.opponents?.[i] ?? null), ...(who.opponents ?? seats.map(() => null))];
  return {
    ...start,
    decks: [...start.decks, ...mains.map((d) => (d ? expand(d.cards, cards) : []))],
    leaders: [...first.map((i) => start.leaders?.[i] ?? null), ...mains.map((d) => (d ? leaderOf(d, cards, snap) : null))],
    ...(start.secondary?.length || seconds.some((x) => x.length) ? { secondary: [...first.map((i) => start.secondary?.[i] ?? []), ...seconds] } : {}),
    seats: said.some((s) => Object.keys(s).length > 0) ? said : [],
    ...(opponents.some((o) => o) ? { opponents } : {}),
  };
}

/** Buttons to let a teammate act now, in a turn a whole team has together. */
export function HandOverButtons({ view, disabled, nameOf, onHandOver }: { view: MatchView; disabled: boolean; nameOf: (p: number) => string; onHandOver: (player: number) => void }) {
  if (!view.handOver?.length || view.choice || view.priority || view.fight) return null;
  return (
    <>
      {view.handOver.map((p) => (
        <button key={p} type="button" disabled={disabled} title="Your team has its turn together: a teammate can act now, and you again afterwards" onClick={() => onHandOver(p)}>
          Let {nameOf(p)} act
        </button>
      ))}
    </>
  );
}

/** A whole team has the turn, and one of its players acts. */
export const teamActs = (view: MatchView) => !!view.teamTurns && (view.teams?.[view.players[view.activePlayer]?.team ?? -1]?.players.length ?? 0) > 1;

/** Whose turn it is: a player's, or a whole team's with who acts now. */
export function turnWords(view: MatchView, nameOf: (p: number) => string): string {
  const team = view.teams?.[view.players[view.activePlayer]?.team ?? -1];
  return team && teamActs(view) ? `${team.name}'s turn, ${nameOf(view.activePlayer)} acts` : `${nameOf(view.activePlayer)}'s turn`;
}

/** "Team 1" beside a player's name. */
export function TeamBadge({ view, player }: { view: MatchView; player: number }) {
  const team = view.teams?.[view.players[player]?.team ?? -1];
  return team ? <span className="badge">{team.name}</span> : null;
}

/** "Red team won" or the winners' names. */
export function winnersWords(view: MatchView, winners: number[], nameOf: (p: number) => string): string {
  if (winners.length === 0) return "no winner";
  const team = view.teams?.find((t) => t.players.length === winners.length && t.players.every((p) => winners.includes(p)));
  return `${team ? team.name : winners.map(nameOf).join(" and ")} won`;
}
