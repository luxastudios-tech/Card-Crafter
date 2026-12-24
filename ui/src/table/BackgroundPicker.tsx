// The table's background for one campaign, battle, run, tournament or event:
// one of Homebrew's pictures or one of the game's own.
import type { Asset } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { SCENES } from "../hub/scenes";
import type { Backing } from "../hub/types";

export function BackgroundPicker({ value, images, usual, disabled, onChange }: { value: Backing | undefined; images: Asset[]; /** What is behind the table when nothing is chosen, such as "The table's own". */ usual: string; disabled?: boolean; onChange: (b: Backing | undefined) => void }) {
  const scene = value?.imageAssetId ? undefined : value?.scene;
  return (
    <fieldset className="stack tight table-backgrounds">
      <legend>Table background</legend>
      <div className="popups-scenes">
        <button type="button" className="usual" aria-pressed={!scene && !value?.imageAssetId} disabled={disabled} onClick={() => onChange(undefined)}>
          {usual}
        </button>
        {SCENES.map((s) => (
          <button key={s.id} type="button" aria-label={s.name} title={s.name} aria-pressed={scene === s.id} disabled={disabled} style={{ backgroundImage: `url("${s.url}")` }} onClick={() => onChange({ scene: s.id })} />
        ))}
      </div>
      <label>
        Your own picture
        <ImageSelect label="Own table background" kind="backgrounds" value={value?.imageAssetId ?? null} images={images} emptyLabel="None" disabled={disabled} onChange={(id) => onChange(id ? { imageAssetId: id } : undefined)} />
      </label>
    </fieldset>
  );
}
