// The Credits page of a game: everyone whose pictures, sounds and fonts it
// uses, with the cards they illustrated.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, SetupSnapshot } from "../api/types";
import { cardType } from "../render/resolve";
import { backOf } from "../render/back";

export interface CreditEntry {
  artist: string;
  /** Names of the cards showing a picture of theirs. */
  cards: string[];
  /** Files of theirs that no card shows, by what they are. */
  others: string[];
  sources: string[];
  licenses: string[];
}

const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Files grouped by artist, by name; files with only a source or license come last under no name. */
export function creditEntries(assets: Asset[], cards: Card[], snap: SetupSnapshot): CreditEntry[] {
  const usedBy = new Map<string, Set<string>>();
  const note = (id: unknown, name: string) => {
    if (typeof id !== "string" || !id) return;
    if (!usedBy.has(id)) usedBy.set(id, new Set());
    usedBy.get(id)!.add(name);
  };
  for (const c of cards) {
    if (c.deletedAt) continue;
    const scan = (typeId: string, values: Record<string, unknown>, name: string) => {
      for (const f of cardType(snap, typeId)?.data.fields ?? []) if (f.kind === "image") note(values[f.id], name);
    };
    scan(c.cardTypeId, c.values, c.name);
    const b = backOf(c.values);
    if (b) scan(b.mode === "face" && b.cardTypeId ? b.cardTypeId : c.cardTypeId, b.values ?? {}, b.name?.trim() || c.name);
  }
  const groups = new Map<string, { artist: string; files: Asset[] }>();
  for (const a of assets) {
    if (!a.credit?.artist && !a.credit?.source && !a.credit?.license) continue;
    const artist = a.credit.artist ?? "";
    const key = artist.toLowerCase();
    const g = groups.get(key) ?? { artist, files: [] };
    g.files.push(a);
    groups.set(key, g);
  }
  const distinct = (list: (string | undefined)[]) => [...new Set(list.filter((x): x is string => !!x))];
  return [...groups.values()]
    .sort((a, b) => (a.artist === "" ? 1 : b.artist === "" ? -1 : a.artist.localeCompare(b.artist)))
    .map(({ artist, files }) => {
      const rest = files.filter((f) => !usedBy.has(f.id));
      const count = (test: string) => rest.filter((f) => f.mime.startsWith(test)).length;
      const pictures = count("image/");
      const sounds = count("audio/");
      const fonts = rest.length - pictures - sounds;
      return {
        artist,
        cards: distinct(files.flatMap((f) => [...(usedBy.get(f.id) ?? [])])).sort((a, b) => a.localeCompare(b)),
        others: [pictures && plural(pictures, "picture"), sounds && plural(sounds, "sound"), fonts && plural(fonts, "font")].filter((x): x is string => !!x),
        sources: distinct(files.map((f) => f.credit?.source)),
        licenses: distinct(files.map((f) => f.credit?.license)),
      };
    });
}

/** Whether a game credits anyone, so a plain game screen can offer the page. */
export const hasCredits = (assets: Asset[]) => assets.some((a) => a.credit);

export function CreditsView({ snap, cards }: { snap: SetupSnapshot; cards: Map<string, Card> }) {
  const [assets, setAssets] = useState<Asset[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void api
      .listAssets()
      .then(setAssets)
      .catch((e) => setError(errorMessage(e)));
  }, []);
  const entries = useMemo(() => (assets ? creditEntries(assets, [...cards.values()], snap) : []), [assets, cards, snap]);
  if (error) return <p>{error}</p>;
  if (!assets) return <p>Loading…</p>;
  if (!entries.length) return <p>This game has no credits.</p>;
  return (
    <ul className="game-credits" aria-label="Credits">
      {entries.map((e) => (
        <li key={e.artist || "-"}>
          <h3>{e.artist || "Other files"}</h3>
          {e.cards.length > 0 && <p>{e.cards.join(", ")}</p>}
          {e.others.length > 0 && <p>{e.cards.length > 0 ? `Also ${e.others.join(", ")}` : e.others.join(", ")}</p>}
          {e.licenses.length > 0 && <p className="small">License: {e.licenses.join("; ")}</p>}
          {e.sources.length > 0 && <p className="small">Source: {e.sources.join("; ")}</p>}
        </li>
      ))}
    </ul>
  );
}
