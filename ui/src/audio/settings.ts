// The player's own sound settings, saved on this computer: whether sound is
// on, and master, sound effect and music volumes (0 to 100). A game's sounds
// play at their own volume times these.
const KEY = "cardforge.sound";

export interface SoundSettings {
  enabled: boolean;
  master: number;
  effects: number;
  music: number;
}

export const DEFAULT_SOUND_SETTINGS: SoundSettings = { enabled: true, master: 80, effects: 100, music: 60 };

const clamp = (v: unknown, d: number) => (typeof v === "number" && Number.isFinite(v) ? Math.min(100, Math.max(0, Math.round(v))) : d);

export function soundSettings(): SoundSettings {
  try {
    const raw = localStorage.getItem(KEY);
    const p = raw ? (JSON.parse(raw) as Partial<SoundSettings>) : {};
    const d = DEFAULT_SOUND_SETTINGS;
    return { enabled: typeof p.enabled === "boolean" ? p.enabled : d.enabled, master: clamp(p.master, d.master), effects: clamp(p.effects, d.effects), music: clamp(p.music, d.music) };
  } catch {
    return { ...DEFAULT_SOUND_SETTINGS };
  }
}

type Listener = (s: SoundSettings) => void;
const listeners = new Set<Listener>();

export function setSoundSettings(patch: Partial<SoundSettings>): SoundSettings {
  const next = { ...soundSettings(), ...patch };
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    /* storage unavailable: the change lasts for this screen only */
  }
  listeners.forEach((l) => l(next));
  return next;
}

export function onSoundSettings(l: Listener): () => void {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
}

/** Effective volume (0 to 1) of a sound at `volume` percent, for effects or music. */
export function effectiveVolume(s: SoundSettings, channel: "effects" | "music", volume = 100): number {
  if (!s.enabled) return 0;
  return (s.master / 100) * (s[channel] / 100) * (Math.min(100, Math.max(0, volume)) / 100);
}
