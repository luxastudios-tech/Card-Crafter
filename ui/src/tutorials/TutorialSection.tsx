// The tutorial part of the scenario editor: record a match as steps, write
// what each one says, and check that all of them can be followed.
import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { errorMessage } from "../api/client";
import type { Card, Deck, SetupSnapshot } from "../api/types";
import { Notice, Section } from "../components/ui";
import type { ScenarioData } from "../scenarios/model";
import { expand, playerName } from "../routes/TestBench";
import { BUTTON_LABELS, MOVE_LABELS, moveKinds, moveOf, picksText, tutorialApi, usableAbilities, withCard, withDecks, type ScriptedMove, type TutorialButton, type TutorialCheck, type TutorialData, type TutorialMove, type TutorialPoint, type TutorialStep } from "./model";
import { spaceName } from "../scenarios/PlaceFields";

interface Game {
  snap: SetupSnapshot;
  cards: Card[];
  readOnly: boolean;
}

function CardSelect({ label, value, any, game, onChange }: { label: string; value: string; any?: string; game: Game; onChange: (id: string) => void }) {
  return (
    <select aria-label={label} value={value} disabled={game.readOnly} onChange={(e) => onChange(e.target.value)}>
      {any && <option value="">{any}</option>}
      {!(any && !value) && !game.cards.some((c) => c.id === value) && <option value={value}>{value ? "A card no longer in the game" : "Pick a card"}</option>}
      {game.cards.map((c) => (
        <option key={c.id} value={c.id}>
          {c.name}
        </option>
      ))}
    </select>
  );
}

/** What a move needs besides its kind. */
function MoveDetails({ m, label, game, onChange }: { m: TutorialMove; label: string; game: Game; onChange: (m: TutorialMove) => void }) {
  const { snap, cards } = game;
  const nameOf = (id: string) => cards.find((c) => c.id === id)?.name ?? "a missing card";
  if (m.type === "handOver") return <span className="small">Player {m.player + 1}</span>;
  if (m.type === "choose")
    return m.picks ? (
      <span className="row">
        <span className="small">Picks {picksText(m.picks, nameOf)}</span>
        <button type="button" className="link small" disabled={game.readOnly} onClick={() => onChange({ type: "choose" })}>
          Allow any answer
        </button>
      </span>
    ) : (
      <span className="muted small">Any answer</span>
    );
  if (!("cardId" in m)) return null;
  const abilities = m.type === "activate" ? usableAbilities(cards.find((c) => c.id === m.cardId), snap) : [];
  return (
    <>
      <CardSelect label={`${label}: card`} value={m.cardId} game={game} onChange={(id) => onChange(withCard(m, id, cards, snap))} />
      {m.type === "activate" && (
        <select aria-label={`${label}: ability`} value={m.ability} disabled={game.readOnly} onChange={(e) => onChange({ type: "activate", cardId: m.cardId, ability: e.target.value })}>
          {!abilities.some((a) => a.id === m.ability) && <option value={m.ability}>{m.ability ? "The recorded ability" : "This card has none to use"}</option>}
          {abilities.map((a) => (
            <option key={a.id} value={a.id}>
              {a.name}
            </option>
          ))}
        </select>
      )}
      {m.type === "play" && (
        <select aria-label={`${label}: to`} value={m.zone ?? ""} disabled={game.readOnly} onChange={(e) => onChange({ ...m, zone: e.target.value || undefined })}>
          <option value="">Wherever it goes</option>
          {snap.rules.zones.map((z) => (
            <option key={z.id} value={z.id}>
              to {z.name}
            </option>
          ))}
        </select>
      )}
      {m.type === "play" && m.onto && <span className="small">on {nameOf(m.onto)}</span>}
      {m.type === "play" && m.space && (
        <span className="row">
          <span className="small">on {spaceName(snap, m.space)}</span>
          <button type="button" className="link small" disabled={game.readOnly} onClick={() => onChange({ ...m, space: undefined })}>
            Allow any space
          </button>
        </span>
      )}
      {m.type === "attack" && (
        <span className="row">
          <span className="small">{m.target ? `Attacks ${picksText([m.target], nameOf)}` : "Attacks anything"}</span>
          {m.target && (
            <button type="button" className="link small" disabled={game.readOnly} onClick={() => onChange({ type: "attack", cardId: m.cardId })}>
              Allow any target
            </button>
          )}
        </span>
      )}
      {m.type === "block" &&
        (m.none ? (
          <span className="small">does not block after all</span>
        ) : (
          <CardSelect label={`${label}: attacker`} value={m.attacker ?? ""} any="Any attacker" game={game} onChange={(id) => onChange({ type: "block", cardId: m.cardId, attacker: id || undefined })} />
        ))}
      {m.type === "splitDamage" && <span className="small">as {m.amounts.join(" and ") || "it is"}</span>}
    </>
  );
}

function MoveEditor({ m, label, game, message, onChange }: { m: TutorialMove | undefined; label: string; game: Game; message?: boolean; onChange: (m: TutorialMove | undefined) => void }) {
  return (
    <>
      <select aria-label={label} value={m?.type ?? ""} disabled={game.readOnly} onChange={(e) => onChange(e.target.value ? moveOf(e.target.value as TutorialMove["type"], m, game.cards, game.snap) : undefined)}>
        {message && <option value="">The player presses Next</option>}
        {moveKinds(game.snap, m?.type).map((t) => (
          <option key={t} value={t}>
            {MOVE_LABELS[t]}
          </option>
        ))}
      </select>
      {m && <MoveDetails m={m} label={label} game={game} onChange={onChange} />}
    </>
  );
}

function PointEditor({ step, label, game, onChange }: { step: TutorialStep; label: string; game: Game; onChange: (p: TutorialPoint | undefined) => void }) {
  const { snap, cards, readOnly } = game;
  const p = step.point;
  const players = Array.from({ length: snap.rules.players }, (_, n) => n);
  const change = (type: string) => {
    if (type === "card") onChange({ type, cardId: cards[0]?.id ?? "", player: 0 });
    else if (type === "zone") onChange({ type, zone: snap.rules.zones[0]?.id ?? "", player: 0 });
    else if (type === "player") onChange({ type, player: 0 });
    else if (type === "button") onChange({ type, button: "endTurn" });
    else onChange(undefined);
  };
  return (
    <>
      <select aria-label={label} value={p?.type ?? ""} disabled={readOnly} onChange={(e) => change(e.target.value)}>
        <option value="">{step.wait ? "What the move uses" : "Nothing"}</option>
        <option value="card">A card</option>
        <option value="zone">A zone</option>
        <option value="player">A player's name and amounts</option>
        <option value="button">A button</option>
      </select>
      {p?.type === "card" && <CardSelect label={`${label}: card`} value={p.cardId} game={game} onChange={(cardId) => onChange({ ...p, cardId })} />}
      {p?.type === "zone" && (
        <select aria-label={`${label}: zone`} value={p.zone} disabled={readOnly} onChange={(e) => onChange({ ...p, zone: e.target.value })}>
          {snap.rules.zones.map((z) => (
            <option key={z.id} value={z.id}>
              {z.name}
            </option>
          ))}
        </select>
      )}
      {p?.type === "button" && (
        <select aria-label={`${label}: button`} value={p.button} disabled={readOnly} onChange={(e) => onChange({ type: "button", button: e.target.value as TutorialButton })}>
          {(Object.keys(BUTTON_LABELS) as TutorialButton[]).filter((b) => b !== "fightOn" || b === p.button || !!snap.rules.combat?.system).map((b) => (
            <option key={b} value={b}>
              {BUTTON_LABELS[b]}
            </option>
          ))}
        </select>
      )}
      {p && p.type !== "button" && (
        <select aria-label={`${label}: whose`} value={p.player} disabled={readOnly} onChange={(e) => onChange({ ...p, player: Number(e.target.value) })}>
          {players.map((n) => (
            <option key={n} value={n}>
              {n === 0 ? "the player's" : `${playerName(n)}'s`}
            </option>
          ))}
        </select>
      )}
    </>
  );
}

function StepRow({ s, i, last, game, problem, aside, onChange, onMove, onInsert, onRemove }: { s: TutorialStep; i: number; last: boolean; game: Game; problem?: string; aside: boolean; onChange: (s: TutorialStep) => void; onMove: (by: -1 | 1) => void; onInsert: () => void; onRemove: () => void }) {
  const n = `Step ${i + 1}`;
  const off = game.readOnly;
  return (
    <li className={`tutorial-step${problem ? " broken" : ""}`} aria-label={n}>
      <span className="puzzle-number" aria-hidden="true">
        {i + 1}
      </span>
      <div className="grow stack tight">
        <textarea aria-label={`${n} message`} rows={2} maxLength={1000} value={s.text ?? ""} disabled={off} placeholder="What the player reads" onChange={(e) => onChange({ ...s, text: e.target.value })} />
        <div className="row wrap">
          <span className="small">Goes on when</span>
          <MoveEditor m={s.wait} label={`${n} waits for`} game={game} message onChange={(wait) => onChange({ ...s, wait })} />
        </div>
        <div className="row wrap">
          <span className="small">Points at</span>
          <PointEditor step={s} label={`${n} points at`} game={game} onChange={(point) => onChange({ ...s, point })} />
        </div>
        <div className="row wrap">
          <label className="check small" title="Until then the player may do anything they like, not only this">
            <input type="checkbox" checked={!!s.free} disabled={off} onChange={(e) => onChange({ ...s, free: e.target.checked })} />
            Free play until then
          </label>
          {!s.wait && (
            <label className="check small" title="Otherwise it shows when the player has to act again">
              <input type="checkbox" checked={!!s.early} disabled={off} onChange={(e) => onChange({ ...s, early: e.target.checked })} />
              Show it before the opponent goes on
            </label>
          )}
          <span className="spacer" />
          <button type="button" className="small" disabled={off || i === 0} aria-label={`Move step ${i + 1} up`} onClick={() => onMove(-1)}>
            ↑
          </button>
          <button type="button" className="small" disabled={off || last} aria-label={`Move step ${i + 1} down`} onClick={() => onMove(1)}>
            ↓
          </button>
          <button type="button" className="small" disabled={off} aria-label={`Add a message before step ${i + 1}`} onClick={onInsert}>
            Add a message before
          </button>
          <button type="button" className="small danger-text" disabled={off} aria-label={`Remove step ${i + 1}`} onClick={onRemove}>
            Remove
          </button>
        </div>
        {problem && <Notice kind="error">It stops here: {problem}.</Notice>}
        {aside && <p className="small muted">Before this step the player has something to answer that no step is about. It works, but a step for it explains it.</p>}
      </div>
    </li>
  );
}

function ScriptEditor({ script, game, onChange }: { script: ScriptedMove[]; game: Game; onChange: (s: ScriptedMove[]) => void }) {
  const set = (i: number, patch: Partial<ScriptedMove>) => onChange(script.map((m, n) => (n === i ? { ...m, ...patch } : m)));
  const last = script[script.length - 1];
  return (
    <details className="tutorial-script">
      <summary>
        What the opponent does ({script.length} {script.length === 1 ? "move" : "moves"})
      </summary>
      <p className="muted small">The opponent makes these moves in their turn, in this order. Moves that are not possible are left out, and in a turn without any the opponent plays normally.</p>
      <ol aria-label="Opponent's moves">
        {script.map((m, i) => (
          <li key={i} className="row wrap" aria-label={`Move ${i + 1}`}>
            <label className="small">
              Turn{" "}
              <input type="number" className="scenario-number" aria-label={`Move ${i + 1} turn`} min={1} value={m.turn} disabled={game.readOnly} onChange={(e) => set(i, { turn: Math.max(1, Math.trunc(Number(e.target.value)) || 1) })} />
            </label>
            {game.snap.rules.players > 2 && (
              <select aria-label={`Move ${i + 1} player`} value={m.player ?? 1} disabled={game.readOnly} onChange={(e) => set(i, { player: Number(e.target.value) })}>
                {Array.from({ length: game.snap.rules.players - 1 }, (_, n) => (
                  <option key={n} value={n + 1}>
                    {playerName(n + 1)}
                  </option>
                ))}
              </select>
            )}
            <MoveEditor m={m.action} label={`Move ${i + 1}`} game={game} onChange={(action) => action && set(i, { action })} />
            <button type="button" className="small danger-text" disabled={game.readOnly} aria-label={`Remove move ${i + 1}`} onClick={() => onChange(script.filter((_, n) => n !== i))}>
              Remove
            </button>
          </li>
        ))}
      </ol>
      <button type="button" className="small" disabled={game.readOnly} onClick={() => onChange([...script, { turn: last?.turn ?? 2, ...(last?.player ? { player: last.player } : {}), action: { type: "endTurn" } }])}>
        Add a move
      </button>
    </details>
  );
}

function DeckFiller({ data, decks, game, onChange }: { data: ScenarioData; decks: Deck[]; game: Game; onChange: (d: ScenarioData) => void }) {
  const [ids, setIds] = useState<string[]>([]);
  const { snap, cards } = game;
  const zone = snap.rules.zones.find((z) => z.role === "deck")?.id;
  if (!zone || decks.length === 0) return null;
  const chosen = Array.from({ length: snap.rules.players }, (_, p) => decks.find((d) => d.id === ids[p]));
  return (
    <details>
      <summary>Fill the decks from saved decks</summary>
      <p className="muted small">Shuffles them once and keeps that order, so every player sees the same cards. Rearrange them below. The starting hand is drawn from the top.</p>
      <div className="row wrap">
        {chosen.map((d, p) => (
          <label key={p}>
            {playerName(p)}
            <select aria-label={`${playerName(p)} cards from`} value={d?.id ?? ""} disabled={game.readOnly} onChange={(e) => setIds(chosen.map((x, n) => (n === p ? e.target.value : (x?.id ?? ""))))}>
              <option value="">Leave as it is</option>
              {decks.map((x) => (
                <option key={x.id} value={x.id}>
                  {x.name}
                </option>
              ))}
            </select>
          </label>
        ))}
        <button type="button" disabled={game.readOnly || !chosen.some(Boolean)} onClick={() => onChange(withDecks(data, chosen.map((d) => (d ? expand(d.cards, cards) : [])), zone, snap.rules.setup.startingHand))}>
          Shuffle and place
        </button>
      </div>
    </details>
  );
}

/** `save`: keep the changes first; false when that failed. */
export function TutorialSection({ id, data, decks, snap, cards, readOnly, ready, save, onChange }: { id: string; data: ScenarioData; decks: Deck[]; snap: SetupSnapshot; cards: Card[]; readOnly: boolean; ready: boolean; save: () => Promise<boolean>; onChange: (d: ScenarioData) => void }) {
  const navigate = useNavigate();
  const [found, setFound] = useState<TutorialCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [computer, setComputer] = useState(false);
  const t = data.tutorial;
  const steps = t?.steps ?? [];
  const game: Game = { snap, cards, readOnly };
  // What was found belongs to the steps as they were then.
  useEffect(() => setFound(null), [data]);

  const set = (patch: Partial<TutorialData>) => onChange({ ...data, tutorial: { ...t, ...patch } });
  const setSteps = (next: TutorialStep[]) => set({ steps: next });
  const act = async (f: () => Promise<void>) => {
    setError(null);
    try {
      if (await save()) await f();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const check = () =>
    act(async () => {
      setChecking(true);
      try {
        setFound(await tutorialApi.check(id));
      } finally {
        setChecking(false);
      }
    });
  const play = () =>
    act(async () => {
      await tutorialApi.start(id);
      navigate("/game");
    });
  const record = () =>
    act(async () => {
      await tutorialApi.record(id, computer);
      navigate("/bench");
    });
  const broken = found?.problem;

  return (
    <Section title="Tutorial">
      <label className="check">
        <input
          type="checkbox"
          checked={!!t}
          disabled={readOnly || !!data.puzzle}
          onChange={(e) => {
            if (!e.target.checked) onChange({ ...data, tutorial: undefined });
            // The cards come in a fixed order, so no saved decks.
            else onChange({ ...data, tutorial: {}, players: data.players?.map((p) => ({ ...p, deckId: undefined })) });
          }}
        />
        Teach new players the game on this board, step by step
      </label>
      {data.puzzle && <p className="muted small">A board is a puzzle or a tutorial, not both.</p>}
      {t && (
        <>
          <p className="muted small">The player is Player 1; the computer plays the others. New players are offered the first tutorial once when they open the published game, and find all of them in its menu. Only cards you place are in the decks, and everything falls the same way every time.</p>
          <DeckFiller data={data} decks={decks} game={game} onChange={onChange} />
          <div className="row wrap">
            <button type="button" className={steps.length ? undefined : "primary"} disabled={!ready || checking || readOnly} title="Play the match on the test bench; your moves become the steps" onClick={() => void record()}>
              {steps.length ? "Record again" : "Record the steps"}
            </button>
            <label className="check small" title="Otherwise you play both sides, and decide what the opponent does">
              <input type="checkbox" checked={computer} onChange={(e) => setComputer(e.target.checked)} />
              The computer plays the opponent while recording
            </label>
            <span className="spacer" />
            <button type="button" disabled={!ready || checking || steps.length === 0} onClick={() => void check()}>
              {checking ? "Following every step…" : "Check every step"}
            </button>
            <button type="button" className={steps.length ? "primary" : undefined} disabled={!ready || checking || steps.length === 0} onClick={() => void play()}>
              Play it
            </button>
          </div>
          {steps.length > 0 && <p className="muted small">Recording again keeps your messages for as long as you make the same moves.</p>}
          {error && <Notice kind="error">{error}</Notice>}
          {broken && (
            <Notice kind="error">
              Step {broken.step + 1} does not work: {broken.why}.
            </Notice>
          )}
          {found && !broken && <Notice kind="success">Every step can be followed to the end.</Notice>}
          <ol className="tutorial-steps" aria-label="Steps">
            {steps.map((s, i) => (
              <StepRow
                key={i}
                s={s}
                i={i}
                last={i === steps.length - 1}
                game={game}
                problem={broken?.step === i ? broken.why : undefined}
                aside={!!found?.asides?.includes(i)}
                onChange={(n) => setSteps(steps.map((x, k) => (k === i ? n : x)))}
                onMove={(by) => {
                  const next = [...steps];
                  [next[i], next[i + by]] = [next[i + by], next[i]];
                  setSteps(next);
                }}
                onInsert={() => setSteps([...steps.slice(0, i), { text: "" }, ...steps.slice(i)])}
                onRemove={() => setSteps(steps.filter((_, k) => k !== i))}
              />
            ))}
          </ol>
          <div>
            <button type="button" className="small" disabled={readOnly} onClick={() => setSteps([...steps, { text: "" }])}>
              Add a step
            </button>
          </div>
          <label>
            After the last step
            <textarea aria-label="After the last step" rows={2} maxLength={1000} value={t.ending ?? ""} disabled={readOnly} placeholder="e.g. That's it! Finish this match, or start one of your own." onChange={(e) => set({ ending: e.target.value })} />
          </label>
          <ScriptEditor script={t.script ?? []} game={game} onChange={(script) => set({ script })} />
        </>
      )}
    </Section>
  );
}
