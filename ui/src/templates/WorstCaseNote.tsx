// Under the designer's toolbar while the worst case is previewed: which text
// layers cannot hold it.
import type { SetupSnapshot, TemplateData } from "../api/types";
import { Notice } from "../components/ui";
import { overflowing } from "../render/componentLayout";
import { useFontsLoaded } from "../render/fonts";
import type { CardLike } from "../render/resolve";

export function WorstCaseNote({ doc, card, snap, onPick }: { doc: TemplateData; card: CardLike; snap: SetupSnapshot; onPick: (id: string) => void }) {
  useFontsLoaded();
  const bad = overflowing(doc, card, snap);
  if (!bad.length)
    return <p className="muted small" role="status">The longest name and texts, the biggest numbers and the most elements of your cards, all on one card. Every text fits.</p>;
  return (
    <Notice kind="warning">
      Text does not fit, even at its smallest size:{" "}
      {bad.map((c, i) => (
        <span key={c.id}>
          {i > 0 && ", "}
          <button type="button" className="link" onClick={() => onPick(c.id)}>
            {c.name || c.id}
          </button>
        </span>
      ))}
      . Make the box larger or allow smaller text.
    </Notice>
  );
}
