// Commands for card looks, artwork and printing: credits, the frame library
// and the files the UI draws. The Rust side is `look_commands.rs`.
import { call } from "./client";
import type { AssetCredit, TemplateData } from "./types";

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
};

