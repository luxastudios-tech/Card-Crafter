// What a window shows when another one changed the project: screens that only
// list things read them again, screens with work in them ask first. Screens
// that run a match can be in one window at a time.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { cardsChanged, errorMessage } from "../api/client";
import { Notice } from "../components/ui";
import { NAV_ITEMS } from "../nav";
import { useApp } from "../state/AppContext";
import { claimScreen, isSideWindow, nameWindow, onOtherWindow, onWentBack, openWindow } from "./windows";

/** Screens without anything to lose: shown afresh by themselves. */
const LISTS = new Set(["/", "/dashboard", "/cards/trash", "/project", "/templates"]);
/** Screens that take care of it themselves. */
const OWN = new Set(["/cards"]);
/** Where notes and plans are worked on. */
const NOTES = new Set(["/set-plan"]);
/** Screens on a match (or draft) there is only one of. */
const SINGLE = new Set(["/bench", "/game", "/limited-test"]);
const PLAY = new Set(["/bench", "/game"]);

/** Name of the screen at an address. */
export function screenName(path: string): string {
  return NAV_ITEMS.filter((i) => (i.path === "/" ? path === "/" : path === i.path || path.startsWith(`${i.path}/`))).sort((a, b) => b.path.length - a.path.length)[0]?.label ?? "Homebrew";
}

export function OtherWindows({ children }: { children: ReactNode }) {
  const { refresh } = useApp();
  const { pathname } = useLocation();
  const navigate = useNavigate();
  const [round, setRound] = useState(0);
  const [stale, setStale] = useState(false);
  const [taken, setTaken] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const path = useRef(pathname);
  path.current = pathname;

  useEffect(() => {
    setStale(false);
    setTaken(false);
    if (SINGLE.has(pathname)) claimScreen(pathname);
    if (isSideWindow()) nameWindow(`${screenName(pathname)} - Homebrew`);
  }, [pathname]);

  useEffect(
    () =>
      onOtherWindow((change) => {
        const at = path.current;
        if (change === "settings") void refresh();
        else if (change === "project") {
          void refresh();
          navigate("/project");
          setRound((r) => r + 1);
        } else if (change === "data") {
          cardsChanged();
          if (LISTS.has(at)) setRound((r) => r + 1);
          else if (!OWN.has(at)) setStale(true);
        } else if (change === "notes") {
          if (LISTS.has(at)) setRound((r) => r + 1);
          else if (NOTES.has(at)) setStale(true);
        } else if (change.screen === at) setTaken(true);
      }),
    [refresh, navigate],
  );

  // Undo and redo show this screen afresh; a screen on something that is gone
  // gives way to the list it was on.
  useEffect(
    () =>
      onWentBack((touched) => {
        const at = path.current;
        // The library reads its cards again by itself.
        if (OWN.has(at) && touched.every((t) => t.table === "cards")) return;
        const id = at.split("/").pop();
        if (touched.some((t) => t.gone && t.id === id)) navigate(at.slice(0, at.lastIndexOf("/")), { replace: true });
        setStale(false);
        setRound((r) => r + 1);
      }),
    [navigate],
  );

  // Ctrl+click, or a click with the middle button, opens a link of the app
  // in a window of its own.
  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      if (e.type === "auxclick" ? e.button !== 1 : !(e.ctrlKey || e.metaKey)) return;
      const href = (e.target as Element | null)?.closest?.("a[href^='#/']")?.getAttribute("href");
      if (!href) return;
      e.preventDefault();
      e.stopPropagation();
      openWindow(href.slice(1)).catch((x) => setError(errorMessage(x)));
    };
    window.addEventListener("click", onClick, true);
    window.addEventListener("auxclick", onClick, true);
    return () => {
      window.removeEventListener("click", onClick, true);
      window.removeEventListener("auxclick", onClick, true);
    };
  }, []);

  if (taken)
    return (
      <div className="panel stack">
        <h2>{screenName(pathname)} is open in another window</h2>
        <p>Only one window can show it at a time, because there is one match.</p>
        <div>
          <button
            type="button"
            className="primary"
            onClick={() => {
              claimScreen(pathname);
              setTaken(false);
              setStale(false);
            }}
          >
            Use it here
          </button>
        </div>
      </div>
    );
  return (
    <>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {stale && (
        <Notice kind="info" onDismiss={() => setStale(false)}>
          The project changed in another window.{" "}
          {PLAY.has(pathname) ? "A new or restarted match plays with the changes." : "Changes you have not saved here are lost when you load it again. Saving here replaces what was saved there if it is the same thing."}{" "}
          <button
            type="button"
            className="link"
            onClick={() => {
              setStale(false);
              setRound((r) => r + 1);
            }}
          >
            Load it again
          </button>
        </Notice>
      )}
      <div className="contents" key={round}>
        {children}
      </div>
    </>
  );
}
