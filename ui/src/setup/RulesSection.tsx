// Collapsible sections for the Rules tab, so the many game rule settings are
// grouped and only the ones being worked on are open. Which sections are open
// is remembered between visits.
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";

const OPEN_KEY = "cardforge.rulesSections";
const DEFAULT_OPEN = ["players"];

function loadOpen(): string[] {
  try {
    const raw = localStorage.getItem(OPEN_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : null;
    if (Array.isArray(parsed) && parsed.every((x) => typeof x === "string")) return parsed;
  } catch {
    // Ignore a bad saved value and use the default.
  }
  return DEFAULT_OPEN;
}

interface SectionsState {
  isOpen: (id: string) => boolean;
  setOpen: (id: string, open: boolean) => void;
}

const SectionsContext = createContext<SectionsState | null>(null);

/** Holds which rule sections are open, and the buttons to open or close them all. */
export function RulesSections({ ids, children }: { ids: string[]; children: ReactNode }) {
  const [open, setOpenIds] = useState<string[]>(loadOpen);
  useEffect(() => {
    try {
      localStorage.setItem(OPEN_KEY, JSON.stringify(open));
    } catch {
      // Not remembering is fine.
    }
  }, [open]);
  const state: SectionsState = {
    isOpen: (id) => open.includes(id),
    setOpen: (id, on) => setOpenIds((list) => (on ? (list.includes(id) ? list : [...list, id]) : list.filter((x) => x !== id))),
  };
  const allOpen = ids.every((id) => open.includes(id));
  return (
    <SectionsContext.Provider value={state}>
      <div className="row rules-sections-bar">
        <span className="muted small grow">Open a section to change its settings.</span>
        <button type="button" className="link" onClick={() => setOpenIds(allOpen ? [] : [...ids])}>
          {allOpen ? "Collapse all" : "Expand all"}
        </button>
      </div>
      {children}
    </SectionsContext.Provider>
  );
}

/** One collapsible group of rules. `summary` describes the current settings
 * while the section is closed. */
export function RulesSection({ id, title, summary, children }: { id: string; title: string; summary?: ReactNode; children: ReactNode }) {
  const ctx = useContext(SectionsContext);
  const [localOpen, setLocalOpen] = useState(false);
  const open = ctx ? ctx.isOpen(id) : localOpen;
  const setOpen = ctx ? (on: boolean) => ctx.setOpen(id, on) : setLocalOpen;
  return (
    <section className={`rules-section${open ? " open" : ""}`} data-section={id} aria-label={title}>
      <button type="button" className="rules-section-head" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="caret" aria-hidden="true">
          {open ? "▾" : "▸"}
        </span>
        <span className="rules-section-title">{title}</span>
        {summary && <span className="rules-section-summary muted small">{summary}</span>}
      </button>
      {open && <div className="rules-section-body stack">{children}</div>}
    </section>
  );
}
