import { open, save } from "@tauri-apps/plugin-dialog";

export async function pickFile(name: string, extensions: string[]): Promise<string | null> {
  const p = await open({ multiple: false, filters: [{ name, extensions }] });
  return typeof p === "string" ? p : null;
}

export const pickSaveFile = (defaultPath: string, name: string, extensions: string[]): Promise<string | null> => save({ defaultPath, filters: [{ name, extensions }] });
