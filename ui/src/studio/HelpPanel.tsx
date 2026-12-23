// Help inside the app: the user guide in a side panel, opened at the part
// that explains the screen in front of you, with search.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useLocation } from "react-router-dom";
import guide from "../../../docs/user-guide.md?raw";
import { Markdown } from "./Markdown";
import { chapter, parseGuide, searchGuide, topicFor, type HelpSection } from "./helpTopics";

interface Help {
  open: boolean;
  toggle: () => void;
  close: () => void;
}
const HelpContext = createContext<Help | null>(null);
export const useHelp = () => useContext(HelpContext);

export function HelpProvider({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const toggle = useCallback(() => setOpen((o) => !o), []);
  const close = useCallback(() => setOpen(false), []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "F1") return;
      e.preventDefault();
      toggle();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggle]);
  const value = useMemo(() => ({ open, toggle, close }), [open, toggle, close]);
  return <HelpContext.Provider value={value}>{children}</HelpContext.Provider>;
}

export function HelpPanel() {
  const help = useHelp();
  return help?.open ? <HelpBody onClose={help.close} /> : null;
}

/** The chapter a section is in. */
function chapterOf(sections: HelpSection[], id: string): HelpSection | undefined {
  const at = sections.findIndex((s) => s.id === id);
  for (let i = at; i >= 0; i--) if (sections[i].level === 2) return sections[i];
  return undefined;
}

function HelpBody({ onClose }: { onClose: () => void }) {
  const sections = useMemo(() => parseGuide(guide), []);
  const { pathname, search } = useLocation();
  const here = topicFor(sections, `${pathname}${search}`);
  /** null: the contents list. */
  const [topic, setTopic] = useState<string | null>(here);
  const [text, setText] = useState("");
  const body = useRef<HTMLDivElement>(null);
  // Going to another screen shows that screen's help.
  useEffect(() => {
    setTopic(here);
    setText("");
  }, [here]);
  useEffect(() => {
    if (body.current) body.current.scrollTop = 0;
  }, [topic]);
  const hits = useMemo(() => searchGuide(sections, text), [sections, text]);
  const show = (id: string) => {
    setTopic(id);
    setText("");
  };
  // Links inside the guide open here; the technical documents are not part of the app.
  const onLink = (href: string) => {
    if (!href.startsWith("#")) return null;
    const id = href.slice(1);
    // The guide's own list of contents writes some anchors with the old app name.
    const s = sections.find((x) => x.id === id) ?? sections.find((x) => x.id.replace("homebrew", "cardforge") === id);
    return s ? () => show(s.id) : null;
  };
  const parts = topic ? chapter(sections, topic) : [];
  const parent = topic ? chapterOf(sections, topic) : undefined;
  return (
    <aside className="help-panel" aria-label="Help" onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onClose())}>
      <div className="help-head">
        <h2>Help</h2>
        <button type="button" className="link" onClick={() => show("")} hidden={topic === ""}>
          Contents
        </button>
        <button type="button" className="link" onClick={() => show(here)} hidden={topic === here}>
          This screen
        </button>
        <span className="spacer" />
        <button type="button" aria-label="Close help" onClick={onClose}>
          ✕
        </button>
      </div>
      <input type="search" aria-label="Search the help" placeholder="Search the help" value={text} onChange={(e) => setText(e.target.value)} />
      <div className="help-body" ref={body}>
        {text.trim() ? (
          hits.length ? (
            <ul className="plain-list" aria-label="Search results">
              {hits.map((h) => (
                <li key={h.section.id}>
                  <button type="button" className="link" onClick={() => show(h.section.id)}>
                    {h.section.title}
                  </button>
                  {h.section.path.length > 0 && <small className="muted"> in {h.section.path.join(", ")}</small>}
                  <p className="small muted">{h.snippet}</p>
                </li>
              ))}
            </ul>
          ) : (
            <p className="muted">Nothing in the help has all of these words.</p>
          )
        ) : topic ? (
          <article>
            {parent && parent.id !== topic && (
              <button type="button" className="link small" onClick={() => show(parent.id)}>
                {parent.title}
              </button>
            )}
            {parts.map((s, i) => (
              <section key={s.id}>
                {i === 0 ? <h3>{s.title}</h3> : <h4>{s.title}</h4>}
                <Markdown text={s.body.replace(/^More detail:.*$/gm, "")} onLink={onLink} />
              </section>
            ))}
          </article>
        ) : (
          <ul className="plain-list" aria-label="Contents">
            {sections
              .filter((s) => s.level === 2)
              .map((s) => (
                <li key={s.id}>
                  <button type="button" className="link" onClick={() => show(s.id)}>
                    {s.title}
                  </button>
                </li>
              ))}
          </ul>
        )}
      </div>
    </aside>
  );
}
