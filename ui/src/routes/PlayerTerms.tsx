// The terms a creator writes for players. They travel in the published game,
// and Homebrew Player asks for agreement before the game opens.
import { useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { PlayerTermsView } from "../api/types";
import { ConfirmDialog, Notice, PageHeader, Section } from "../components/ui";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";
import { TermsText } from "../terms/Consent";

const MAX = 60_000;

export function PlayerTerms() {
  const { project } = useApp();
  const [saved, setSaved] = useState<PlayerTermsView | null>(null);
  const [text, setText] = useState("");
  const [fill, setFill] = useState({ game: "", name: "", contact: "", law: "" });
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [replace, setReplace] = useState(false);
  const [busy, setBusy] = useState(false);
  const fail = (e: unknown) => setStatus({ kind: "error", text: errorMessage(e) });

  useEffect(() => {
    if (!project) return;
    void Promise.all([api.playerTerms(), api.publishDefaults()]).then(([t, p]) => {
      setSaved(t);
      setText(t.text);
      setFill({ game: p.defaults.request.name, name: p.key?.name ?? "", contact: "", law: "" });
    }, fail);
  }, [project]);
  const dirty = !!saved && text.trim() !== saved.text;
  useUnsaved(dirty);

  if (!project) return <Navigate to="/projects" replace />;
  if (!saved) return status ? <Notice kind="error">{status.text}</Notice> : <p className="muted">Loading…</p>;
  const off = busy || project.readOnly;

  async function save() {
    setBusy(true);
    setStatus(null);
    try {
      const t = await api.savePlayerTerms(text);
      setSaved(t);
      setText(t.text);
      setStatus({ kind: "success", text: "Saved. Players see these terms from the next version you publish." });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  }
  const sample = () => {
    setReplace(false);
    setStatus(null);
    api.samplePlayerTerms(fill).then(setText, fail);
  };
  const field = (key: keyof typeof fill, label: string, placeholder: string) => (
    <label>
      {label}
      <input value={fill[key]} placeholder={placeholder} disabled={off} maxLength={200} onChange={(e) => setFill({ ...fill, [key]: e.target.value })} />
    </label>
  );

  return (
    <>
      <PageHeader
        title="Player terms"
        subtitle="Your own terms of use for this game. Players have to accept them before they can play."
        actions={
          <button type="button" className="primary" disabled={off || !dirty} onClick={() => void save()}>
            Save
          </button>
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      {!dirty && saved.problem && <Notice kind="warning">You can&apos;t publish yet: {saved.problem}.</Notice>}

      <Section title="Start from a sample">
        <div className="stack" role="group" aria-label="Sample terms">
          <p>The game is yours, so the agreement with players is between you and them. Fill this in and Homebrew writes a first version that you can change below.</p>
          <div className="grid-2">
            {field("name", "Your name or company", "Moonlit Games")}
            {field("contact", "How players reach you", "help@example.com")}
            {field("law", "Your state or country", "Kansas, United States")}
            {field("game", "Name of the game", "")}
          </div>
          <div>
            <button type="button" disabled={off} onClick={() => (text.trim() ? setReplace(true) : sample())}>
              Write the sample
            </button>
          </div>
          <p className="small muted">The sample is a starting point, not legal advice. If you sell anything, have a lawyer read your terms.</p>
        </div>
      </Section>

      <div className="grid-2">
        <Section title="Your terms">
          <textarea aria-label="Your terms" className="terms-edit" rows={24} maxLength={MAX} value={text} disabled={off} onChange={(e) => setText(e.target.value)} />
          <p className="small muted">Leave an empty line between paragraphs. A line such as &quot;1. Who can agree&quot; becomes a heading, and lines that begin with &quot;- &quot; become a list.</p>
        </Section>
        <Section title="As players see it">
          {text.trim() ? <TermsText view={{ title: "Preview", text, publisherKey: "" }} /> : <p className="muted">Nothing written yet.</p>}
          <p className="small muted">
            Players are asked again when you change the text. Terms go out with each version you <Link to="/publish">publish</Link>.
          </p>
        </Section>
      </div>
      {replace && <ConfirmDialog title="Replace your terms" message="The sample replaces the text you have now." confirmLabel="Replace" onCancel={() => setReplace(false)} onConfirm={sample} />}
    </>
  );
}
