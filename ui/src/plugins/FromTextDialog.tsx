// "From text…": the assistant reads what a card says and suggests abilities.
// Nothing is added until the creator picks it.
import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import { errorMessage } from "../api/client";
import type { Ability, SetupSnapshot } from "../api/types";
import { Modal, Notice } from "../components/ui";
import type { Option } from "../effects/controls";
import { describeAbility, type DescribeContext } from "../effects/describe";
import { gameFacts } from "./gameFacts";
import { pluginApi, type InstalledPlugin, type TextPart } from "./pluginApi";

let jobs = 0;

export function FromTextDialog({
  snap,
  ctx,
  cards,
  card,
  room,
  onAdd,
  onClose,
}: {
  snap: SetupSnapshot;
  ctx: DescribeContext;
  cards: Option[];
  /** The card being edited, when there is one. */
  card: { name: string; type: string; text: string };
  /** How many more abilities fit. */
  room: number;
  onAdd: (a: Ability[]) => void;
  onClose: () => void;
}) {
  const [reader, setReader] = useState<InstalledPlugin | null | undefined>(undefined);
  const [text, setText] = useState(card.text);
  const [job, setJob] = useState<string | null>(null);
  const [stage, setStage] = useState("");
  const [parts, setParts] = useState<TextPart[] | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const running = useRef<string | null>(null);

  useEffect(() => {
    let live = true;
    pluginApi.cardTextReader().then(
      (r) => live && setReader(r),
      (e) => {
        if (!live) return;
        setReader(null);
        setError(errorMessage(e));
      },
    );
    return () => {
      live = false;
      if (running.current) void pluginApi.cancel(running.current);
      running.current = null;
    };
  }, []);

  async function read() {
    const name = `read:${Date.now()}:${++jobs}`;
    running.current = name;
    setJob(name);
    setStage("");
    setError(null);
    setParts(null);
    try {
      const got = await pluginApi.readCardText({ text, cardName: card.name, cardType: card.type, game: gameFacts(snap, cards, text) }, name, (p) => running.current === name && setStage(p.stage ?? ""));
      if (running.current !== name) return;
      setParts(got);
      // What has something to look at waits for the creator's own tick.
      setPicked(new Set(got.flatMap((p, i) => (p.ability && !p.notes?.length ? [i] : []))));
    } catch (e) {
      if (running.current === name) setError(errorMessage(e));
    } finally {
      if (running.current === name) {
        running.current = null;
        setJob(null);
      }
    }
  }
  const stop = () => {
    if (running.current) void pluginApi.cancel(running.current);
    running.current = null;
    setJob(null);
  };

  const missing = reader?.downloads.find((d) => !d.ready);
  const usable = !!reader && !missing;
  const chosen = (parts ?? []).flatMap((p, i) => (p.ability && picked.has(i) ? [p.ability] : []));
  const toggle = (i: number) => {
    const next = new Set(picked);
    if (!next.delete(i)) next.add(i);
    setPicked(next);
  };

  return (
    <Modal title="Abilities from text" onClose={onClose}>
      {reader === null && (
        <Notice>
          This needs the assistant plugin, installed and switched on. See <Link to="/settings">Settings</Link>, under Plugins.
        </Notice>
      )}
      {missing && (
        <Notice>
          The assistant still needs {missing.name}. Download it in <Link to="/settings">Settings</Link>, under Plugins.
        </Notice>
      )}
      <label>
        What the card says
        <textarea
          rows={4}
          maxLength={2000}
          value={text}
          disabled={!!job}
          onChange={(e) => {
            setText(e.target.value);
            setParts(null);
          }}
        />
      </label>
      <p className="muted small">The assistant works on this computer; your cards are not sent anywhere. It makes mistakes, so compare each ability with your text.</p>
      <div className="row wrap">
        {job ? (
          <>
            <span role="status">{stage === "loading" ? "Starting the assistant…" : "Reading the card…"}</span>
            <button type="button" onClick={stop}>
              Stop
            </button>
          </>
        ) : (
          <button type="button" className={parts ? "" : "primary"} disabled={!usable || !text.trim()} onClick={() => void read()}>
            {parts ? "Read again" : "Read the text"}
          </button>
        )}
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {parts && (
        <ul className="plain-list" aria-label="What the assistant found">
          {parts.length === 0 && <li className="muted">There is nothing in this text that needs an ability.</li>}
          {parts.map((p, i) => (
            <li key={i} className="effect-row">
              <p className="muted small">“{p.text}”</p>
              {p.ability && (
                <label className="check">
                  <input type="checkbox" checked={picked.has(i)} onChange={() => toggle(i)} />
                  <span>{describeAbility(p.ability, ctx)}</span>
                </label>
              )}
              {p.skipped && <p className="small">No ability needed.</p>}
              {p.problem && <p className="warning-text small">{p.problem} Build this one yourself.</p>}
              {p.notes?.map((n) => (
                <p key={n} className="warning-text small">
                  {n}
                </p>
              ))}
            </li>
          ))}
        </ul>
      )}
      {chosen.length > room && <p className="warning-text small">Only {room} more abilities fit here.</p>}
      <div className="modal-actions">
        <button type="button" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="primary" disabled={!chosen.length || chosen.length > room} onClick={() => onAdd(chosen)}>
          {chosen.length > 1 ? `Add ${chosen.length} abilities` : "Add ability"}
        </button>
      </div>
    </Modal>
  );
}
