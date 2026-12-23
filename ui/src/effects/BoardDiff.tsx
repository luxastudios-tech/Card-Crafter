// A pretend board before and after something ran, side by side, with
// everything that changed marked.
import type { MatchCardView, MatchView, SetupSnapshot } from "../api/types";

/** Field key -> name, from the project's card types. */
export function fieldNames(snap: SetupSnapshot): Record<string, string> {
  const out: Record<string, string> = {};
  for (const t of snap.cardTypes) for (const f of t.data.fields) out[f.id] ??= f.label || f.id;
  return out;
}

type Where = { card: MatchCardView; zone: string; zoneName: string };

function cardsOf(v: MatchView): Map<number, Where> {
  const out = new Map<number, Where>();
  for (const z of v.zones) for (const card of z.cards ?? []) out.set(card.instance, { card, zone: `${z.zone}/${z.owner ?? ""}`, zoneName: z.name });
  return out;
}

const plain = (v: unknown) => (typeof v === "number" || typeof v === "string" ? String(v) : typeof v === "boolean" ? (v ? "yes" : "no") : null);

/** What is different about one card, in words. Empty: nothing. */
export function cardChanges(before: Where | undefined, after: Where | undefined, names: Record<string, string>): string[] {
  if (!before && after) return ["new"];
  if (!before || !after) return ["gone"];
  const out: string[] = [];
  const [a, b] = [before.card, after.card];
  if (before.zone !== after.zone) out.push(`from ${before.zoneName}`);
  for (const key of new Set([...Object.keys(a.values), ...Object.keys(b.values)])) {
    if (JSON.stringify(a.values[key]) === JSON.stringify(b.values[key])) continue;
    const [x, y] = [plain(a.values[key]), plain(b.values[key])];
    out.push(x === null && y === null ? `${names[key] ?? key} changed` : `${names[key] ?? key} ${x ?? "none"} → ${y ?? "none"}`);
  }
  for (const key of new Set([...Object.keys(a.counters), ...Object.keys(b.counters)])) {
    const [x, y] = [a.counters[key] ?? 0, b.counters[key] ?? 0];
    if (x !== y) out.push(`${key} counters ${x} → ${y}`);
  }
  const words = (c: MatchCardView) => c.keywords.map((k) => k.name);
  for (const k of words(b)) if (!words(a).includes(k)) out.push(`gains ${k}`);
  for (const k of words(a)) if (!words(b).includes(k)) out.push(`loses ${k}`);
  if (b.place && !(a.place && a.place.column === b.place.column && a.place.row === b.place.row && a.place.side === b.place.side)) out.push(`now on column ${b.place.column + 1}, row ${b.place.row + 1}`);
  if (a.tapped !== b.tapped) out.push(b.tapped ? "tapped" : "untapped");
  if (a.faceDown !== b.faceDown) out.push(b.faceDown ? "face down" : "face up");
  if (a.controller !== b.controller) out.push(`now Player ${b.controller + 1}'s`);
  if (a.attachedTo !== b.attachedTo) out.push(b.attachedTo === null ? "detached" : "attached");
  return out;
}

/** Whether a zone of one player holds the same cards before and after. */
function sameCards(a: MatchView, b: MatchView, zone: string, owner: number | null) {
  const ids = (v: MatchView) => JSON.stringify(v.zones.find((z) => z.zone === zone && z.owner === owner)?.cards ?? []);
  return ids(a) === ids(b);
}

function Board({ title, view, other, after, names, brief }: { brief?: boolean; title: string; view: MatchView; other: MatchView; after: boolean; names: Record<string, string> }) {
  const others = cardsOf(other);
  return (
    <section className="board-side" aria-label={title}>
      <h4>{title}</h4>
      {view.players.map((p) => {
        const was = other.players[p.index];
        const amounts = [...p.resources, ...p.pools.filter((x) => x.value || was?.pools.find((y) => y.id === x.id)?.value)];
        const before = [...(was?.resources ?? []), ...(was?.pools ?? [])];
        return (
          <div key={p.index} className="board-player">
            <strong>Player {p.index + 1}</strong>
            <div className="board-amounts">
              {amounts.map((r) => (
                <span key={r.id} className={after && before.find((x) => x.id === r.id)?.value !== r.value ? "changed" : undefined}>
                  {r.name} {r.value}
                </span>
              ))}
            </div>
            {view.zones
              .filter((z) => z.owner === p.index)
              .map((z) => {
                const count = other.zones.find((o) => o.zone === z.zone && o.owner === z.owner)?.count;
                const list = z.role === "deck" || (brief && z.role === "hand" && sameCards(view, other, z.zone, z.owner)) ? [] : (z.cards ?? []);
                return (
                  <div key={z.zone} className="board-zone">
                    <span className={after && count !== z.count ? "changed" : "muted"}>
                      {z.name} ({z.count})
                    </span>
                    <ZoneCards list={list} after={after} others={others} zone={z} names={names} />
                  </div>
                );
              })}
          </div>
        );
      })}
      {view.zones
        .filter((z) => z.owner === null && z.count > 0)
        .map((z) => (
          <div key={z.zone} className="board-zone">
            <span className="muted">
              {z.name} ({z.count})
            </span>
            <ZoneCards list={z.role === "deck" ? [] : (z.cards ?? [])} after={after} others={others} zone={z} names={names} />
          </div>
        ))}
    </section>
  );
}

function ZoneCards({ list, after, others, zone, names }: { list: MatchCardView[]; after: boolean; others: Map<number, Where>; zone: { zone: string; owner: number | null; name: string }; names: Record<string, string> }) {
  if (!list.length) return null;
  return (
    <ul>
      {list.map((c) => {
        const changes = after ? cardChanges(others.get(c.instance), { card: c, zone: `${zone.zone}/${zone.owner ?? ""}`, zoneName: zone.name }, names) : [];
        const numbers = Object.entries(c.values).filter(([, v]) => typeof v === "number");
        return (
          <li key={c.instance} className={changes.length ? "changed" : undefined}>
            <strong>{c.name || "a face-down card"}</strong>
            {numbers.length > 0 && <small> {numbers.map(([k, v]) => `${names[k] ?? k} ${String(v)}`).join(" · ")}</small>}
            {changes.length > 0 && <small className="board-change">{changes.join(", ")}</small>}
          </li>
        );
      })}
    </ul>
  );
}

/** `brief`: hands are only counted while nothing in them changes. */
export function BoardDiff({ before, after, names, brief }: { brief?: boolean; before: MatchView; after: MatchView; names: Record<string, string> }) {
  return (
    <div className="board-diff">
      <Board title="Before" view={before} other={after} after={false} names={names} brief={brief} />
      <Board title="After" view={after} other={before} after names={names} brief={brief} />
    </div>
  );
}
