// Shared abilities: one ability, kept in the game rules, used by many cards.
// Each user holds a copy with `link`; the core keeps the copies equal.
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Ability, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Modal, Notice, Section } from "../components/ui";
import { AbilityForm, newAbility, newId } from "./AbilityEditor";
import { useCardOptions } from "./controls";
import { describeAbility, type DescribeContext } from "./describe";
import { useEffectLibrary } from "./library";
import { rulesApi, type SharedUse } from "./rulesApi";

const listeners = new Set<() => void>();
/** Tells every open list of shared abilities to read it again. */
export function sharedAbilitiesChanged() {
  for (const l of [...listeners]) l();
}

/** The project's shared abilities: the snapshot's, or newer ones when they changed since. */
export function useSharedAbilities(snap: SetupSnapshot): Ability[] {
  const [newer, setNewer] = useState<{ of: SetupSnapshot; list: Ability[] } | null>(null);
  const latest = useRef(snap);
  latest.current = snap;
  useEffect(() => {
    let live = true;
    const read = () => {
      const of = latest.current;
      api.getSetup().then(
        (s) => live && setNewer({ of, list: s.rules.sharedAbilities ?? [] }),
        () => undefined,
      );
    };
    listeners.add(read);
    return () => {
      live = false;
      listeners.delete(read);
    };
  }, []);
  return newer && newer.of === snap ? newer.list : (snap.rules.sharedAbilities ?? []);
}

/** A card's own copy of a shared ability. */
export const linkedCopy = (shared: Ability, id: string): Ability => ({ ...structuredClone(shared), id, link: shared.id });

export function unlinked(a: Ability): Ability {
  const { link: _, ...own } = a;
  return own;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
function usersText(uses: SharedUse[]): string {
  const of = (k: SharedUse["kind"]) => uses.filter((u) => u.kind === k).length;
  const parts = [of("card") && plural(of("card"), "card"), of("cardType") && plural(of("cardType"), "card type"), of("keyword") && plural(of("keyword"), "keyword")].filter(Boolean);
  return parts.length ? `Used by ${parts.join(", ")}` : "Not used yet";
}

/** Create or edit a shared ability. Saving changes everything that uses it. */
export function SharedAbilityDialog({ start, snap, isNew, onSaved, onClose }: { start: Ability; snap: SetupSnapshot; isNew?: boolean; onSaved: (a: Ability, changed: number) => void; onClose: () => void }) {
  const [draft, setDraft] = useState(start);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [uses, setUses] = useState<SharedUse[] | null>(null);
  const lib = useEffectLibrary();
  const cards = useCardOptions();
  const ctx: DescribeContext = useMemo(() => ({ snap, library: lib.effects, cardNames: Object.fromEntries(cards.map((c) => [c.value, c.label])) }), [snap, lib.effects, cards]);
  useEffect(() => {
    if (isNew) return;
    rulesApi.sharedAbilityUses().then(
      (u) => setUses(u[start.id] ?? []),
      () => undefined,
    );
  }, [isNew, start.id]);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await rulesApi.saveSharedAbility(draft);
      sharedAbilitiesChanged();
      onSaved({ ...draft, name: draft.name?.trim() }, r.changed.length);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <Modal title={isNew ? "Share an ability" : "Edit shared ability"} onClose={onClose}>
      <div className="stack shared-ability-form">
        <p className="muted small">{isNew ? "Cards that use it always have the same ability. Change it here once and every one of them changes." : `Saving changes it everywhere. ${uses ? `${usersText(uses)}.` : ""}`}</p>
        {error && <Notice kind="error">{error}</Notice>}
        <AbilityForm value={draft} snap={snap} ctx={ctx} disabled={busy} onChange={setDraft} />
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="button" className="primary" disabled={busy || !draft.name?.trim() || !draft.steps.length} onClick={() => void save()}>
            {isNew ? "Share" : "Save everywhere"}
          </button>
        </div>
        {!draft.name?.trim() && <p className="muted small">A shared ability needs a name.</p>}
      </div>
    </Modal>
  );
}

/** Pick a shared ability to use on this card. */
export function UseSharedAbility({ list, ctx, onUse, onCancel }: { list: Ability[]; ctx: DescribeContext; onUse: (a: Ability) => void; onCancel: () => void }) {
  return (
    <fieldset className="ability-block stack" aria-label="Use a shared ability">
      <legend>Use a shared ability</legend>
      {list.length === 0 && <p className="muted small">None yet. Build an ability, then press Share… to use it on many cards.</p>}
      <ul className="plain-list">
        {list.map((a) => (
          <li key={a.id} className="row wrap">
            <button type="button" onClick={() => onUse(a)}>
              {a.name}
            </button>
            <span className="small muted">{a.text || describeAbility(a, ctx)}</span>
          </li>
        ))}
      </ul>
      <div>
        <button type="button" className="link" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </fieldset>
  );
}

/** The body of a shared ability on a card: read it, edit it everywhere, or make it this card's own. */
export function LinkedAbility({ value, shared, snap, ctx, disabled, onChange }: { value: Ability; shared: Ability; snap: SetupSnapshot; ctx: DescribeContext; disabled?: boolean; onChange: (a: Ability) => void }) {
  const [editing, setEditing] = useState(false);
  return (
    <div className="stack">
      <p className="small ability-summary">{shared.text || describeAbility(shared, ctx)}</p>
      <p className="muted small">This is a shared ability. Editing it changes every card that uses it.</p>
      <div className="row wrap">
        <button type="button" disabled={disabled} onClick={() => setEditing(true)}>
          Edit everywhere…
        </button>
        <button type="button" disabled={disabled} onClick={() => onChange(unlinked(linkedCopy(shared, value.id)))}>
          Make it this card&apos;s own
        </button>
      </div>
      {editing && (
        <SharedAbilityDialog
          start={shared}
          snap={snap}
          onClose={() => setEditing(false)}
          onSaved={(a) => {
            setEditing(false);
            onChange(linkedCopy(a, value.id));
          }}
        />
      )}
    </div>
  );
}

/** The list on the Effects screen: every shared ability, what uses it, and changing or removing it. */
export function SharedAbilitiesSection() {
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [uses, setUses] = useState<Record<string, SharedUse[]>>({});
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [editing, setEditing] = useState<{ ability: Ability; isNew: boolean } | null>(null);
  const [removing, setRemoving] = useState<Ability | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const lib = useEffectLibrary();
  const cards = useCardOptions();
  useEffect(() => {
    let live = true;
    const read = () =>
      Promise.all([api.getSetup(), rulesApi.sharedAbilityUses()]).then(
        ([s, u]) => {
          if (!live) return;
          setSnap(s);
          setUses(u);
        },
        (e) => live && setError(errorMessage(e)),
      );
    void read();
    const l = () => void read();
    listeners.add(l);
    return () => {
      live = false;
      listeners.delete(l);
    };
  }, []);
  const ctx = useMemo(() => (snap ? { snap, library: lib.effects, cardNames: Object.fromEntries(cards.map((c) => [c.value, c.label])) } : null), [snap, lib.effects, cards]);
  const list = snap?.rules.sharedAbilities ?? [];
  const remove = async (a: Ability) => {
    setRemoving(null);
    try {
      const r = await rulesApi.deleteSharedAbility(a.id);
      sharedAbilitiesChanged();
      setMessage(`"${a.name}" is no longer shared.${r.changed.length ? ` ${plural(r.changed.length, "item")} kept a separate copy.` : ""}`);
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  return (
    <Section title={`Shared abilities${list.length ? ` (${list.length})` : ""}`} actions={snap && <button onClick={() => setEditing({ ability: newAbility(), isNew: true })}>New shared ability</button>}>
      <p className="muted small">Build an ability once and use it on many cards. Changing it here changes all of them.</p>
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
      {snap && list.length === 0 && <p className="muted">None yet.</p>}
      <ul className="plain-list" aria-label="Shared abilities">
        {ctx &&
          list.map((a) => {
            const used = uses[a.id] ?? [];
            return (
              <li key={a.id} className="ability-item">
                <div className="row wrap">
                  <strong>{a.name}</strong>
                  {used.length ? (
                    <button type="button" className="link small" aria-expanded={open === a.id} onClick={() => setOpen(open === a.id ? null : a.id)}>
                      {usersText(used)}
                    </button>
                  ) : (
                    <span className="muted small">{usersText(used)}</span>
                  )}
                  <button type="button" onClick={() => setEditing({ ability: a, isNew: false })}>
                    Edit
                  </button>
                  <button type="button" className="link danger-text" onClick={() => setRemoving(a)}>
                    Stop sharing
                  </button>
                </div>
                <p className="small ability-summary">{a.text || describeAbility(a, ctx)}</p>
                {open === a.id && <p className="small muted">{used.map((u) => u.name).join(", ")}</p>}
              </li>
            );
          })}
      </ul>
      {editing && snap && (
        <SharedAbilityDialog
          start={editing.isNew ? { ...editing.ability, id: newId() } : editing.ability}
          snap={snap}
          isNew={editing.isNew}
          onClose={() => setEditing(null)}
          onSaved={(a, changed) => {
            setEditing(null);
            setMessage(`"${a.name}" is saved.${changed ? ` ${plural(changed, "item")} changed with it.` : ""}`);
          }}
        />
      )}
      {removing && (
        <ConfirmDialog
          title="Stop sharing this ability?"
          message={(uses[removing.id] ?? []).length ? "Everything that uses it keeps its own separate copy. Nothing changes in play." : "Nothing uses it, so it will be deleted."}
          confirmLabel="Stop sharing"
          onConfirm={() => void remove(removing)}
          onCancel={() => setRemoving(null)}
        />
      )}
    </Section>
  );
}
