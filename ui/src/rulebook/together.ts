// The rulebook's words for teams and for phases in which everyone places
// cards in secret.
import type { SecretPhase, SetupSnapshot } from "../api/types";
import { fieldLabel } from "../effects/describe";

const list = (xs: string[]) => (xs.length < 2 ? (xs[0] ?? "") : `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}`);

export function teamsText(snap: SetupSnapshot): string {
  const t = snap.rules.teams;
  if (!t) return "";
  const teams = [...new Set(t.seats.slice(0, snap.rules.players))].sort((a, b) => a - b);
  const rows = teams.map((team) => {
    const seats = t.seats.flatMap((s, i) => (s === team && i < snap.rules.players ? [i + 1] : []));
    return `- **${t.names?.[team]?.trim() || `Team ${team + 1}`}:** ${seats.length === 1 ? "player" : "players"} ${list(seats.map(String))}`;
  });
  const shared = (t.shared ?? []).flatMap((id) => snap.resources.find((r) => r.id === id)?.name ?? []);
  const rules = [
    "Everyone on another team is an opponent.",
    t.turns === "together" ? "A team has its turn together: its players act in any order, and the turn ends when all of them are done." : "The teams take turns, and so do the players of a team: whoever waited longest is next.",
    shared.length ? `A team has one amount of ${list(shared)} that all its players share.` : "",
    t.seeHands ? "Players of a team may look at each other's hands." : "You may talk with your team, but do not show each other your hands.",
    "Players of a team win and lose the match together: a team plays on until its last player is out.",
  ];
  return `${rows.join("\n")}\n\n${rules.filter(Boolean).map((r) => `- ${r}`).join("\n")}`;
}

export function secretPhaseText(p: SecretPhase, snap: SetupSnapshot): string {
  const cards = p.cards ?? 1;
  const how = cards === 0 ? "as many cards from their hand as they can pay for" : cards === 1 ? "up to one card from their hand" : `up to ${cards} cards from their hand`;
  const order = p.order ? `the ${p.lowest ? "lowest" : "highest"} ${fieldLabel(snap, p.order)} first` : "one card from each player in turn, starting with the player whose turn it is";
  return `Everyone secretly places ${how} face down. When all are ready, show the cards and play them, ${order}.`;
}
