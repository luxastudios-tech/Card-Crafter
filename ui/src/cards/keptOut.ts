// Cards that only come up during a match, such as tokens. Pure, no React.
import { CARD_KEPT_OUT_KEY, type Card, type SetupSnapshot } from "../api/types";

/** Whether players may neither put a card in a deck nor collect it: its card type says so, or the card itself (same as the engine). */
export const keptOut = (card: Pick<Card, "values" | "cardTypeId">, snap: Pick<SetupSnapshot, "cardTypes">) => card.values[CARD_KEPT_OUT_KEY] === true || !!snap.cardTypes.find((t) => t.id === card.cardTypeId)?.data.restrictions?.keptOut;
