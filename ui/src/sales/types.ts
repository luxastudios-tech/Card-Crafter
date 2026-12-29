import type { Paid, ShopItem } from "../campaigns/types";
import type { TermsView } from "../api/types";

export type { Paid };

/** A player's side: the store of the open game. */
export interface StoreView {
  /** The site that checks codes. */
  host: string;
  /** Where codes are sold; may be empty. */
  page: string;
  seller: string;
  bought: Purchase[];
}

export interface Purchase {
  order: string;
  /** `<shop>/<item>`; the game may not have it any more. */
  item: string;
  at: string;
  /** Undone by the seller, such as after a refund. */
  cancelled: boolean;
}

/** The creator's side. */
export interface SalesView {
  terms: TermsView;
  addon: boolean;
  store: { address: string; key: string; page?: string };
  /** This computer can make codes for the store. */
  keys: boolean;
  products: Product[];
}

export interface Product {
  id: string;
  shop: string;
  item: ShopItem;
  /** A second computer would get it all again. */
  spends: boolean;
  /** What players get depends on chance. */
  chance: boolean;
}

export interface SetUp {
  accounts?: { id: string; name: string }[];
  answers: boolean;
  view: SalesView;
}

export interface Sale {
  id: string;
  /** The last four letters of the code. */
  hint: string;
  item: string;
  note: string;
  computers: number;
  used: number;
  made: string;
  cancelled: string | null;
}
