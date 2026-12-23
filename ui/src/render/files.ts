// Writing drawn files into a folder without ever replacing one.

export const safeName = (s: string, fallback = "deck") => (s.trim() || fallback).replace(/[\\/:*?"<>|]+/g, "_").slice(0, 80);

/** Join a folder and a file name the way the folder's own path is written. */
export const inFolder = (folder: string, name: string) => `${folder.replace(/[\\/]+$/, "")}${folder.includes("\\") ? "\\" : "/"}${name}`;

/** Write `<name>.<ext>`, or `<name> (2).<ext>` and so on when it exists. Returns the path. */
export async function writeNew(folder: string, name: string, ext: string, write: (path: string) => Promise<string>): Promise<string> {
  for (let k = 1; ; k++) {
    try {
      return await write(inFolder(folder, `${name}${k > 1 ? ` (${k})` : ""}.${ext}`));
    } catch (e) {
      if ((e as { code?: string }).code !== "already_exists" || k > 99) throw e;
    }
  }
}
