// Rulebook: written from the game's settings, changed where the creator
// wants, printed or saved. Saves `rules.rulebook` (only that part of the rules).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import { looksApi } from "../api/looks";
import type { Asset, Card, LibraryEffect, Rulebook as Book, RulebookLook, RulebookSection, SetupSnapshot } from "../api/types";
import { FormatToolbar } from "../components/FormatToolbar";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { StyleContext } from "../render/gameStyle";
import { safeName, writeNew } from "../render/files";
import { toBase64 } from "../render/pdf";
import { allSections, bookMarkdown, cleanBook, markOf, resolveBook, type BookSection } from "../rulebook/book";
import { buildBook, DEFAULT_ACCENT } from "../rulebook/build";
import { columnsOf, PAPERS } from "../rulebook/page";
import { ColorInput, StyleFontOptions } from "../setup/controls";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";

export function Rulebook() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [library, setLibrary] = useState<LibraryEffect[]>([]);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [book, setBook] = useState<Book>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [restoring, setRestoring] = useState<BookSection | null>(null);
  const [removing, setRemoving] = useState<BookSection | null>(null);
  const [html, setHtml] = useState<string | null>(null);
  const frame = useRef<HTMLIFrameElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const scroll = useRef(0);

  useEffect(() => {
    if (!project) return;
    Promise.all([api.getSetup(), api.listCards({}), api.listAssets(), api.effectLibrary()]).then(
      ([s, c, a, l]) => {
        setSnap(s);
        setBook(s.rules.rulebook ?? {});
        setCards(c);
        setAssets(a);
        setLibrary(l);
      },
      (e) => setStatus({ kind: "error", text: errorMessage(e) }),
    );
  }, [project]);

  const describe = useMemo(() => snap && { snap, library, cardNames: Object.fromEntries(cards.map((c) => [c.id, c.name])) }, [snap, library, cards]);
  const sections = useMemo(() => (describe ? resolveBook(book, describe) : []), [book, describe]);
  const dirty = !!snap && JSON.stringify(cleanBook(book) ?? {}) !== JSON.stringify(snap.rules.rulebook ?? {});
  useUnsaved(dirty);
  const gameName = project?.summary.name ?? "Rulebook";

  useEffect(() => {
    if (!dirty) return;
    const h = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", h);
    return () => window.removeEventListener("beforeunload", h);
  }, [dirty]);

  // The preview follows a moment after typing stops.
  useEffect(() => {
    if (!snap) return;
    let off = false;
    const t = setTimeout(
      () =>
        void buildBook(book, sections, snap, cards, gameName).then(
          (h) => {
            if (off) return;
            scroll.current = frame.current?.contentWindow?.scrollY ?? 0;
            setHtml(h);
          },
          (e) => !off && setStatus({ kind: "error", text: errorMessage(e) }),
        ),
      html === null ? 0 : 350,
    );
    return () => {
      off = true;
      clearTimeout(t);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [book, sections, snap, cards, gameName]);

  const setSections = useCallback((change: (s: RulebookSection[]) => RulebookSection[]) => setBook((b) => ({ ...b, sections: change(allSections(b)) })), []);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return status ? <Notice kind="error">{status.text}</Notice> : <p className="muted">Loading…</p>;

  const readOnly = project.readOnly;
  const current = sections.find((s) => s.id === selected) ?? null;
  const look = book.look ?? {};
  const setLook = (p: Partial<RulebookLook>) => setBook({ ...book, look: { ...look, ...p } });
  const patch = (id: string, p: Partial<RulebookSection>) => setSections((all) => all.map((s) => (s.id === id ? { ...s, ...p } : s)));
  const move = (id: string, by: number) =>
    setSections((all) => {
      const i = all.findIndex((s) => s.id === id);
      const next = [...all];
      const [s] = next.splice(i, 1);
      next.splice(Math.max(0, Math.min(next.length, i + by)), 0, s);
      return next;
    });
  const setText = (s: BookSection, text: string) => {
    if (!s.part) patch(s.id, { text });
    // Typing back what the app writes leaves it to the app again.
    else if (text === s.written) patch(s.id, { text: undefined, basis: undefined });
    else patch(s.id, { text, ...(s.edited ? {} : { basis: markOf(s.written) }) });
  };
  const add = () => {
    const ids = new Set(sections.map((s) => s.id));
    let n = 1;
    while (ids.has(`own_${n}`)) n++;
    setSections((all) => [...all, { id: `own_${n}`, title: "New section", text: "" }]);
    setSelected(`own_${n}`);
  };

  async function save() {
    setStatus(null);
    setBusy(true);
    try {
      const rules = { ...(await api.getSetup()).rules };
      const next = cleanBook(book);
      if (next) rules.rulebook = next;
      else delete rules.rulebook;
      await api.saveRules(rules);
      setSnap(await api.getSetup());
      setBook(next ?? {});
      setStatus({ kind: "success", text: "Rulebook saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  async function saveFile(kind: "html" | "txt") {
    setStatus(null);
    const folder = await dialogs.pickFolder("Save the rulebook in");
    if (!folder || !snap) return;
    setBusy(true);
    try {
      const title = book.title?.trim() || gameName;
      const text = kind === "html" ? await buildBook(book, sections, snap, cards, gameName) : bookMarkdown(title, book.intro ?? "", sections);
      const data = toBase64(new TextEncoder().encode(text));
      const path = await writeNew(folder, `${safeName(title, "Game")} rulebook`, kind, (p) => looksApi.writeExport(p, data, false));
      setStatus({ kind: "success", text: `Saved ${path}.` });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }

  const fonts = snap.rules.style?.fonts ?? [];
  const fontSelect = (label: string, key: "namedFont" | "namedHeadingFont", none: string) => (
    <label>
      {label}
      <select value={look[key] ? `style:${look[key]}` : ""} disabled={readOnly} onChange={(e) => setLook({ [key]: e.target.value.replace(/^style:/, "") || undefined })}>
        <option value="">{none}</option>
        <StyleFontOptions fonts={fonts} />
      </select>
    </label>
  );

  return (
    <StyleContext.Provider value={snap.rules.style}>
      <div className="stack rulebook">
        <PageHeader
          title="Rulebook"
          subtitle="Written from your game's settings, and kept up to date with them. Change any part you like."
          actions={
            <>
              <button disabled={!html} onClick={() => frame.current?.contentWindow?.print()} title="Prints it, or saves a PDF if you pick that as the printer">
                Print or PDF…
              </button>
              <button disabled={busy} onClick={() => void saveFile("html")}>
                Save web page…
              </button>
              <button disabled={busy} onClick={() => void saveFile("txt")}>
                Save text…
              </button>
              <button className="primary" disabled={readOnly || busy || !dirty} onClick={() => void save()}>
                Save
              </button>
            </>
          }
        />
        {status && (
          <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
            {status.text}
          </Notice>
        )}
        <div className="rulebook-columns">
          <div className="stack">
            <section className="panel stack" aria-label="Sections">
              <h2>Sections</h2>
              <ul className="rulebook-sections">
                {sections.map((s, i) => {
                  const empty = !s.text.trim();
                  return (
                    <li key={s.id} className={`${s.id === current?.id ? "selected" : ""}${s.hidden || empty ? " off" : ""}`}>
                      <input type="checkbox" aria-label={`Show ${s.title}`} checked={!s.hidden} disabled={readOnly} onChange={(e) => patch(s.id, { hidden: e.target.checked ? undefined : true })} />
                      <button type="button" className="link grow" aria-pressed={s.id === current?.id} onClick={() => setSelected(s.id === current?.id ? null : s.id)}>
                        {s.title}
                      </button>
                      {s.outdated ? <span className="badge warning">Rules changed</span> : s.edited ? <span className="badge">Edited</span> : !s.part ? <span className="badge">Yours</span> : empty ? <small className="muted">Not used</small> : null}
                      <button type="button" className="icon" aria-label={`Move ${s.title} up`} disabled={readOnly || i === 0} onClick={() => move(s.id, -1)}>
                        ↑
                      </button>
                      <button type="button" className="icon" aria-label={`Move ${s.title} down`} disabled={readOnly || i === sections.length - 1} onClick={() => move(s.id, 1)}>
                        ↓
                      </button>
                    </li>
                  );
                })}
              </ul>
              <div>
                <button type="button" disabled={readOnly || sections.length >= 60} onClick={add}>
                  Add a section
                </button>
              </div>
            </section>
            {current && (
              <section className="panel stack" aria-label={`Edit ${current.title}`}>
                <label>
                  Title
                  <input value={book.sections?.find((s) => s.id === current.id)?.title ?? current.title} maxLength={80} disabled={readOnly} onChange={(e) => patch(current.id, { title: e.target.value })} />
                </label>
                {current.outdated && (
                  <Notice kind="warning">
                    Your game&apos;s rules have changed since you edited this. Compare it with what Homebrew writes now:
                    <details>
                      <summary>Written from the rules</summary>
                      <pre className="rulebook-written">{current.written || "(nothing)"}</pre>
                    </details>
                    <button type="button" className="link" disabled={readOnly} onClick={() => patch(current.id, { basis: markOf(current.written) })}>
                      My text is right
                    </button>
                  </Notice>
                )}
                <FormatToolbar target={field} value={current.text} onChange={(v) => setText(current, v)} assets={assets} snap={snap} disabled={readOnly} label={current.title} />
                <textarea ref={field} aria-label={`Text of ${current.title}`} rows={16} maxLength={20000} value={current.text} disabled={readOnly} onChange={(e) => setText(current, e.target.value)} />
                <small className="muted">Start a line with - or 1. for a list and with ### for a heading.</small>
                <div className="row">
                  {current.edited && (
                    <button type="button" disabled={readOnly} onClick={() => setRestoring(current)}>
                      Write it from the rules again
                    </button>
                  )}
                  {!current.part && (
                    <button type="button" className="danger" disabled={readOnly} onClick={() => setRemoving(current)}>
                      Remove section
                    </button>
                  )}
                </div>
              </section>
            )}
            <section className="panel stack" aria-label="Look">
              <h2>Title and look</h2>
              <label>
                Title
                <input value={book.title ?? ""} placeholder={gameName} maxLength={80} disabled={readOnly} onChange={(e) => setBook({ ...book, title: e.target.value })} />
              </label>
              <label>
                Introduction
                <textarea rows={3} value={book.intro ?? ""} maxLength={5000} disabled={readOnly} placeholder="What the game is about" onChange={(e) => setBook({ ...book, intro: e.target.value })} />
              </label>
              <label>
                Picture at the top
                <ImageSelect label="Picture at the top" kind="artwork" value={look.coverAssetId ?? null} images={assets.filter((a) => a.mime.startsWith("image/"))} emptyLabel="None" disabled={readOnly} onChange={(id) => setLook({ coverAssetId: id ?? undefined })} />
              </label>
              <label>
                Card with its parts explained
                <select value={look.sampleCardId ?? ""} disabled={readOnly} onChange={(e) => setLook({ sampleCardId: e.target.value || undefined })}>
                  <option value="">None</option>
                  {[...cards]
                    .filter((c) => !c.deletedAt)
                    .sort((a, b) => a.name.localeCompare(b.name))
                    .map((c) => (
                      <option key={c.id} value={c.id}>
                        {c.name}
                      </option>
                    ))}
                </select>
              </label>
              <div className="row wrap">
                <label>
                  Paper
                  <select value={look.paper ?? "letter"} disabled={readOnly} onChange={(e) => setLook({ paper: e.target.value === "letter" ? undefined : (e.target.value as RulebookLook["paper"]) })}>
                    {Object.entries(PAPERS).map(([id, p]) => (
                      <option key={id} value={id}>
                        {p.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Columns
                  <select value={columnsOf(look)} disabled={readOnly} onChange={(e) => setLook({ columns: Number(e.target.value) })}>
                    <option value={1}>One</option>
                    <option value={2}>Two</option>
                  </select>
                </label>
              </div>
              <ColorInput label="Color" value={look.accent ?? DEFAULT_ACCENT} disabled={readOnly} onChange={(accent) => setLook({ accent: accent === DEFAULT_ACCENT ? undefined : accent })} />
              {fonts.length > 0 ? (
                <div className="row wrap">
                  {fontSelect("Text font", "namedFont", "Serif")}
                  {fontSelect("Heading font", "namedHeadingFont", "Same as the text")}
                </div>
              ) : (
                <small className="muted">To use your own fonts, name them under Game setup, Style.</small>
              )}
            </section>
          </div>
          <section className="rulebook-preview" aria-label="Preview">
            {html === null ? (
              <p className="muted">Writing…</p>
            ) : (
              <iframe ref={frame} title="Rulebook preview" sandbox="allow-same-origin allow-modals" srcDoc={html} onLoad={() => frame.current?.contentWindow?.scrollTo(0, scroll.current)} />
            )}
          </section>
        </div>
        {restoring && (
          <ConfirmDialog
            title={`Write "${restoring.title}" from the rules?`}
            message="Your own text in this section is replaced by what Homebrew writes from your game's settings."
            confirmLabel="Replace my text"
            danger
            onCancel={() => setRestoring(null)}
            onConfirm={() => {
              patch(restoring.id, { text: undefined, basis: undefined });
              setRestoring(null);
            }}
          />
        )}
        {removing && (
          <ConfirmDialog
            title={`Remove "${removing.title}"?`}
            message="This section and its text are removed from the rulebook."
            confirmLabel="Remove"
            danger
            onCancel={() => setRemoving(null)}
            onConfirm={() => {
              setSections((all) => all.filter((s) => s.id !== removing.id));
              setSelected(null);
              setRemoving(null);
            }}
          />
        )}
      </div>
    </StyleContext.Provider>
  );
}
