// A small PDF writer: pages of JPEG pictures and thin black lines, with the
// trim and bleed boxes print shops read. A picture used many times is stored
// once. Positions are in points (1/72 inch) from the top left corner.

export const PT_PER_MM = 72 / 25.4;

export interface PdfImage {
  data: Uint8Array;
  /** Pixels. */
  width: number;
  height: number;
}
export interface PdfRect {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface PdfPage {
  width: number;
  height: number;
  images: (PdfRect & { image: string; upsideDown?: boolean })[];
  lines?: { x1: number; y1: number; x2: number; y2: number }[];
  /** Where the page is cut, when it is one card. */
  trim?: PdfRect;
}

const n = (v: number) => String(Math.round(v * 1000) / 1000);

export function writePdf(title: string, images: Map<string, PdfImage>, pages: PdfPage[]): Uint8Array {
  const parts: Uint8Array[] = [];
  const offsets: number[] = [];
  let size = 0;
  const encoder = new TextEncoder();
  const put = (p: Uint8Array | string) => {
    const b = typeof p === "string" ? encoder.encode(p) : p;
    parts.push(b);
    size += b.length;
  };
  const object = (id: number, dict: string, stream?: Uint8Array) => {
    offsets[id] = size;
    put(`${id} 0 obj\n`);
    if (stream) {
      put(`${dict.replace(/>>$/, ` /Length ${stream.length} >>`)}\nstream\n`);
      put(stream);
      put("\nendstream");
    } else put(dict);
    put("\nendobj\n");
  };
  const keys = [...images.keys()];
  const imageId = (key: string) => 4 + keys.indexOf(key);
  const pageId = (i: number) => 4 + keys.length + i * 2;

  // Bytes above 127 on the second line mark the file as binary.
  put("%PDF-1.6\n");
  put(new Uint8Array([0x25, 0xe2, 0xe3, 0xcf, 0xd3, 0x0a]));
  object(1, "<< /Type /Catalog /Pages 2 0 R >>");
  object(2, `<< /Type /Pages /Count ${pages.length} /Kids [${pages.map((_, i) => `${pageId(i)} 0 R`).join(" ")}] >>`);
  object(3, `<< /Title ${pdfText(title)} /Producer (Homebrew) >>`);
  for (const key of keys) {
    const im = images.get(key)!;
    object(imageId(key), `<< /Type /XObject /Subtype /Image /Width ${im.width} /Height ${im.height} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode >>`, im.data);
  }
  pages.forEach((p, i) => {
    const flip = (r: PdfRect) => ({ ...r, y: p.height - r.y - r.h });
    const draw = p.images.map((im) => {
      const { x, y, w, h } = flip(im);
      const matrix = im.upsideDown ? [-w, 0, 0, -h, x + w, y + h] : [w, 0, 0, h, x, y];
      return `q ${matrix.map(n).join(" ")} cm /I${imageId(im.image)} Do Q`;
    });
    const lines = (p.lines ?? []).map((l) => `${n(l.x1)} ${n(p.height - l.y1)} m ${n(l.x2)} ${n(p.height - l.y2)} l S`);
    const content = [...(lines.length ? ["q 0 G 0.4 w", ...lines, "Q"] : []), ...draw].join("\n");
    const box = (r: PdfRect) => `[${[r.x, r.y, r.x + r.w, r.y + r.h].map(n).join(" ")}]`;
    const full = { x: 0, y: 0, w: p.width, h: p.height };
    const used = [...new Set(p.images.map((im) => imageId(im.image)))];
    object(
      pageId(i),
      `<< /Type /Page /Parent 2 0 R /MediaBox ${box(full)}${p.trim ? ` /BleedBox ${box(full)} /TrimBox ${box(flip(p.trim))}` : ""} /Resources << /XObject << ${used.map((id) => `/I${id} ${id} 0 R`).join(" ")} >> >> /Contents ${pageId(i) + 1} 0 R >>`,
    );
    object(pageId(i) + 1, "<< >>", encoder.encode(content));
  });
  const start = size;
  const count = offsets.length;
  put(`xref\n0 ${count}\n0000000000 65535 f \n`);
  for (let id = 1; id < count; id++) put(`${String(offsets[id]).padStart(10, "0")} 00000 n \n`);
  put(`trailer\n<< /Size ${count} /Root 1 0 R /Info 3 0 R >>\nstartxref\n${start}\n%%EOF\n`);
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.length;
  }
  return out;
}

/** Any text as a PDF string (UTF-16 with its mark, in hex). */
function pdfText(s: string): string {
  let hex = "FEFF";
  for (let i = 0; i < s.length; i++) hex += s.charCodeAt(i).toString(16).padStart(4, "0");
  return `<${hex.toUpperCase()}>`;
}

export function toBase64(bytes: Uint8Array): string {
  const out: string[] = [];
  // A multiple of 3 bytes at a time, so the pieces join without padding.
  for (let i = 0; i < bytes.length; i += 0x6000) out.push(btoa(String.fromCharCode(...bytes.subarray(i, i + 0x6000))));
  return out.join("");
}
export function fromDataUrl(url: string): Uint8Array {
  const raw = atob(url.slice(url.indexOf(",") + 1));
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}
