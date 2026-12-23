// Game setup, Rules, Teams: who plays together and what a team shares.
import type { GameRules, SetupSnapshot, TeamRules } from "../api/types";
import { Check } from "./controls";

/** Most players in a game with teams: the table has seats for that many. */
export const MAX_TEAM_PLAYERS = 4;

const FORMS: { id: string; label: string; seats: number[] }[] = [
  { id: "2v2", label: "2 against 2", seats: [0, 1, 0, 1] },
  { id: "1v2", label: "1 against 2", seats: [0, 1, 1] },
  { id: "1v3", label: "1 against 3", seats: [0, 1, 1, 1] },
];

export const teamName = (t: TeamRules, team: number) => t.names?.[team]?.trim() || `Team ${team + 1}`;

const counts = (t: TeamRules) => [...new Set(t.seats)].sort().map((team) => t.seats.filter((s) => s === team).length);
const formOf = (t: TeamRules) => FORMS.find((f) => f.seats.length === t.seats.length && f.seats.every((s, i) => s === t.seats[i]))?.id ?? "own";

/** The teams after the number of players changed: new seats join the teams in turn. */
export function fitTeams(teams: TeamRules | undefined, players: number): TeamRules | undefined {
  if (!teams || players < 2 || players > MAX_TEAM_PLAYERS) return teams;
  const seats = Array.from({ length: players }, (_, i) => teams.seats[i] ?? i % 2);
  if (new Set(seats).size < 2) seats[players - 1] = seats[0] === 0 ? 1 : 0;
  return { ...teams, seats };
}

export function teamSummary(rules: GameRules): string {
  if (!rules.teams) return "none: everyone plays for themselves";
  return `${counts(rules.teams).join(" against ")}, ${rules.teams.turns === "together" ? "each team has its turn together" : "teams take turns"}`;
}

export function TeamEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (patch: Pick<GameRules, "teams"> & Partial<GameRules>) => void }) {
  const t = rules.teams;
  const set = (patch: Partial<TeamRules>) => {
    const next = { ...t!, ...patch };
    if (!next.names?.some((n) => n.trim())) delete next.names;
    if (next.turns !== "together") delete next.turns;
    if (!next.shared?.length) delete next.shared;
    if (!next.seeHands) delete next.seeHands;
    onChange({ teams: next });
  };
  const choose = (id: string) => {
    if (!id) return onChange({ teams: undefined });
    const form = FORMS.find((f) => f.id === id);
    const players = form?.seats.length ?? Math.max(3, Math.min(MAX_TEAM_PLAYERS, rules.players));
    const seats = form?.seats ?? Array.from({ length: players }, (_, i) => i % 2);
    onChange({ players, teams: { ...t, seats } });
  };
  const form = t ? formOf(t) : "";
  const teams = t ? [...new Set(t.seats)].sort() : [];
  const setName = (team: number, name: string) => set({ names: Array.from({ length: Math.max(...teams) + 1 }, (_, k) => (k === team ? name : (t!.names?.[k] ?? ""))) });
  const resources = snap.resources.filter((r) => rules.resourceModes?.[r.id] !== "off");
  return (
    <div className="stack">
      <p className="muted small">Players can play in teams. A team wins together, and loses when its last player does; a player who is knocked out stays out. "Opponent" in abilities then means everyone on another team, and abilities can also name teammates and the whole team.</p>
      <label>
        Teams
        <select aria-label="Teams" value={form} disabled={disabled} onChange={(e) => choose(e.target.value)}>
          <option value="">None: everyone plays for themselves</option>
          {FORMS.map((f) => (
            <option key={f.id} value={f.id}>
              {f.label} ({f.seats.length} players)
            </option>
          ))}
          {form === "own" && <option value="own">As set below</option>}
        </select>
      </label>
      {t && (
        <>
          <div className="row wrap">
            {t.seats.map((team, i) => (
              <label key={i}>
                Player {i + 1}
                <select aria-label={`Team of player ${i + 1}`} value={team} disabled={disabled} onChange={(e) => set({ seats: t.seats.map((s, k) => (k === i ? Number(e.target.value) : s)) })}>
                  {Array.from({ length: Math.min(t.seats.length, MAX_TEAM_PLAYERS) }, (_, k) => (
                    <option key={k} value={k}>
                      {teamName(t, k)}
                    </option>
                  ))}
                </select>
              </label>
            ))}
          </div>
          {teams.length < 2 && <p className="small danger-text">Put players on at least two teams.</p>}
          <div className="row wrap">
            {teams.map((team) => (
              <label key={team}>
                Name of team {team + 1}
                <input value={t.names?.[team] ?? ""} placeholder={`Team ${team + 1}`} maxLength={40} disabled={disabled} onChange={(e) => setName(team, e.target.value)} />
              </label>
            ))}
          </div>
          <label>
            Turns
            <select aria-label="Team turns" value={t.turns ?? "alternate"} disabled={disabled} onChange={(e) => set({ turns: e.target.value as TeamRules["turns"] })}>
              <option value="alternate">Teams take turns, one player at a time</option>
              <option value="together">A whole team has its turn together</option>
            </select>
          </label>
          <p className="muted small">
            {t.turns === "together"
              ? "Everyone on the team untaps, draws and gets resources, and the turn moves on when all of them are done. The player acting can let a teammate go first at any time."
              : "After a player's turn, the next player of the next team has theirs. A player alone against several has every second turn."}
          </p>
          <fieldset disabled={disabled}>
            <legend>What a team shares</legend>
            <p className="muted small">A ticked resource is one amount for the whole team, with the starting amount of one player. Everything else is each player's own.</p>
            <div className="row wrap">
              {resources.map((r) => (
                <Check key={r.id} label={r.name} checked={!!t.shared?.includes(r.id)} onChange={(on) => set({ shared: on ? [...(t.shared ?? []), r.id] : (t.shared ?? []).filter((x) => x !== r.id) })} />
              ))}
              {resources.length === 0 && <span className="muted small">This game has no resources yet.</span>}
            </div>
          </fieldset>
          <Check label="Teammates see each other's hands and face-down cards" checked={!!t.seeHands} disabled={disabled} onChange={(seeHands) => set({ seeHands })} />
        </>
      )}
    </div>
  );
}
