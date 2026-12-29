// The Sales page's own commands.
import { Channel, invoke } from "@tauri-apps/api/core";
import type { TermsAgreement } from "../api/types";
import type { Sale, SalesView, SetUp } from "./types";

export const salesApi = {
  view: () => invoke<SalesView>("sales_view"),
  agree: (textSha256: string) => invoke<TermsAgreement>("agree_to_selling", { textSha256 }),
  savePage: (page: string) => invoke<SalesView>("save_store_page", { page }),
  openTokenPage: () => invoke<void>("open_token_page"),
  setUp: (token: string, account: string | null, on: (stage: string) => void) => {
    const progress = new Channel<{ stage?: string }>();
    progress.onmessage = (p) => p.stage && on(p.stage);
    return invoke<SetUp>("set_up_store", { token, account, progress });
  },
  /** False: it works, and could be renewed. */
  check: () => invoke<boolean>("check_store"),
  backUp: (path: string) => invoke<void>("back_up_store", { path }),
  restore: (path: string) => invoke<SalesView>("restore_store", { path }),
  makeCodes: (codes: { item: string; count: number; computers: number; note: string }) => invoke<string[]>("make_codes", { codes }),
  writeCodes: (path: string, codes: string[]) => invoke<void>("write_codes", { path, codes }),
  sales: (find: string, skip: number) => invoke<{ sales: Sale[]; more: boolean }>("list_sales", { find, skip }),
  change: (order: string, change: "cancel" | "free") => invoke<void>("change_sale", { order, change }),
};
