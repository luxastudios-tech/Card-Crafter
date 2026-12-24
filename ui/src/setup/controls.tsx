// Small form controls used by the setup editors.
import { colorLink, linkedColor, PLAIN, plainColor, useGameStyle } from "../render/gameStyle";
import type { Asset, NamedFont } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";

export function NumberInput({
  label,
  name,
  value,
  onChange,
  allowEmpty,
  min,
  max,
  disabled,
}: {
  label: string;
  /** For screen readers, when the label alone does not say what it is about. */
  name?: string;
  value: number | null;
  onChange: (v: number | null) => void;
  allowEmpty?: boolean;
  min?: number;
  max?: number;
  disabled?: boolean;
}) {
  return (
    <label>
      {label}
      <input
        type="number"
        className="narrow"
        aria-label={name}
        value={value ?? ""}
        min={min}
        max={max}
        disabled={disabled}
        placeholder={allowEmpty ? "None" : undefined}
        onChange={(e) => {
          const raw = e.target.value;
          if (raw === "") onChange(allowEmpty ? null : 0);
          else if (!Number.isNaN(Number(raw))) onChange(Number(raw));
        }}
      />
    </label>
  );
}

/** A color. Inside a `StyleContext` it can also follow one of the game's style colors. */
export function ColorInput({ label, name = label, value, onChange, disabled }: { label: string; /** For screen readers, when no label is shown. */ name?: string; value: string; onChange: (v: string) => void; disabled?: boolean }) {
  const style = useGameStyle();
  const colors = style?.colors ?? [];
  const linked = linkedColor(value);
  const follows = colors.some((c) => c.id === linked) ? linked : null;
  const plain = plainColor(value, style);
  return (
    <label>
      {label}
      <span className="row">
        <span className="color-swatch" style={{ background: PLAIN.test(plain) ? plain : "transparent" }}>
          <input type="color" aria-label={`${name} picker`} value={PLAIN.test(plain) ? plain : "#000000"} onChange={(e) => onChange(e.target.value)} disabled={disabled} />
        </span>
        {!follows && <input className="narrow mono" aria-label={label ? undefined : `${name} color`} value={plain} onChange={(e) => onChange(e.target.value)} maxLength={7} disabled={disabled} />}
        {colors.length > 0 && (
          <select
            className={follows ? "style-pick" : "style-pick unset"}
            aria-label={`${name} from the style`}
            title="Follow a color of the game's style"
            value={follows ?? ""}
            disabled={disabled}
            onChange={(e) => {
              const c = colors.find((x) => x.id === e.target.value);
              onChange(c ? colorLink(c.id, c.color) : plain);
            }}
          >
            <option value="">Own color</option>
            {colors.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        )}
      </span>
    </label>
  );
}

export function IconPicker({ value, assets, onChange, disabled }: { value: string | null; assets: Asset[]; onChange: (v: string | null) => void; disabled?: boolean }) {
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  return (
    <label>
      Icon
      <ImageSelect label="Icon" kind="icons" value={value} images={images} onChange={onChange} disabled={disabled} emptyLabel="No icon" optionLabel={(a) => `${a.originalFilename} (${a.kind})`} />
    </label>
  );
}

export function Check({ label, checked, onChange, disabled }: { label: string; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <label className="check">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} disabled={disabled} />
      {label}
    </label>
  );
}

export function MoveButtons({ index, length, onMove, label, disabled }: { index: number; length: number; onMove: (from: number, to: number) => void; label: string; disabled?: boolean }) {
  return (
    <span className="move-buttons">
      <button type="button" className="icon" aria-label={`Move ${label} up`} disabled={disabled || index === 0} onClick={() => onMove(index, index - 1)}>
        ↑
      </button>
      <button type="button" className="icon" aria-label={`Move ${label} down`} disabled={disabled || index === length - 1} onClick={() => onMove(index, index + 1)}>
        ↓
      </button>
    </span>
  );
}

export function moveItem<T>(list: T[], from: number, to: number): T[] {
  const copy = [...list];
  const [x] = copy.splice(from, 1);
  copy.splice(to, 0, x);
  return copy;
}

/** The game's style fonts, for a font dropdown whose other values are asset ids. */
export function StyleFontOptions({ fonts }: { fonts: NamedFont[] }) {
  if (!fonts.length) return null;
  return (
    <optgroup label="Game style">
      {fonts.map((f) => (
        <option key={f.id} value={`style:${f.id}`}>
          {f.name}
        </option>
      ))}
    </optgroup>
  );
}
