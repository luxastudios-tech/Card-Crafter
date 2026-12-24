// The replay theater: a recorded match played like a video on the game's
// own table, with its animations and sounds. It only watches: nothing on
// the table can be pressed except to look at a card.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { api, errorMessage } from "../api/client";
import type { BenchView, Card, SetupSnapshot, Viewer } from "../api/types";
import { useMusic, useTableSounds } from "../audio/useGameSounds";
import { SoundToggle } from "../audio/SoundSettingsPanel";
import { Notice } from "../components/ui";
import { chosenTableLook, tableLookFor } from "../frontend/model";
import { playerName } from "../routes/TestBench";
import { effectiveHoverZoom, hoverZoomEnabled } from "../table/battle";
import { TalkBubble } from "../table/computer";
import { TableFontFace, TableSurface, themeStyle, type TableCtx } from "../table/TableRenderer";
import { vfxOverlay } from "../vfx/components";
import { animationsEnabled, useTableVisuals } from "../vfx/useTableVisuals";
import { newLines, nextTurn, previousTurn, SPEEDS, stepTime, theaterApi, turnAt, type TheaterInfo, type TheaterSource } from "./model";

interface Shown {
  table: BenchView;
  step: number;
  /** What this step did, for the caption. */
  lines: string[];
  /** Reached by jumping: what happened in between is not acted out. */
  jumped: boolean;
}

export interface TheaterProps {
  source: TheaterSource;
  projectId: string;
  title: string;
  /** The seat to watch from first. */
  seat?: number;
  onClose: () => void;
}

export function ReplayTheater(props: TheaterProps) {
  const [ready, setReady] = useState<{ info: TheaterInfo; snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { source, onClose } = props;
  useEffect(() => {
    let live = true;
    Promise.all([theaterApi.open(source), api.getSetup(), api.listCards({})]).then(
      ([info, snap, cards]) => live && setReady({ info, snap, cards: new Map(cards.map((c) => [c.id, c])) }),
      (e) => live && setError(errorMessage(e)),
    );
    return () => {
      live = false;
      void theaterApi.close().catch(() => undefined);
    };
  }, []);
  return createPortal(
    ready ? (
      <Stage {...props} {...ready} />
    ) : (
      <div className="theater theater-wait" role="dialog" aria-modal="true" aria-label="Replay theater">
        {error ? <Notice kind="error">{error}</Notice> : <p>Setting up the replay…</p>}
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
    ),
    document.body,
  );
}

function Stage({ info, snap, cards, projectId, title, seat: firstSeat = 0, onClose }: TheaterProps & { info: TheaterInfo; snap: SetupSnapshot; cards: Map<string, Card> }) {
  const [shown, setShown] = useState<Shown | null>(null);
  const [playing, setPlaying] = useState(true);
  const [speed, setSpeed] = useState<number>(1);
  const [seat, setSeat] = useState(firstSeat);
  const [bothHands, setBothHands] = useState(false);
  const [selected, setSelected] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const viewer: Viewer = useMemo(() => (bothHands ? { type: "developer" } : { type: "player", player: seat }), [bothHands, seat]);
  const layout = tableLookFor(snap.rules, chosenTableLook(projectId));
  const nameOf = useCallback((p: number) => info.players[p] || playerName(p), [info]);

  // Only the answer to the newest request is shown.
  const asked = useRef(0);
  const at = useRef(0);
  const show = useCallback(
    async (step: number, jumped: boolean) => {
      const n = ++asked.current;
      try {
        const table = await theaterApi.view(step, viewer);
        if (n !== asked.current) return;
        at.current = step;
        setShown((was) => {
          const log = was?.table.view.log;
          const after = jumped || !log ? null : (log[log.length - 1]?.seq ?? 0);
          return { table, step, jumped, lines: after === null ? [] : newLines(table.view.log, after).map((l) => l.text) };
        });
      } catch (e) {
        if (n !== asked.current) return;
        setPlaying(false);
        setError(errorMessage(e));
      }
    },
    [viewer],
  );
  // The first board, and the same moment again from another side.
  useEffect(() => {
    void show(at.current, true);
  }, [show]);

  const step = shown?.step ?? 0;
  const atEnd = step >= info.steps;
  useEffect(() => {
    if (!playing || !shown) return;
    if (atEnd) {
      setPlaying(false);
      return;
    }
    const wait = shown.jumped ? 700 : stepTime(shown.lines.length);
    const t = window.setTimeout(() => void show(shown.step + 1, false), wait / speed);
    return () => window.clearTimeout(t);
  }, [playing, shown, speed, atEnd, show]);

  const jump = (to: number) => void show(Math.max(0, Math.min(info.steps, to)), true);
  const toggle = () => {
    // From the start first: at the end there is nothing to play.
    if (!playing && atEnd) void show(0, true).then(() => setPlaying(true));
    else setPlaying(!playing);
  };
  const oneStep = (by: 1 | -1) => {
    setPlaying(false);
    if (by === 1 && !atEnd) void show(step + 1, false);
    if (by === -1) jump(step - 1);
  };

  useTableVisuals(root, shown?.table.view, snap, cards, animationsEnabled() && !!shown && !shown.jumped);
  useTableSounds(shown?.table.view, shown?.jumped ? null : snap, cards);
  useMusic(snap.rules.sound?.battleMusic, playing);
  // Effects started by this step play at the theater's speed.
  useLayoutEffect(() => {
    if (speed === 1 || typeof document.getAnimations !== "function") return;
    const overlay = vfxOverlay();
    for (const a of document.getAnimations()) {
      const el = (a.effect as KeyframeEffect | null)?.target;
      if (el && (overlay.contains(el) || root.current?.contains(el))) a.playbackRate = speed;
    }
  }, [shown, speed]);

  const keys = useRef<(e: KeyboardEvent) => void>(() => undefined);
  keys.current = (e) => {
    const on = (e.target as HTMLElement | null)?.tagName ?? "";
    if (e.key === "Escape") onClose();
    else if (e.key === " " && !/^(BUTTON|INPUT|SELECT)$/.test(on)) toggle();
    else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && !/^(INPUT|SELECT)$/.test(on)) oneStep(e.key === "ArrowRight" ? 1 : -1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => keys.current(e);
    window.addEventListener("keydown", onKey, true);
    frame.current?.focus();
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const view = shown?.table.view;
  const turn = turnAt(info.turns, step);
  const over = view?.status.type === "finished" ? view.status : null;
  const ctx: TableCtx | null = view
    ? {
        background: shown!.table.background,
        snap,
        cards,
        view,
        seat,
        selected,
        choosing: null,
        layout,
        hoverZoom: effectiveHoverZoom(layout, hoverZoomEnabled()),
        act: () => undefined,
        dragging: null,
        setDragging: () => undefined,
        onSelect: (c) => setSelected(c.instance === selected ? null : c.instance),
      }
    : null;
  return (
    <div ref={frame} tabIndex={-1} className={`theater game-table${layout?.theme?.buttonAssetId ? " button-images" : ""}`} style={themeStyle(layout)} role="dialog" aria-modal="true" aria-label="Replay theater">
      <TableFontFace layout={layout} />
      <div className="table-bar theater-top">
        <strong className="theater-title">{title}</strong>
        {view && (
          <span>
            {turn < 0 ? "Before the first turn" : `Turn ${view.turn} · ${nameOf(view.activePlayer)}'s turn · ${view.phase.name}`}
          </span>
        )}
        <span className="spacer" />
        <div className="segmented" role="group" aria-label="Whose side you see">
          {info.players.map((_, p) => (
            <button key={p} type="button" aria-pressed={seat === p} onClick={() => setSeat(p)}>
              {nameOf(p)}
            </button>
          ))}
        </div>
        <label className="check">
          <input type="checkbox" checked={bothHands} onChange={(e) => setBothHands(e.target.checked)} />
          Show every hand
        </label>
        <SoundToggle />
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
      {info.changed && <Notice kind="warning">{info.changed}</Notice>}
      {error && <Notice kind="error">{error}</Notice>}
      <div ref={root} className="theater-table">
        {ctx && (
          <Fitted free={layout?.mode === "free" || layout?.mode === "realms"}>
            <TableSurface ctx={ctx} />
          </Fitted>
        )}
      </div>
      <div className="theater-controls" role="group" aria-label="Playback">
        <div className="theater-caption" aria-live="off" aria-label="What just happened">
          {shown && <TalkBubble table={shown.table} />}
          {over && atEnd ? (
            <strong>{over.winners.length ? `${over.winners.map(nameOf).join(" and ")} won` : "No winner"}</strong>
          ) : (
            <span>{shown?.lines.slice(-3).join("  ·  ")}</span>
          )}
        </div>
        <input
          type="range"
          className="theater-track"
          aria-label="Position in the match"
          aria-valuetext={`Step ${step} of ${info.steps}${turn < 0 ? "" : `, turn ${info.turns[turn].turn}`}`}
          min={0}
          max={info.steps}
          value={step}
          onChange={(e) => jump(Number(e.target.value))}
        />
        <div className="row wrap theater-buttons">
          <button type="button" disabled={step === 0} onClick={() => jump(previousTurn(info.turns, step))}>
            Previous turn
          </button>
          <button type="button" disabled={step === 0} aria-label="One step back" title="One step back (left arrow)" onClick={() => oneStep(-1)}>
            ◂
          </button>
          <button type="button" className="primary theater-play" title="Space" onClick={toggle}>
            {playing ? "Pause" : atEnd && info.steps > 0 ? "Play again" : "Play"}
          </button>
          <button type="button" disabled={atEnd} aria-label="One step forward" title="One step forward (right arrow)" onClick={() => oneStep(1)}>
            ▸
          </button>
          <button type="button" disabled={atEnd} onClick={() => jump(nextTurn(info.turns, step, info.steps))}>
            Next turn
          </button>
          <label className="theater-turn">
            Go to
            <select aria-label="Go to turn" value={turn} onChange={(e) => jump(info.turns[Number(e.target.value)]?.step ?? 0)}>
              {(turn < 0 || info.turns[0]?.step > 0) && <option value={-1}>The start</option>}
              {info.turns.map((t, i) => (
                <option key={i} value={i}>
                  Turn {t.turn}, {nameOf(t.player)}
                </option>
              ))}
            </select>
          </label>
          <span className="spacer" />
          <div className="segmented" role="group" aria-label="Speed">
            {SPEEDS.map((s) => (
              <button key={s} type="button" aria-pressed={speed === s} aria-label={`${s === 0.5 ? "Half" : s} times speed`} onClick={() => setSpeed(s)}>
                {s === 0.5 ? "½" : s}×
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

/**
 * Shrinks the table until all of it shows. It only ever shrinks while a
 * match plays, so the picture does not pump as cards come and go.
 */
function Fitted({ free, children }: { free: boolean; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(1);
  useEffect(() => {
    const el = ref.current;
    const room = el?.parentElement;
    if (!el || !room || typeof ResizeObserver === "undefined") return;
    let size = "";
    const fit = () => {
      const now = `${room.clientWidth}x${room.clientHeight}`;
      const resized = now !== size;
      size = now;
      const wanted = Math.max(0.4, Math.min(1, room.clientHeight / el.offsetHeight));
      setScale((s) => (resized || wanted < s ? wanted : s));
    };
    const watch = new ResizeObserver(fit);
    watch.observe(el);
    watch.observe(room);
    return () => watch.disconnect();
  }, []);
  // A table laid out in rows uses the width it gains; a free one keeps its shape.
  return (
    <div ref={ref} className="theater-fit" style={{ transform: `scale(${scale})`, width: free ? "100%" : `${100 / scale}%`, transformOrigin: free ? "top center" : "top left" }}>
      {children}
    </div>
  );
}

/** A button that opens the theater over the screen it is on. */
export function WatchButton({ label = "Watch the replay", ariaLabel, disabled, className, ...theater }: Omit<TheaterProps, "onClose"> & { label?: string; ariaLabel?: string; disabled?: boolean; className?: string }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className={className} disabled={disabled} aria-label={ariaLabel} onClick={() => setOpen(true)}>
        {label}
      </button>
      {open && <ReplayTheater {...theater} onClose={() => setOpen(false)} />}
    </>
  );
}
