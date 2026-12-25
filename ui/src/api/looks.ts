// Commands for card looks, artwork and printing: credits, the frame library
// and the files the UI draws. The Rust side is `look_commands.rs`.
import { call } from "./client";
import type { Asset, AssetCredit, SetupItem, TemplateData, TemplateVersion } from "./types";

/** A card field a saved frame shows, so it can be matched to another card type's fields. */
export interface FrameField {
  id: string;
  label: string;
  kind: string;
}

export interface Frame {
  /** File name in the frames folder; names the frame in other calls. */
  file: string;
  name: string;
  savedAt: string;
  fields: FrameField[];
  data: TemplateData;
  /** Asset id in the layout -> data URL, for the preview. */
  images: Record<string, string>;
}

export interface FrameLibrary {
  frames: Frame[];
  problems: string[];
}

/** A picture file outside the project. */
export interface ArtFile {
  path: string;
  /** File name without its ending. */
  name: string;
  fileName: string;
  sizeBytes: number;
}
export interface ArtFolder {
  files: ArtFile[];
  /** Files that are not pictures. */
  others: number;
  cutShort: boolean;
}
/** An image field of a card, or of its back side. */
export interface ArtTarget {
  cardId: string;
  field: string;
  back: boolean;
}
export interface ImageChange extends ArtTarget {
  assetId: string | null;
}
export interface ArtReport {
  imported: number;
  reused: number;
  updated: number;
  problems: string[];
  /** The earlier pictures; `setCardImages` puts them back. */
  before: ImageChange[];
}

/** A template that follows another one. */
export interface FamilyLink {
  templateId: string;
  baseId: string;
  /** The base's version whose changes it has. */
  baseVersion: number;
  latestBaseVersion: number;
}
/** Something both a base and its variation changed; the variation's stays. */
export interface FamilyClash {
  /** Missing for the card itself (its size, its background). */
  componentId?: string;
  name: string;
  kind: "changed" | "removedInBase" | "removedHere" | "addedTwice";
  /** The settings both changed, such as "x" or "font.size". */
  settings: string[];
}
/** What taking the base's changes makes of a variation. */
export interface VariationUpdate {
  templateId: string;
  name: string;
  fromVersion: number;
  toVersion: number;
  before: TemplateData;
  after: TemplateData;
  /** It looks the same afterwards. */
  unchanged: boolean;
  clashes: FamilyClash[];
  /** It has unpublished changes, which are kept. */
  hasDraft: boolean;
}

export const looksApi = {
  setAssetCredit: (ids: string[], credit: AssetCredit) => call<number>("set_asset_credit", { ids, credit }),
  listFrames: () => call<FrameLibrary>("list_frames"),
  saveFrame: (name: string, data: TemplateData, fields: FrameField[]) => call<string>("save_frame", { name, data, fields }),
  /** The frame's layout, with its pictures and fonts imported into the open project. */
  useFrame: (file: string) => call<TemplateData>("use_frame", { file }),
  renameFrame: (file: string, name: string) => call<void>("rename_frame", { file, name }),
  removeFrame: (file: string) => call<string>("remove_frame", { file }),
  /** Writes a drawn file (png, jpg, pdf, json, html or txt) from base64. */
  writeExport: (destFile: string, data: string, overwrite: boolean) => call<string>("write_export", { destFile, data, overwrite }),
  printedSlips: () => call<Record<string, string>>("printed_slips"),
  markSlipsPrinted: (slips: Record<string, string>) => call<void>("mark_slips_printed", { slips }),
  /** The pictures in files and folders. */
  findArtwork: (paths: string[]) => call<ArtFolder>("find_artwork", { paths }),
  previewArtwork: (path: string) => call<string>("preview_artwork", { path }),
  applyArtwork: (picks: { path: string; targets: ArtTarget[] }[]) => call<ArtReport>("apply_artwork", { picks }),
  /** Saves an edited picture (a data URL) as a new asset; the original stays. */
  saveEditedAsset: (from: string, fileName: string, data: string, edits: unknown) => call<Asset>("save_edited_asset", { from, fileName, data, edits }),
  templateFamilies: () => call<FamilyLink[]>("template_families"),
  /** The base's version a variation last took; null for other templates. */
  variationBase: (id: string) => call<TemplateVersion | null>("variation_base", { id }),
  /** A new template that follows `baseId`; with `like`, as far along as that variation. */
  createVariation: (baseId: string, name: string, data: TemplateData, like: string | null = null) => call<SetupItem<TemplateData>>("create_variation", { baseId, like, name, data }),
  followTemplate: (id: string, baseId: string | null) => call<void>("follow_template", { id, baseId }),
  /** The variations of `id` that are behind it. */
  variationUpdates: (id: string) => call<VariationUpdate[]>("variation_updates", { id }),
  updateVariations: (id: string, ids: string[] | null) => call<string[]>("update_variations", { id, ids }),
  setCardImages: (changes: ImageChange[]) => call<ArtReport>("set_card_images", { changes }),
};

