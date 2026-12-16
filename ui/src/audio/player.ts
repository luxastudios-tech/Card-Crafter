// Plays a game's sounds: short sound effects, and one music track at a time.
//
// Music is chosen by "claims": each screen that wants music (the front end's
// menus, a running match) claims it, and the newest claim plays. When the
// match screen closes, its claim goes and the menu music comes back. Tracks
// fade into each other.
//
// Audio goes through an <audio> element pointed at the asset URL. Tests swap
// the backend with `setAudioBackend`.
import { assetUrl } from "../api/client";
import type { SoundCue, SoundEvent, SoundRules } from "../api/types";
import { effectiveVolume, onSoundSettings, soundSettings } from "./settings";

export interface AudioHandle {
  volume: number;
  loop: boolean;
  play(): Promise<void> | void;
  pause(): void;
}

export interface AudioBackend {
  create(url: string): AudioHandle | null;
}

const browserBackend: AudioBackend = {
  create(url) {
    if (typeof Audio === "undefined" || /jsdom/i.test(typeof navigator === "undefined" ? "" : navigator.userAgent)) return null;
    const a = new Audio(url);
    a.preload = "auto";
    return a;
  },
};

let backend: AudioBackend = browserBackend;

/** Replace how sounds are played (tests). Returns the previous backend. */
export function setAudioBackend(b: AudioBackend | null): AudioBackend {
  const prev = backend;
  backend = b ?? browserBackend;
  return prev;
}

// Browsers may refuse to start audio before the person has clicked anything:
// such a start is tried again on the next click or key press.
let waiting: (() => void)[] = [];
function retryOnGesture(f: () => void) {
  if (typeof document === "undefined") return;
  if (!waiting.length) {
    const go = () => {
      document.removeEventListener("pointerdown", go, true);
      document.removeEventListener("keydown", go, true);
      const list = waiting;
      waiting = [];
      list.forEach((g) => g());
    };
    document.addEventListener("pointerdown", go, true);
    document.addEventListener("keydown", go, true);
  }
  waiting.push(f);
}

function start(h: AudioHandle, onBlocked?: () => void) {
  try {
    const p = h.play();
    if (p && typeof p.catch === "function") p.catch((e: unknown) => (e instanceof DOMException && e.name === "NotAllowedError" ? onBlocked?.() : undefined));
  } catch {
    /* a sound that can't play is left out */
  }
}

// ------------------------------------------------------------ effects

const MAX_AT_ONCE = 8;
let playing = 0;
const lastPlayed = new Map<string, number>();

/** Play one sound effect now. Repeats of the same sound within 50 ms are dropped. */
export function playCue(cue: SoundCue | undefined | null): void {
  if (!cue?.assetId) return;
  const v = effectiveVolume(soundSettings(), "effects", cue.volume ?? 100);
  if (v <= 0 || playing >= MAX_AT_ONCE) return;
  const now = Date.now();
  if (now - (lastPlayed.get(cue.assetId) ?? -1e9) < 50) return;
  lastPlayed.set(cue.assetId, now);
  const h = backend.create(assetUrl(cue.assetId));
  if (!h) return;
  h.volume = v;
  playing++;
  setTimeout(() => (playing = Math.max(0, playing - 1)), 1500);
  start(h);
}

/** Play the game's sound for an event, if it has one. */
export function playEvent(sound: SoundRules | undefined | null, event: SoundEvent): void {
  playCue(sound?.events?.[event]);
}

// ------------------------------------------------------------ music

interface Claim {
  id: number;
  cue: SoundCue | null;
}

const claims: Claim[] = [];
let nextClaim = 1;
let current: { assetId: string; cue: SoundCue; h: AudioHandle } | null = null;
const FADE_MS = 600;

function fade(h: AudioHandle, from: number, to: number, done?: () => void) {
  const steps = 12;
  let i = 0;
  const t = setInterval(() => {
    i++;
    try {
      h.volume = Math.max(0, Math.min(1, from + ((to - from) * i) / steps));
    } catch {
      /* ignore */
    }
    if (i >= steps) {
      clearInterval(t);
      done?.();
    }
  }, FADE_MS / steps);
}

function musicVolume(cue: SoundCue): number {
  return effectiveVolume(soundSettings(), "music", cue.volume ?? 100);
}

/** Play the newest claim's track (or nothing), fading from the old one. */
function applyMusic() {
  const cue = claims.length ? claims[claims.length - 1].cue : null;
  const want = cue && musicVolume(cue) > 0 ? cue : null;
  if (current && want && current.assetId === want.assetId) {
    current.cue = want;
    current.h.volume = musicVolume(want);
    return;
  }
  if (current) {
    const old = current.h;
    current = null;
    fade(old, old.volume, 0, () => old.pause());
  }
  if (!want) return;
  const h = backend.create(assetUrl(want.assetId));
  if (!h) return;
  h.loop = true;
  h.volume = 0;
  current = { assetId: want.assetId, cue: want, h };
  const begin = () => {
    if (current?.h !== h) return;
    start(h, () => retryOnGesture(begin));
    fade(h, 0, musicVolume(want));
  };
  begin();
}

onSoundSettings(() => applyMusic());

/** Ask for a music track (null: silence) until the returned release is called. */
export function claimMusic(cue: SoundCue | null): { update: (cue: SoundCue | null) => void; release: () => void } {
  const claim: Claim = { id: nextClaim++, cue };
  claims.push(claim);
  applyMusic();
  return {
    update(c) {
      if (c?.assetId === claim.cue?.assetId && c?.volume === claim.cue?.volume) return;
      claim.cue = c;
      applyMusic();
    },
    release() {
      const i = claims.indexOf(claim);
      if (i >= 0) claims.splice(i, 1);
      applyMusic();
    },
  };
}

/** The track playing now (tests and previews). */
export function currentMusic(): string | null {
  return current?.assetId ?? null;
}

// ------------------------------------------------------------ previews

let preview: AudioHandle | null = null;

/** Play a sound once at its own volume, stopping the last preview (editor play buttons). */
export function previewCue(cue: SoundCue): void {
  preview?.pause();
  const h = backend.create(assetUrl(cue.assetId));
  preview = h;
  if (!h) return;
  // Previews ignore the player's own settings, so a creator always hears
  // what they pick, at the volume they set for it.
  h.volume = 0.8 * (Math.min(100, Math.max(0, cue.volume ?? 100)) / 100);
  start(h);
}

export function stopPreview(): void {
  preview?.pause();
  preview = null;
}
