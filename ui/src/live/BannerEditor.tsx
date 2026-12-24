import type { Asset } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { ColorInput } from "../setup/controls";
import type { Banner } from "./types";

export function BannerEditor({ value: b, images, onChange, disabled, titleHint = "" }: { value: Banner; images: Asset[]; onChange: (b: Banner) => void; disabled?: boolean; /** What shows while the title is empty. */ titleHint?: string }) {
  const set = (patch: Partial<Banner>) => onChange({ ...b, ...patch });
  return (
    <div className="stack tight" role="group" aria-label="Banner">
      <div className="row wrap">
        <label>
          Title
          <input value={b.title ?? ""} maxLength={80} placeholder={titleHint} disabled={disabled} onChange={(e) => set({ title: e.target.value || undefined })} />
        </label>
        <label className="grow">
          Text
          <input value={b.text ?? ""} maxLength={300} disabled={disabled} onChange={(e) => set({ text: e.target.value || undefined })} />
        </label>
      </div>
      <div className="row wrap">
        <label>
          Picture
          <ImageSelect label="Banner picture" kind="backgrounds" value={b.imageAssetId ?? null} images={images} disabled={disabled} onChange={(id) => set({ imageAssetId: id ?? undefined })} />
        </label>
        <ColorInput label="Color" value={b.color ?? ""} disabled={disabled} onChange={(v) => set({ color: v || undefined })} />
      </div>
    </div>
  );
}
