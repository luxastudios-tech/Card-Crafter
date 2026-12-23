// Quick open (Ctrl+K): type a few letters to go to any card, deck, template,
// setup item or screen of the open project.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../api/client";
import type { Card, Deck, SetupKind, SetupSnapshot } from "../api/types";
import { NAV_ITEMS } from "../nav";
import { useApp } from "../state/AppContext";
import { bestMatches, type Entry } from "./quickOpenMatch";

export const SETUP_KINDS: { kind: SetupKind; key: keyof SetupSnapshot; label: string }[] = [
  { kind: "cardType", key: "cardTypes", label: "Card type" },
  { kind: "element", key: "elements", label: "Element" },
  { kind: "resource", key: "resources", label: "Resource" },
  { kind: "keyword", key: "keywords", label: "Keyword" },
  { kind: "requirement", key: "requirements", label: "Summoning requirement" },
  { kind: "rarity", key: "rarities", label: "Rarity" },
  { kind: "cardSet", key: "cardSets", label: "Set" },
  { kind: "visualEffect", key: "visualEffects", label: "Visual effect" },
];

/** Everything that can be opened, screens and actions first. */
export function entriesFor(open: boolean, readOnly: boolean, snap: SetupSnapshot | null, cards: Card[], decks: Deck[]): Entry[] {
  const out: Entry[] = NAV_ITEMS.filter((i) => i.available && (open || !i.requiresProject)).map((i) => ({ id: `screen:${i.id}`, label: i.label, kind: "Screen", to: i.path }));
  if (!open) return out;
  out.push({ id: "screen:rules", label: "Game rules", kind: "Screen", to: "/setup?tab=rules" });
  if (!readOnly) {
    snap?.cardTypes.forEach((t) => out.push({ id: `new:${t.id}`, label: `New ${t.name} card`, kind: "Action", to: `/cards/new?type=${t.id}` }));
    out.push({ id: "new:deck", label: "New deck", kind: "Action", to: "/decks/new" });
  }
  decks.forEach((d) => out.push({ id: `deck:${d.id}`, label: d.name, kind: "Deck", to: `/decks/${d.id}` }));
  if (snap) {
    snap.templates.forEach((t) => out.push({ id: `template:${t.id}`, label: t.name, kind: "Template", to: `/templates/${t.id}` }));
    snap.aiOpponents?.forEach((o) => out.push({ id: `opponent:${o.id}`, label: o.name, kind: "AI opponent", to: `/opponents/${o.id}` }));
    snap.scenarios?.forEach((s) => out.push({ id: `scenario:${s.id}`, label: s.name, kind: "Scenario", to: `/scenarios/${s.id}` }));
    for (const k of SETUP_KINDS) {
      for (const i of (snap[k.key] as { id: string; name: string }[] | undefined) ?? []) out.push({ id: `${k.kind}:${i.id}`, label: i.name, kind: k.label, to: `/setup?tab=${k.kind}&item=${i.id}` });
    }
  }
  const typeName = new Map(snap?.cardTypes.map((t) => [t.id, t.name]));
  cards.forEach((c) => out.push({ id: `card:${c.id}`, label: c.name, kind: typeName.get(c.cardTypeId) ?? "Card", to: `/cards/${c.id}` }));
  return out;
}

export function QuickOpen({ onClose }: { onClose: () => void }) {
  const { project } = useApp();
  const navigate = useNavigate();
  const [data, setData] = useState<{ snap: SetupSnapshot | null; cards: Card[]; decks: Deck[] }>({ snap: null, cards: [], decks: [] });
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    input.current?.focus();
    return () => before?.focus?.();
  }, []);
  useEffect(() => {
    if (!project) return;
    let stale = false;
    const safe = <T,>(f: () => Promise<T>, empty: T) => Promise.resolve().then(f).then((x) => x ?? empty, () => empty);
    void Promise.all([safe<SetupSnapshot | null>(() => api.getSetup(), null), safe<Card[]>(() => api.listCards({}), []), safe<Deck[]>(() => api.listDecks(), [])]).then(([snap, cards, decks]) => !stale && setData({ snap, cards, decks }));
    return () => {
      stale = true;
    };
  }, [project]);
  const entries = useMemo(() => entriesFor(!!project, !!project?.readOnly, data.snap, data.cards, data.decks), [project, data]);
  const found = useMemo(() => bestMatches(entries, text, 50), [entries, text]);
  const active = Math.min(at, Math.max(0, found.length - 1));
  useEffect(() => {
    list.current?.children[active]?.scrollIntoView?.({ block: "nearest" });
  }, [active, found]);
  const go = useCallback(
    (e: Entry | undefined) => {
      if (!e) return;
      onClose();
      navigate(e.to);
    },
    [navigate, onClose],
  );
  return (
    <div className="modal-backdrop quick-open-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="quick-open" role="dialog" aria-modal="true" aria-label="Quick open">
        <input
          ref={input}
          type="text"
          role="combobox"
          aria-expanded="true"
          aria-controls="quick-open-list"
          aria-activedescendant={found[active] ? `quick-${active}` : undefined}
          aria-label="Find a card, deck, setting or screen"
          placeholder={project ? "Find a card, deck, setting or screen" : "Find a screen"}
          value={text}
          onChange={(e) => (setText(e.target.value), setAt(0))}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
            else if (e.key === "Enter") go(found[active]);
            else if (e.key === "ArrowDown") setAt(found.length ? (active + 1) % found.length : 0);
            else if (e.key === "ArrowUp") setAt(found.length ? (active - 1 + found.length) % found.length : 0);
            else return;
            e.preventDefault();
            e.stopPropagation();
          }}
        />
        <ul id="quick-open-list" role="listbox" aria-label="Results" ref={list}>
          {found.map((e, i) => (
            <li key={e.id} id={`quick-${i}`} role="option" aria-selected={i === active} onMouseMove={() => i !== active && setAt(i)} onClick={() => go(e)}>
              <span>{e.label}</span>
              <small className="muted">{e.kind}</small>
            </li>
          ))}
        </ul>
        {found.length === 0 && <p className="muted">Nothing is called that.</p>}
      </div>
    </div>
  );
}
