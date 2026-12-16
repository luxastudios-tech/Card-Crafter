// Match sounds: which sounds new match log entries play, and the hooks that
// play them and the battle or menu music.
import { frontId } from "../render/back";
import { createContext, useContext, useEffect, useRef } from "react";
import type { Card, MatchLogLine, MatchView, SetupSnapshot, SoundCue, SoundEvent, SoundRules } from "../api/types";
import { claimMusic, playCue } from "./player";

type Ev = NonNullable<MatchLogLine["event"]> & Record<string, unknown>;

/**
 * The sound events new log entries play, in order, each at most once per
 * update (five cards drawn at once play the draw sound once). Only events
 * the game has a sound for are returned. Pure, for tests.
 */
export function planSounds(lines: MatchLogLine[], view: MatchView, snap: SetupSnapshot, cards?: Map<string, Card>): SoundEvent[] {
  const events = snap.rules.sound?.events ?? {};
  const role = (zone: string) => view.zones.find((z) => z.zone === zone)?.role;
  const out: SoundEvent[] = [];
  const add = (e: SoundEvent) => {
    if (events[e] && !out.includes(e)) out.push(e);
  };
  for (const l of lines) {
    const e = l.event as Ev | undefined;
    if (!e) continue;
    switch (e.type) {
      case "matchStarted":
        add("matchStart");
        break;
      case "turnStarted":
        add("turnStart");
        break;
      case "cardPlayed":
        add("play");
        break;
      case "abilityActivated":
      case "abilityTriggered":
        add("ability");
        break;
      case "attacked":
        add("attack");
        break;
      case "blocked":
        add("block");
        break;
      case "damaged":
        add("damage");
        break;
      case "shuffled":
        add("shuffle");
        break;
      case "tokenCreated":
        add("token");
        break;
      case "cardMoved": {
        const from = e.from as { zone: string };
        const to = e.to as { zone: string };
        if (e.cause === "draw") add("draw");
        else if (e.cause === "discard") add("discard");
        else if (role(from.zone) === "play" && role(to.zone) !== "play" && e.cause !== "attached") {
          // A one-time card (a spell) moving away after it was played is not destroyed.
          const c = typeof e.cardId === "string" ? cards?.get(e.cardId) ?? cards?.get(frontId(e.cardId) ?? "") : undefined;
          const ty = c ? snap.cardTypes.find((t) => t.id === c.cardTypeId) : undefined;
          if (!(ty?.data.afterPlay && ty.data.afterPlay === to.zone && e.cause === "effect")) add("destroyed");
        }
        break;
      }
      case "matchEnded": {
        const winners = (e.winners as number[]) ?? [];
        if (!winners.length) break;
        const v = view.viewer;
        add(v.type === "player" && !winners.includes(v.player) ? "lose" : "win");
        break;
      }
    }
  }
  // An attack is an ability too: its own sound is enough.
  if (out.includes("attack") || out.includes("block")) return out.filter((e) => e !== "ability");
  return out;
}

/**
 * Play sounds for what happened since the last view of a match. The first
 * view only records where the log is: past events never play.
 */
export function useTableSounds(view: MatchView | null | undefined, snap: SetupSnapshot | null, cards?: Map<string, Card>) {
  const lastSeq = useRef<number | null>(null);
  useEffect(() => {
    if (!view) {
      lastSeq.current = null;
      return;
    }
    const top = view.log.length ? view.log[view.log.length - 1].seq : 0;
    const prev = lastSeq.current;
    lastSeq.current = top;
    if (prev === null || top <= prev || !snap?.rules.sound?.events) return;
    const plan = planSounds(
      view.log.filter((l) => l.seq > prev),
      view,
      snap,
      cards,
    );
    const events = snap.rules.sound.events;
    // A little apart, so a play followed by damage is heard as two sounds.
    plan.forEach((e, i) => (i === 0 ? playCue(events[e]) : setTimeout(() => playCue(events[e]), i * 140)));
  }, [view, snap]);
}

/** While `on`, ask for this music (null: silence). The newest screen asking wins. */
export function useMusic(cue: SoundCue | null | undefined, on = true) {
  const claim = useRef<ReturnType<typeof claimMusic> | null>(null);
  useEffect(() => {
    if (!on) return;
    claim.current = claimMusic(cue ?? null);
    return () => {
      claim.current?.release();
      claim.current = null;
    };
  }, [on]);
  useEffect(() => {
    claim.current?.update(cue ?? null);
  }, [cue?.assetId, cue?.volume]);
}

/** The game's sounds, for buttons deep inside a front end. */
export const GameSoundContext = createContext<SoundRules | null>(null);

export function useGameSound(): SoundRules | null {
  return useContext(GameSoundContext);
}
