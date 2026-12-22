// The back every card shares, as a picture: the game's card back image, or
// the plain back the table draws when it has none.
import { api } from "../api/client";
import type { SetupSnapshot } from "../api/types";
import { loadSvg } from "./printSheet";

/** The back as an SVG document filling `width` × `height`. */
export async function cardBackSvg(snap: SetupSnapshot, width: number, height: number): Promise<string> {
  const id = snap.rules.table?.cardBackAssetId;
  const head = `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">`;
  if (id) {
    try {
      return `${head}<image href="${await api.assetDataUrl(id)}" width="${width}" height="${height}" preserveAspectRatio="xMidYMid slice"/></svg>`;
    } catch {
      // The file is gone: use the plain back.
    }
  }
  const u = Math.min(width, height) / 25;
  return (
    `${head}<defs><pattern id="p" width="${u * 2}" height="${u * 2}" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><rect width="${u * 0.6}" height="${u * 2}" fill="#b48cff"/></pattern></defs>` +
    `<rect width="${width}" height="${height}" fill="#2b2140"/><rect width="${width}" height="${height}" fill="url(#p)"/>` +
    `<rect x="${u}" y="${u}" width="${width - u * 2}" height="${height - u * 2}" rx="${u}" fill="none" stroke="#ffffff" stroke-opacity="0.6" stroke-width="${u / 3}"/></svg>`
  );
}

export const loadCardBack = async (snap: SetupSnapshot, width: number, height: number) => loadSvg(await cardBackSvg(snap, width, height));
