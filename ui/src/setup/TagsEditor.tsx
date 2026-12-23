// Game setup, Tags: every tag the cards use, each with an optional color and
// note. Tags stay free words on cards; this only keeps settings for them in
// the game rules (rules.tags), so a template's "Tag color" can follow them.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, GameRules, SetupSnapshot, TagInfo } from "../api/types";
import { Notice } from "../components/ui";
import { ColorInput } from "./controls";
import { tagsInUse, withTagInfo } from "./tags";
import { useUnsaved } from "../studio/unsaved";

const HEX = /^#[0-9a-f]{6}$/i;
const DEFAULT_COLOR = "#c9a227";

export function TagsEditor({ snap, onSaved, disabled }: { snap: SetupSnapshot; onSaved: () => Promise<void>; disabled?: boolean }) {
  const [cards, setCards] = useState<Card[] | null>(null);
  const [tags, setTags] = useState<TagInfo[]>(snap.rules.tags ?? []);
  const [newTag, setNewTag] = useState("");
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);

  useEffect(() => {
    let live = true;
    api
      .listCards({})
      .then((c) => live && setCards(c))
      .catch((e) => live && setStatus({ kind: "error", text: errorMessage(e) }));
    return () => {
      live = false;
    };
  }, []);

  const draftRules: GameRules = { ...snap.rules, tags };
  const rows = useMemo(() => tagsInUse(cards ?? [], { cardTypes: snap.cardTypes, rules: { ...snap.rules, tags } }), [cards, snap, tags]);
  const shown = rows.filter((r) => r.name.toLowerCase().includes(filter.trim().toLowerCase()));
  const dirty = JSON.stringify(tags) !== JSON.stringify(snap.rules.tags ?? []);
  useUnsaved(dirty);
  const badColor = tags.find((t) => t.color !== undefined && !HEX.test(t.color));
  const hasTagFields = snap.cardTypes.some((t) => t.data.fields.some((f) => f.kind === "tags"));

  const change = (name: string, patch: Partial<TagInfo>) => setTags((list) => withTagInfo(list, name, patch));

  function addTag() {
    const name = newTag.trim();
    if (!name) return;
    if (!rows.some((r) => r.name.toLowerCase() === name.toLowerCase())) change(name, { color: DEFAULT_COLOR });
    setNewTag("");
    setFilter("");
  }

  async function save() {
    setStatus(null);
    try {
      await api.saveRules(draftRules);
      await onSaved();
      setStatus({ kind: "success", text: "Tags saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    }
  }

  return (
    <section className="panel stack" role="tabpanel" aria-label="Tags">
      <h2>Tags</h2>
      <p className="muted">
        Every tag your cards use, from their tag fields. A tag can have a color: pick <strong>Tag color</strong> for a color in the template designer and cards take the color of
        their first tag that has one (Treasure gold, Fish blue). Colors are optional; a tag with none (Raccoon) still works in effects, conditions and deck rules, such as a
        secondary deck that may only hold Raccoon cards (Rules, Deck building).
      </p>
      {!hasTagFields && <Notice kind="info">No card type has a Tags field yet. Add one to a card type to tag cards.</Notice>}
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      <div className="row wrap">
        <label>
          Find a tag
          <input value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="Search" />
        </label>
        <label>
          Set up a tag no card has yet
          <span className="row">
            <input value={newTag} maxLength={40} disabled={disabled} placeholder="e.g. Treasure" onChange={(e) => setNewTag(e.target.value)} onKeyDown={(e) => e.key === "Enter" && addTag()} />
            <button type="button" disabled={disabled || !newTag.trim()} onClick={addTag}>
              Add tag
            </button>
          </span>
        </label>
      </div>
      {cards === null && <p className="muted">Loading tags…</p>}
      {cards !== null && rows.length === 0 && <p className="muted">No card has a tag yet.</p>}
      {shown.length > 0 && (
        <table className="table compact" aria-label="Tags list">
          <thead>
            <tr>
              <th>Tag</th>
              <th>Cards</th>
              <th>Color</th>
              <th>Note</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {shown.map((r) => {
              const color = r.info?.color;
              const hasColor = color !== undefined;
              return (
                <tr key={r.name.toLowerCase()}>
                  <td>
                    <span className="tag-chip" style={color && HEX.test(color) ? { borderColor: color, background: `${color}33` } : undefined}>
                      {r.name}
                    </span>
                  </td>
                  <td>{r.cards}</td>
                  <td>
                    <div className="row">
                      <label className="check">
                        <input type="checkbox" aria-label={`${r.name} has a color`} checked={hasColor} disabled={disabled} onChange={(e) => change(r.name, { color: e.target.checked ? DEFAULT_COLOR : undefined })} />
                        {hasColor ? "" : "None"}
                      </label>
                      {hasColor && <ColorInput label={`${r.name} color`} value={color} disabled={disabled} onChange={(c) => change(r.name, { color: c })} />}
                    </div>
                  </td>
                  <td>
                    <input
                      aria-label={`${r.name} note`}
                      value={r.info?.description ?? ""}
                      maxLength={500}
                      disabled={disabled}
                      placeholder="What this tag is for (optional)"
                      onChange={(e) => change(r.name, { description: e.target.value })}
                    />
                  </td>
                  <td>
                    {r.info && (
                      <button type="button" className="link" disabled={disabled} onClick={() => setTags((list) => withTagInfo(list, r.name, { color: undefined, description: undefined }))}>
                        Clear
                      </button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {badColor && <Notice kind="warning">The color of {badColor.name} must look like #rrggbb.</Notice>}
      <div className="row">
        <button className="primary" disabled={disabled || !dirty || !!badColor} onClick={() => void save()}>
          Save tags
        </button>
        <button disabled={disabled || !dirty} onClick={() => setTags(snap.rules.tags ?? [])}>
          Discard changes
        </button>
      </div>
    </section>
  );
}

/** A datalist of every tag the cards use (and tags with settings), for tag inputs to suggest from. */
export function KnownTagsList({ id, snap }: { id: string; snap: SetupSnapshot }) {
  const [cards, setCards] = useState<Card[]>([]);
  useEffect(() => {
    let live = true;
    api
      .listCards({})
      .then((c) => live && setCards(c))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);
  const names = useMemo(() => tagsInUse(cards, snap).map((t) => t.name), [cards, snap]);
  return (
    <datalist id={id}>
      {names.map((n) => (
        <option key={n} value={n} />
      ))}
    </datalist>
  );
}
