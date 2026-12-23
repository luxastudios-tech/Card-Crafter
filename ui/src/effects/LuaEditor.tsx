// The Lua editor: write, check, try and save your own effects.
//
// Work that is not saved stays in memory while you visit other screens. The
// core decides what may be saved where (see extensions/authoring.rs) and
// keeps every earlier version.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../api/client";
import type { SetupSnapshot } from "../api/types";
import { ConfirmDialog, formatDate, Modal, Notice, PageHeader } from "../components/ui";
import { BoardDiff, fieldNames } from "./BoardDiff";
import { CodeEditor, type CodeEditorHandle } from "./CodeEditor";
import { Num, Pick, type Option } from "./controls";
import { reloadEffectLibrary } from "./library";
import { LUA_REFERENCE } from "./luaReference";
import { rulesApi, type EffectDetails, type EffectDraft, type EffectSetting, type EffectStarter, type SaveEffect, type ScriptProblem, type ScriptTrial, type TryTarget } from "./rulesApi";

/** What is being written. `draft` is what was opened or last saved. */
export interface Work {
  draft: EffectDraft | null;
  manifest: EffectDetails;
  code: string;
  inProject: boolean;
}

// Kept while other screens are open. One per project, so ids of one game
// never end up in another.
let kept: { project: string; work: Work } | null = null;
export const keptWork = (project: string): Work | null => (kept?.project === project ? kept.work : null);
export function keepWork(project: string, work: Work | null) {
  kept = work && { project, work };
}

export const changed = (w: Work): boolean => !w.draft || w.code !== w.draft.code || JSON.stringify(w.manifest) !== JSON.stringify(w.draft.manifest);

const AUTHOR_KEY = "homebrew.effect-author";
const slug = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFKD")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 60);
const remembered = (): string => {
  try {
    return slug(localStorage.getItem(AUTHOR_KEY) ?? "") || "me";
  } catch {
    return "me";
  }
};
export const idFor = (author: string, name: string) => `${slug(author) || "me"}.${slug(name) || "effect"}`;

/** New work from a starter or a copy, under an id nobody uses. */
export function startWork(manifest: EffectDetails, code: string, taken: string[], name = manifest.name): Work {
  const author = remembered();
  let id = idFor(author, name);
  for (let n = 2; taken.includes(id); n++) id = `${idFor(author, name)}-${n}`;
  const { replaces: _, ...rest } = structuredClone(manifest);
  return { draft: null, manifest: { ...rest, id, name, version: "1.0.0" }, code, inProject: false };
}

const TARGET_KINDS: Option[] = [
  { value: "none", label: "Nothing (it picks for itself)" },
  { value: "card", label: "Cards" },
  { value: "player", label: "Players" },
  { value: "entity", label: "Cards or players" },
];
const TRY_TARGETS: Option[] = [
  { value: "theirCard", label: "An opponent's card" },
  { value: "yourCard", label: "One of your cards" },
  { value: "theirCards", label: "All of the opponent's cards" },
  { value: "yourCards", label: "All of your cards" },
  { value: "opponent", label: "The opponent" },
  { value: "you", label: "You" },
  { value: "none", label: "Nothing" },
];
const KINDS: Option[] = [
  { value: "action", label: "Action: a step of an ability" },
  { value: "condition", label: "Condition: says yes or no" },
  { value: "payment", label: "Payment: a way to pay element costs" },
];
const SETTING_KINDS: Option[] = [
  { value: "integer", label: "Whole number" },
  { value: "number", label: "Number" },
  { value: "string", label: "Text" },
  { value: "boolean", label: "Yes or no" },
  { value: "choice", label: "Choice" },
];

/** Choose what a new effect starts from. */
export function NewEffectDialog({ onStart, onClose }: { onStart: (s: EffectStarter) => void; onClose: () => void }) {
  const [list, setList] = useState<EffectStarter[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    rulesApi.effectStarters().then(setList, (e) => setError(errorMessage(e)));
  }, []);
  return (
    <Modal title="New Lua effect" onClose={onClose}>
      <p className="muted">Start from a small working example. It is filled in with this project's own fields and resources, and you can change all of it.</p>
      {error && <Notice kind="error">{error}</Notice>}
      <ul className="starter-list">
        {(list ?? []).map((s) => (
          <li key={s.id}>
            <button onClick={() => onStart(s)}>
              <strong>{s.id === "blank" ? "Empty effect" : s.manifest.name}</strong>
              <span className="muted small">{s.id === "blank" ? "Only writes a line in the log." : s.manifest.description}</span>
            </button>
          </li>
        ))}
      </ul>
      <div className="modal-actions">
        <button onClick={onClose}>Cancel</button>
      </div>
    </Modal>
  );
}

const emptyFor = (s: EffectSetting): unknown => s.default ?? (s.type === "boolean" ? false : s.type === "string" ? "" : s.type === "choice" ? (s.choices?.[0] ?? "") : (s.min ?? 0));

function SettingValue({ setting, label, value, onChange, disabled }: { setting: EffectSetting; label: string; value: unknown; onChange: (v: unknown) => void; disabled?: boolean }) {
  switch (setting.type) {
    case "boolean":
      return (
        <label className="check">
          <input type="checkbox" checked={value === true} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
          {label}
        </label>
      );
    case "choice":
      return <Pick label={label} value={String(value ?? "")} options={(setting.choices ?? []).map((c) => ({ value: c, label: c }))} disabled={disabled} onChange={onChange} />;
    case "string":
      return (
        <label>
          {label}
          <input value={String(value ?? "")} disabled={disabled} onChange={(e) => onChange(e.target.value)} />
        </label>
      );
    default:
      return <Num label={label} value={typeof value === "number" ? value : null} step={setting.type === "number" ? 0.1 : 1} disabled={disabled} onChange={onChange} />;
  }
}

function SettingsEditor({ list, disabled, onChange }: { list: EffectSetting[]; disabled?: boolean; onChange: (l: EffectSetting[]) => void }) {
  const edit = (i: number, patch: Partial<EffectSetting>) => onChange(list.map((s, j) => (j === i ? clean({ ...s, ...patch }) : s)));
  const add = () => {
    let n = 1;
    while (list.some((s) => s.key === `setting${n}`)) n++;
    onChange([...list, { key: `setting${n}`, type: "integer", label: `Setting ${n}`, required: true, default: 1 }]);
  };
  return (
    <fieldset className="lua-settings">
      <legend>Settings</legend>
      <p className="muted small">What can be set each time a card uses this effect. The code reads them as params.key.</p>
      {list.map((s, i) => (
        <div key={i} className="lua-setting" role="group" aria-label={`Setting ${s.label || s.key}`}>
          <label>
            Name
            <input value={s.label ?? ""} disabled={disabled} onChange={(e) => edit(i, { label: e.target.value })} />
          </label>
          <label>
            Key in the code
            <input className="mono" value={s.key} disabled={disabled} onChange={(e) => edit(i, { key: e.target.value.replace(/\W/g, "") })} />
          </label>
          <Pick label="Kind" value={s.type} options={SETTING_KINDS} disabled={disabled} onChange={(type) => edit(i, { type: type as EffectSetting["type"], default: undefined, min: undefined, max: undefined, choices: type === "choice" ? ["first", "second"] : undefined })} />
          {s.type === "choice" && (
            <label>
              Choices, separated by commas
              <input key={(s.choices ?? []).length === 0 ? "none" : "some"} defaultValue={(s.choices ?? []).join(", ")} disabled={disabled} onBlur={(e) => edit(i, { choices: e.target.value.split(",").map((c) => c.trim()).filter(Boolean), default: undefined })} />
            </label>
          )}
          {(s.type === "integer" || s.type === "number") && (
            <>
              <OptionalNumber label="At least" value={s.min} disabled={disabled} onChange={(min) => edit(i, { min })} />
              <OptionalNumber label="At most" value={s.max} disabled={disabled} onChange={(max) => edit(i, { max })} />
            </>
          )}
          <SettingValue setting={s} label="Starts as" value={s.default} disabled={disabled} onChange={(v) => edit(i, { default: v })} />
          <button className="link danger" disabled={disabled} onClick={() => onChange(list.filter((_, j) => j !== i))}>
            Remove {s.label || s.key}
          </button>
        </div>
      ))}
      <button disabled={disabled} onClick={add}>
        Add a setting
      </button>
    </fieldset>
  );
}

function OptionalNumber({ label, value, onChange, disabled }: { label: string; value: number | undefined; onChange: (v: number | undefined) => void; disabled?: boolean }) {
  return (
    <label>
      {label}
      <input type="number" value={value ?? ""} placeholder="any" disabled={disabled} onChange={(e) => onChange(e.target.value === "" ? undefined : Number(e.target.value))} />
    </label>
  );
}

const clean = (s: EffectSetting): EffectSetting => Object.fromEntries(Object.entries(s).filter(([, v]) => v !== undefined)) as unknown as EffectSetting;

function DetailsForm({ work, onChange, disabled }: { work: Work; onChange: (w: Work) => void; disabled?: boolean }) {
  const m = work.manifest;
  const isNew = !work.draft;
  const set = (patch: Partial<EffectDetails>) => onChange({ ...work, manifest: { ...m, ...patch } });
  const kind = m.kind ?? "action";
  const [ns, ...rest] = m.id.split(".");
  const follows = rest.join(".") === slug(m.name) || rest.join(".") === "effect";
  const rename = (name: string) => set(isNew && follows ? { name, id: idFor(ns, name) } : { name });
  const permission = (id: string, on: boolean) => set({ permissions: on ? [...(m.permissions ?? []), id] : (m.permissions ?? []).filter((p) => p !== id) });
  return (
    <div className="lua-details">
      <label>
        Name
        <input value={m.name} disabled={disabled} onChange={(e) => rename(e.target.value)} />
      </label>
      <label>
        Description
        <textarea rows={2} value={m.description ?? ""} disabled={disabled} onChange={(e) => set({ description: e.target.value })} />
      </label>
      <label>
        Id
        <input className="mono" value={m.id} disabled={disabled || !isNew} onChange={(e) => set({ id: e.target.value.toLowerCase() })} />
        <small className="muted">{isNew ? "Your name, a dot and the effect's name. Cards find the effect by it, so it stays the same once saved." : "Cards find the effect by this id, so it stays the same."}</small>
      </label>
      <div className="row wrap">
        <label>
          Version
          <input value={m.version} disabled={disabled} onChange={(e) => set({ version: e.target.value })} />
        </label>
        <label>
          Author
          <input value={m.author ?? ""} disabled={disabled} onChange={(e) => set({ author: e.target.value })} />
        </label>
      </div>
      <Pick
        label="What it is"
        value={kind}
        options={KINDS}
        disabled={disabled}
        onChange={(k) =>
          set({
            kind: k as EffectDetails["kind"],
            permissions: k === "condition" ? (m.permissions ?? []).filter((p) => p !== "game.modify") : m.permissions,
          })
        }
      />
      {kind === "action" && <Pick label="Acts on" value={m.targeting?.kind ?? "entity"} options={TARGET_KINDS} disabled={disabled} onChange={(k) => set({ targeting: { ...m.targeting, kind: k } })} />}
      <fieldset>
        <legend>Allowed to</legend>
        <label className="check">
          <input type="checkbox" checked={(m.permissions ?? []).includes("game.read")} disabled={disabled} onChange={(e) => permission("game.read", e.target.checked)} />
          Look at the game (only what its player can see)
        </label>
        <label className="check">
          <input type="checkbox" checked={(m.permissions ?? []).includes("game.modify")} disabled={disabled || kind === "condition"} onChange={(e) => permission("game.modify", e.target.checked)} />
          Change the game
        </label>
      </fieldset>
      <SettingsEditor list={m.parameters ?? []} disabled={disabled} onChange={(parameters) => set({ parameters })} />
      {isNew && (
        <Pick
          label="Save it"
          value={work.inProject ? "project" : "custom"}
          options={[
            { value: "custom", label: "On this computer, for all my projects" },
            { value: "project", label: "In this project, so it travels with it" },
          ]}
          disabled={disabled}
          onChange={(v) => onChange({ ...work, inProject: v === "project" })}
        />
      )}
    </div>
  );
}

const effectWord = (id: string) => id.replace(/^cardforge\./, "").replace(/-/g, " ");

function TrialResult({ trial, snap, goTo }: { trial: ScriptTrial; snap: SetupSnapshot; goTo: (line: number) => void }) {
  const names = useMemo(() => fieldNames(snap), [snap]);
  const known = useMemo(() => new Map([...snap.resources, ...snap.elements, ...snap.keywords].map((x) => [x.id, x.name])), [snap]);
  const word = (v: unknown): string => (typeof v === "string" ? (known.get(v) ?? names[v] ?? v) : JSON.stringify(v));
  return (
    <div className="lua-trial" aria-live="polite">
      {trial.error ? (
        <Notice kind="error">
          It stopped{trial.error.line ? ` on line ${trial.error.line}` : ""} and changed nothing: {trial.error.message}{" "}
          {trial.error.line !== undefined && (
            <button className="link" onClick={() => goTo(trial.error!.line!)}>
              Show line {trial.error.line}
            </button>
          )}
        </Notice>
      ) : trial.allowed !== undefined ? (
        <Notice kind={trial.allowed ? "success" : "warning"}>
          The answer is {trial.allowed ? "yes" : "no"}.{trial.reason ? ` ${trial.reason}` : ""}
        </Notice>
      ) : (
        <Notice kind="success">It ran without errors.</Notice>
      )}
      {trial.logs.length > 0 && (
        <>
          <h4>Its log</h4>
          <pre className="lua-log">{trial.logs.join("\n")}</pre>
        </>
      )}
      <h4>What it asked for</h4>
      {trial.requests.length === 0 ? (
        <p className="muted small">Nothing.</p>
      ) : (
        <ol className="small">
          {trial.requests.map((r, i) => (
            <li key={i}>
              <strong>{effectWord(r.effect)}</strong>
              {r.targets.length > 0 && ` on ${r.targets.join(", ")}`}
              {Object.keys(r.params).length > 0 && (
                <span className="muted">
                  {" "}
                  (
                  {Object.entries(r.params)
                    .map(([k, v]) => `${k}: ${word(v)}`)
                    .join(", ")}
                  )
                </span>
              )}
            </li>
          ))}
        </ol>
      )}
      {trial.happened.length > 0 && (
        <>
          <h4>What happened</h4>
          <ul className="small">
            {trial.happened.map((t, i) => (
              <li key={i}>{t}</li>
            ))}
          </ul>
        </>
      )}
      {!trial.error && trial.requests.length > 0 && <BoardDiff before={trial.before} after={trial.after} names={names} />}
      <p className="muted small">
        Used {trial.instructions < 1000 ? "fewer than 1,000" : trial.instructions.toLocaleString()} of {trial.instructionLimit.toLocaleString()} instructions a run may take.
      </p>
    </div>
  );
}

function TestPanel({ work, snap, goTo, bindRun }: { work: Work; snap: SetupSnapshot; goTo: (line: number) => void; /** Gives the caller the "run" of this panel. */ bindRun: (run: () => void) => void }) {
  const settings = work.manifest.parameters ?? [];
  const [params, setParams] = useState<Record<string, unknown>>({});
  const [target, setTarget] = useState<TryTarget>("theirCard");
  const [times, setTimes] = useState(1);
  const [seed, setSeed] = useState(1);
  const [trial, setTrial] = useState<ScriptTrial | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const asked = useRef(0);
  const kind = work.manifest.kind ?? "action";
  const run = async () => {
    const n = ++asked.current;
    setBusy(true);
    setError(null);
    try {
      const t = await rulesApi.tryEffect(work.manifest, work.code, {
        params: Object.fromEntries(settings.map((s) => [s.key, params[s.key] ?? emptyFor(s)])),
        target: kind === "action" ? target : "none",
        seed,
        times,
      });
      if (n === asked.current) setTrial(t);
    } catch (e) {
      if (n === asked.current) {
        setTrial(null);
        setError(errorMessage(e));
      }
    } finally {
      if (n === asked.current) {
        setBusy(false);
        // Another roll of the dice next time.
        setSeed((s) => s + 1);
      }
    }
  };
  bindRun(() => void run());
  return (
    <section className="panel" aria-label="Test run">
      <div className="panel-head">
        <h2>Test run</h2>
        <button className="primary" disabled={busy} onClick={() => void run()}>
          {busy ? "Running…" : "Run it"}
        </button>
      </div>
      <p className="muted small">Runs the code as it is now, saved or not, on a pretend board with some of your cards. No match or card is changed.</p>
      <div className="row wrap">
        {kind === "action" && <Pick label="Use it on" value={target} options={TRY_TARGETS} onChange={(v) => setTarget(v as TryTarget)} />}
        {settings.map((s) => (
          <SettingValue key={`${s.key}:${s.type}`} setting={s} label={s.label || s.key} value={params[s.key] ?? emptyFor(s)} onChange={(v) => setParams((p) => ({ ...p, [s.key]: v }))} />
        ))}
        <Num label="Times in a row" value={times} min={1} max={10} onChange={setTimes} />
      </div>
      {error && <Notice kind="error">{error}</Notice>}
      {trial && <TrialResult trial={trial} snap={snap} goTo={goTo} />}
    </section>
  );
}

export function LuaEditor({ projectId, start, snap, taken, onClose, onSaved }: { projectId: string; start: Work; snap: SetupSnapshot; /** Ids in use. */ taken: string[]; onClose: () => void; onSaved: () => void }) {
  const [work, setWork] = useState(start);
  const [problems, setProblems] = useState<ScriptProblem[]>(start.draft?.problems ?? []);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [broken, setBroken] = useState<string | null>(null);
  const [taking, setTaking] = useState(false);
  const [mine, setMine] = useState(false);
  const code = useRef<CodeEditorHandle>(null);
  const run = useRef<() => void>(() => undefined);
  const dirty = changed(work);
  const draft = work.draft;
  const locked = !!draft && !draft.mine && !mine;

  const edit = (w: Work) => {
    setWork(w);
    setMessage(null);
  };
  useEffect(() => keepWork(projectId, dirty ? work : null), [projectId, work, dirty]);
  useEffect(() => {
    if (!dirty) return;
    const warn = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);

  // Checked as you type, a moment after you stop.
  const { manifest, code: text } = work;
  useEffect(() => {
    let live = true;
    const t = setTimeout(() => {
      rulesApi.checkEffect(manifest, text).then(
        (p) => live && setProblems(p),
        (e) => live && setProblems([{ message: errorMessage(e) }]),
      );
    }, 400);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [manifest, text]);

  const save = async (unfinished = false) => {
    setBusy(true);
    setError(null);
    setBroken(null);
    const ask: Partial<SaveEffect> = draft ? { folder: draft.folder, stamp: draft.stamp, takeOver: !draft.mine && mine } : { inProject: work.inProject };
    try {
      // The latest check may still be on its way.
      const now = await rulesApi.checkEffect(work.manifest, work.code);
      setProblems(now);
      if (now.length && !unfinished) {
        setBroken(now.map((p) => (p.line ? `Line ${p.line}: ${p.message}` : p.message)).join("\n"));
        return;
      }
      const saved = await rulesApi.saveEffect({ ...ask, manifest: work.manifest, code: work.code, unfinished });
      if (!draft) {
        try {
          localStorage.setItem(AUTHOR_KEY, work.manifest.id.split(".")[0]);
        } catch {
          // Only a convenience.
        }
      }
      // Typing may have gone on while it was saved: only the base changes.
      setWork((w) => ({ ...w, draft: saved, ...(w.code === work.code && w.manifest === work.manifest ? { manifest: saved.manifest, code: saved.code } : {}) }));
      setMine(false);
      setMessage(unfinished ? "Saved. It cannot be used until its problems are fixed." : "Saved. Cards can use it now; pick it in an ability like any other effect.");
      reloadEffectLibrary();
      onSaved();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = () => {
    edit(startWork(work.manifest, work.code, taken, `${work.manifest.name} copy`));
    setMine(false);
    setMessage("This is a copy with its own id. The original stays as it is.");
  };

  const bring = async (id: string) => {
    if (!draft || !id) return;
    try {
      const [m, c] = await rulesApi.readEarlierEffect(draft.folder, id);
      // The id and code file stay those of the effect.
      edit({ ...work, manifest: { ...m, id: work.manifest.id, entry: work.manifest.entry }, code: c });
      setMessage("The earlier version is in the editor. Nothing is saved until you press Save.");
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const goTo = useCallback((line: number) => code.current?.goTo(line), []);
  const close = () => {
    keepWork(projectId, null);
    onClose();
  };

  return (
    <div className="lua-editor">
      <PageHeader
        title={work.manifest.name || "Lua effect"}
        subtitle={draft ? `${draft.place === "project" ? "In this project" : draft.place === "custom" ? "On this computer" : "Comes with Homebrew"} · ${work.manifest.id}` : "New Lua effect, not saved yet"}
        actions={
          <>
            {dirty && draft && <span className="muted small">Unsaved changes</span>}
            <button onClick={() => (dirty ? setLeaving(true) : close())}>Back to effects</button>
            {draft && (
              <button disabled={busy} onClick={copy}>
                Make a copy
              </button>
            )}
            <button className="primary" disabled={busy || locked || (!dirty && !mine)} onClick={() => void save()}>
              Save
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && (
        <Notice kind="success" onDismiss={() => setMessage(null)}>
          {message}
        </Notice>
      )}
      {locked && (
        <Notice kind="info">
          This effect was not written here, so it opens for reading and trying.{" "}
          <button className="link" onClick={copy}>
            Make a copy to change
          </button>
          {draft.place !== "official" && (
            <>
              {" "}
              or{" "}
              <button className="link" onClick={() => setTaking(true)}>
                change the original
              </button>
            </>
          )}
        </Notice>
      )}

      <div className="lua-columns">
        <div className="lua-main">
          <section className="panel" aria-label="Code">
            <div className="panel-head">
              <h2>Code</h2>
              {draft && draft.earlier.length > 0 && (
                <Pick
                  label="Earlier versions"
                  value=""
                  empty="Bring back…"
                  options={draft.earlier.map((v) => ({ value: v.id, label: `${v.version}, replaced ${v.savedAt ? formatDate(v.savedAt) : v.id}` }))}
                  disabled={locked}
                  onChange={(id) => void bring(id)}
                />
              )}
            </div>
            <CodeEditor ref={code} label="Lua code" value={work.code} readOnly={locked} badLines={problems.flatMap((p) => (p.line ? [p.line] : []))} onChange={(c) => edit({ ...work, code: c })} onRun={() => run.current()} />
            {problems.length > 0 ? (
              <ul className="lua-problems" aria-label="Problems">
                {problems.map((p, i) => (
                  <li key={i}>
                    {p.line !== undefined && (
                      <button className="link" onClick={() => goTo(p.line!)}>
                        Line {p.line}
                      </button>
                    )}{" "}
                    {p.message}
                  </li>
                ))}
              </ul>
            ) : (
              <p className="muted small">No problems found. Ctrl+Enter runs the test. Tab indents; press Escape first to move on with Tab.</p>
            )}
          </section>
          <TestPanel work={work} snap={snap} goTo={goTo} bindRun={(f) => (run.current = f)} />
        </div>
        <div className="lua-side">
          <section className="panel" aria-label="Details">
            <h2>Details</h2>
            <DetailsForm work={work} disabled={locked} onChange={edit} />
          </section>
          <section className="panel" aria-label="What code can use">
            <h2>What code can use</h2>
            <p className="muted small">Click one to put it in the code. Zones, fields and resources go by their ids, below.</p>
            {LUA_REFERENCE.map((g) => (
              <details key={g.title}>
                <summary>{g.title}</summary>
                <ul className="lua-reference">
                  {g.entries.map((e) => (
                    <li key={e.code}>
                      <button className="link mono" disabled={locked} onClick={() => code.current?.insert(e.code)}>
                        {e.code}
                      </button>
                      <small className="muted">{e.does}</small>
                    </li>
                  ))}
                </ul>
              </details>
            ))}
            <ProjectIds snap={snap} disabled={locked} insert={(id) => code.current?.insert(`"${id}"`)} />
          </section>
        </div>
      </div>

      {leaving && (
        <ConfirmDialog
          title="Leave without saving?"
          message={<p>{draft ? "Your changes since the last save are lost." : "This effect was never saved, so it is lost."}</p>}
          confirmLabel="Leave without saving"
          danger
          onConfirm={close}
          onCancel={() => setLeaving(false)}
        />
      )}
      {broken !== null && (
        <ConfirmDialog
          title="Save it although it does not work yet?"
          message={
            <>
              <p className="pre-wrap">{broken}</p>
              <p>{draft ? "Cards that use this effect skip it until it works again. " : ""}You can also keep writing first: your work stays here while you look at other screens.</p>
            </>
          }
          confirmLabel="Save anyway"
          onConfirm={() => void save(true)}
          onCancel={() => setBroken(null)}
        />
      )}
      {taking && (
        <ConfirmDialog
          title="Change the original?"
          message={<p>Every card in every project on this computer that uses {work.manifest.name} will use your version. Homebrew keeps the version that is there now. If someone else wrote it, a copy is the safer choice.</p>}
          confirmLabel="Change the original"
          onConfirm={() => {
            setMine(true);
            setTaking(false);
          }}
          onCancel={() => setTaking(false)}
        />
      )}
    </div>
  );
}

function ProjectIds({ snap, insert, disabled }: { snap: SetupSnapshot; insert: (id: string) => void; disabled?: boolean }) {
  const groups: { title: string; list: { id: string; name: string }[] }[] = [
    { title: "Zones", list: snap.rules.zones },
    { title: "Card fields", list: Object.entries(fieldNames(snap)).map(([id, name]) => ({ id, name })) },
    { title: "Resources", list: snap.resources },
    { title: "Elements", list: snap.elements },
    { title: "Keywords", list: snap.keywords },
    { title: "Phases", list: snap.rules.phases },
  ];
  return (
    <details>
      <summary>Names in this project</summary>
      {groups
        .filter((g) => g.list.length)
        .map((g) => (
          <div key={g.title}>
            <h4>{g.title}</h4>
            <div className="lua-ids">
              {g.list.map((x) => (
                <button key={x.id} title={x.id} disabled={disabled} onClick={() => insert(x.id)}>
                  {x.name}
                </button>
              ))}
            </div>
          </div>
        ))}
    </details>
  );
}
