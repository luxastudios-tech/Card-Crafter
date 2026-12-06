// Small form controls used by the setup editors.
import type { Asset } from "../api/types";

export function NumberInput({
  label,
  value,
  onChange,
  allowEmpty,
  min,
  disabled,
}: {
  label: string;
  value: number | null;
  onChange: (v: number | null) => void;
  allowEmpty?: boolean;
  min?: number;
  disabled?: boolean;
}) {
  return (
    <label>
      {label}
      <input
        type="number"
        className="narrow"
        value={value ?? ""}
        min={min}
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

export function ColorInput({ label, value, onChange, disabled }: { label: string; value: string; onChange: (v: string) => void; disabled?: boolean }) {
  return (
    <label>
      {label}
      <span className="row">
        <span className="color-swatch" style={{ background: /^#[0-9a-f]{6}$/i.test(value) ? value : "transparent" }}>
          <input type="color" aria-label={`${label} picker`} value={/^#[0-9a-f]{6}$/i.test(value) ? value : "#000000"} onChange={(e) => onChange(e.target.value)} disabled={disabled} />
        </span>
        <input className="narrow mono" value={value} onChange={(e) => onChange(e.target.value)} maxLength={7} disabled={disabled} />
      </span>
    </label>
  );
}

export function IconPicker({ value, assets, onChange, disabled }: { value: string | null; assets: Asset[]; onChange: (v: string | null) => void; disabled?: boolean }) {
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  return (
    <label>
      Icon
      <select value={value ?? ""} onChange={(e) => onChange(e.target.value || null)} disabled={disabled}>
        <option value="">No icon</option>
        {images.map((a) => (
          <option key={a.id} value={a.id}>
            {a.originalFilename} ({a.kind})
          </option>
        ))}
        {value && !images.some((a) => a.id === value) && <option value={value}>(missing asset)</option>}
      </select>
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
