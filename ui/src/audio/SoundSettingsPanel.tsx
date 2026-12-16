// The player's own sound settings: sound on or off, and master, sound
// effect and music volumes. Saved on this computer.
import { useEffect, useState } from "react";
import { onSoundSettings, setSoundSettings, soundSettings, type SoundSettings } from "./settings";

/** Current sound settings, following changes made anywhere. */
export function useSoundSettings(): [SoundSettings, (patch: Partial<SoundSettings>) => void] {
  const [s, setS] = useState(soundSettings);
  useEffect(() => onSoundSettings(setS), []);
  return [s, (patch) => setSoundSettings(patch)];
}

/** A "Sound" checkbox for table bars. */
export function SoundToggle({ label = "Sound" }: { label?: string }) {
  const [s, set] = useSoundSettings();
  return (
    <label className="check">
      <input type="checkbox" checked={s.enabled} onChange={(e) => set({ enabled: e.target.checked })} />
      {label}
    </label>
  );
}

export function SoundSettingsPanel() {
  const [s, set] = useSoundSettings();
  const slider = (key: "master" | "effects" | "music", label: string) => (
    <label className="sound-setting">
      <span>{label}</span>
      <input type="range" aria-label={`${label} volume`} min={0} max={100} step={5} value={s[key]} disabled={!s.enabled} onChange={(e) => set({ [key]: Number(e.target.value) })} />
      <span className="muted small">{s[key]}%</span>
    </label>
  );
  return (
    <div className="stack sound-settings" aria-label="Sound settings">
      <label className="check">
        <input type="checkbox" checked={s.enabled} onChange={(e) => set({ enabled: e.target.checked })} />
        Play sound and music
      </label>
      {slider("master", "Master")}
      {slider("effects", "Sound effects")}
      {slider("music", "Music")}
    </div>
  );
}
