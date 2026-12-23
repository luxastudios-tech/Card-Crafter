// "Where this card is used": decks, packs, other cards and setup items that
// hold or name the card, each a link to the place.
import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { studioApi, type UsePlace } from "./api";

const GROUPS: { kind: UsePlace["kind"]; label: string }[] = [
  { kind: "deck", label: "Decks" },
  { kind: "pack", label: "Card packs" },
  { kind: "card", label: "Other cards" },
  { kind: "setup", label: "Game setup" },
  { kind: "rules", label: "Game rules" },
];

/** Setup sections by what the core calls their items. */
const SECTIONS: Record<string, string> = {
  "card type": "cardType",
  element: "element",
  resource: "resource",
  keyword: "keyword",
  "summoning requirement": "requirement",
  rarity: "rarity",
  "visual effect": "visualEffect",
  set: "cardSet",
};

function linkFor(u: UsePlace): string {
  if (u.kind === "deck") return `/decks/${u.id}`;
  if (u.kind === "card") return `/cards/${u.id}`;
  if (u.kind === "pack" || u.name === "Card packs") return "/packs";
  if (u.name === "Front end") return "/front-end";
  if (u.kind === "setup" && u.detail === "computer opponent") return `/opponents/${u.id}`;
  if (u.kind === "setup" && u.detail === "scenario") return `/scenarios/${u.id}`;
  if (u.kind === "setup" && u.detail === "template") return `/templates/${u.id}`;
  if (u.kind === "setup" && SECTIONS[u.detail]) return `/setup?tab=${SECTIONS[u.detail]}&item=${u.id}`;
  return "/setup?tab=rules";
}

export function WhereUsed({ cardId }: { cardId: string }) {
  const [uses, setUses] = useState<UsePlace[] | null>(null);
  useEffect(() => {
    let stale = false;
    setUses(null);
    studioApi.whereUsed(cardId).then(
      (u) => !stale && setUses(u ?? null),
      () => undefined,
    );
    return () => {
      stale = true;
    };
  }, [cardId]);
  if (!uses) return null;
  return (
    <details className="where-used">
      <summary>
        Where this card is used <span className="badge">{uses.length}</span>
      </summary>
      {uses.length === 0 ? (
        <p className="muted small">No deck, pack, ability or setting uses this card yet.</p>
      ) : (
        <dl className="overview-summary" aria-label="Where this card is used">
          {GROUPS.filter((g) => uses.some((u) => u.kind === g.kind)).map((g) => (
            <div key={g.kind} style={{ display: "contents" }}>
              <dt>{g.label}</dt>
              <dd>
                <ul className="plain-list">
                  {uses
                    .filter((u) => u.kind === g.kind)
                    .map((u, i) => (
                      <li key={u.id ?? i}>
                        <Link to={linkFor(u)}>{u.name}</Link> <span className="muted small">{u.detail}</span>
                      </li>
                    ))}
                </ul>
              </dd>
            </div>
          ))}
        </dl>
      )}
    </details>
  );
}
