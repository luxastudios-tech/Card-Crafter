// The rulebook's words for the board (lanes or a grid) and the combat system.
import type { CombatSystem, GameRules, SetupSnapshot } from "../api/types";
import { fieldLabel, zoneName } from "../effects/describe";

const list = (xs: string[], word = "and") => (xs.length < 2 ? (xs[0] ?? "") : `${xs.slice(0, -1).join(", ")} ${word} ${xs[xs.length - 1]}`);
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const lines = (xs: (string | false)[]) => xs.filter(Boolean).map((x) => `- ${x}`).join("\n");
const typeNames = (snap: SetupSnapshot, ids: string[] | undefined) => (ids ?? []).flatMap((id) => snap.cardTypes.find((t) => t.id === id)?.name ?? []);

export function boardText(snap: SetupSnapshot): string {
  const b = snap.rules.board;
  if (!b) return "";
  const types = typeNames(snap, b.cardTypes);
  const who = types.length ? `${list(types)} cards` : "Cards";
  const zone = zoneName(snap, b.zone);
  const lanes = b.layout === "lanes";
  const names = Array.from({ length: b.columns }, (_, i) => b.names?.[i]?.trim() ?? "");
  const place = b.placement ?? { kind: "anywhere" };
  return [
    lanes
      ? `${who} in the ${zone} stand in ${count(b.columns, "lane")}. Each player has ${count(b.rows, "space")} of their own in every lane, across from the other side's.`
      : `${who} in the ${zone} stand on a grid of ${count(b.columns, "column")} and ${count(b.rows, "row")} that everyone shares. Each player sits at an edge of it.`,
    lines([
      lanes && names.some(Boolean) && `The lanes are ${list(names.map((n, i) => n || `lane ${i + 1}`))}.`,
      "There is room for one card on each space. A card attached to another lies with it.",
      place.kind === "ownRows" && `Play a card on the ${place.rows === 1 ? "row" : `${place.rows} rows`} nearest to you.`,
      place.kind === "nextToOwn" && `Play your first card ${lanes ? "on any of your spaces" : "at your own edge"}, and every other one next to a card of yours.`,
      "When no space is free, you cannot play a card there.",
    ]),
  ].join("\n\n");
}

export function combatSystemText(sys: CombatSystem, rules: GameRules, snap: SetupSnapshot, tapped: string): string {
  const phase = rules.phases.find((p) => p.id === sys.phase)?.name;
  const types = typeNames(snap, sys.cardTypes);
  const field = (id: string) => fieldLabel(snap, id);
  const life = snap.resources.find((r) => r.id === sys.resource)?.name ?? "resource";
  const cr = { attackCards: true, attackPlayers: true, blocking: true, ...rules.combat };
  const other = rules.players > 2 ? "another player" : "your opponent";
  const at = [cr.attackPlayers && other, cr.attackCards && "an enemy card"].filter((x): x is string => !!x);
  if (!at.length) return "";
  const reach = sys.reach ?? { kind: "anywhere" };
  const steps = [
    `Pick any number of your ${types.length ? `${list(types)} cards` : "cards"} and what each of them attacks: ${list(at, "or")}.${sys.taps ? ` An attacking card becomes ${tapped}.` : ""}`,
    cr.blocking && `The attacked player may block. A card that is not ${tapped} can block one attacker${sys.maxBlockers ? `, and at most ${count(sys.maxBlockers, "card")} can block the same attacker` : ""}.`,
    `Everyone deals damage at the same time. An attacker deals its ${field(sys.attack)} to the cards that block it, or to what it attacks when nothing does.${cr.blocking ? " When several cards block it, the attacking player splits the damage." : ""}${cr.blocking || (cr.attackCards && sys.fightBack) ? ` ${cr.blocking && cr.attackCards && sys.fightBack ? "Blockers and attacked cards" : cr.blocking ? "Blockers" : "Attacked cards"} deal their ${field(sys.defense || sys.attack)} back.` : ""}`,
  ].filter((x): x is string => !!x);
  return [
    `You can attack on your turn${phase ? `, in the ${phase} phase` : ""}${sys.once ? ", once each turn" : ""}.`,
    steps.map((s, i) => `${i + 1}. ${s}`).join("\n"),
    lines([
      `Damage lowers a card's ${field(sys.health)}, or a player's ${life}.`,
      !!sys.excess && "Damage past what destroys a card also hits the player who controls it.",
      !sys.atOnce && "A card cannot attack on the turn it comes into play.",
      `A ${tapped} card cannot attack.`,
      reach.kind === "lane" && `A card can only attack ${rules.board?.layout === "grid" ? "along its own column" : "in its own lane"}.`,
      reach.kind === "within" && `A card can only attack what is at most ${count(reach.spaces, "space")} away.`,
      !cr.blocking && "Attacks cannot be blocked.",
    ]),
  ].join("\n\n");
}
