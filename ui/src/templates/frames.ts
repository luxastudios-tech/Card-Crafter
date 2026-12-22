// Saved frames: matching a frame's layers to the fields of another card type.
import type { FrameField } from "../api/looks";
import type { CardTypeData, Component, Paint, SetupItem, SetupSnapshot, TemplateData } from "../api/types";
import { fieldOptions } from "./model";

/** The card fields a template shows, saved with a frame so its layers can be matched later. */
export function frameFields(snap: SetupSnapshot, templateId: string | null): FrameField[] {
  return fieldOptions(snap, templateId)
    .filter((f) => f.kind !== "name" && f.kind !== "type" && f.kind !== "artist")
    .map((f) => ({ id: f.id, label: f.label, kind: f.kind }));
}

/**
 * Which field of `ty` stands in for each field of the frame: the same key
 * and kind, else the same label and kind, else the next unused field of
 * that kind.
 */
export function matchFields(fields: FrameField[], ty: SetupItem<CardTypeData>): Map<string, string> {
  const out = new Map<string, string>();
  const used = new Set<string>();
  const pass = (pick: (f: FrameField) => string | undefined) => {
    for (const f of fields) {
      if (out.has(f.id)) continue;
      const hit = pick(f);
      if (hit) {
        out.set(f.id, hit);
        used.add(hit);
      }
    }
  };
  const find = (f: FrameField, test: (id: string, label: string) => boolean) => ty.data.fields.find((x) => x.kind === f.kind && !used.has(x.id) && test(x.id, x.label))?.id;
  pass((f) => find(f, (id) => id === f.id));
  pass((f) => find(f, (_id, label) => label.toLowerCase() === f.label.toLowerCase()));
  pass((f) => find(f, () => true));
  return out;
}

/**
 * The frame's layout for cards of type `ty`. Layers whose field has no
 * match are hidden, not removed; `unmatched` names them.
 */
export function fitFrame(data: TemplateData, fields: FrameField[], ty: SetupItem<CardTypeData>): { data: TemplateData; unmatched: string[] } {
  const known = new Set(fields.map((f) => f.id));
  const map = matchFields(fields, ty);
  const own = new Set(ty.data.fields.map((f) => f.id));
  /** The new key, or null when the card type has nothing for it. */
  const to = (id: string): string | null => map.get(id) ?? (!known.has(id) || own.has(id) ? id : null);
  const paint = <P extends Paint | null | undefined>(p: P): P => (p && "field" in p && p.field ? { ...p, field: to(p.field) ?? undefined } : p) as P;
  const text = (s: string) => s.replace(/\{([a-z][a-z0-9_]*)\}/g, (all, key: string) => (known.has(key) ? `{${to(key) ?? key}}` : all));
  const unmatched: string[] = [];
  const components = data.components.map((c): Component => {
    const out: Component = {
      ...c,
      text: text(c.text),
      fill: paint(c.fill),
      stroke: paint(c.stroke),
      gradient: c.gradient && { ...c.gradient, stops: c.gradient.stops.map((p) => paint(p)), ...(c.gradient.to ? { to: paint(c.gradient.to) } : {}) },
      font: { ...c.font, color: paint(c.font.color) },
      showWhen: c.showWhen.flatMap((r) => {
        const field = to(r.field);
        return field ? [{ ...r, field }] : [];
      }),
    };
    if (c.symbols?.empty) out.symbols = { ...c.symbols, empty: paint(c.symbols.empty) };
    let lost = false;
    if (c.field) {
      out.field = to(c.field);
      lost = out.field === null;
    }
    if (c.imageField) {
      out.imageField = to(c.imageField);
      lost ||= out.imageField === null && !c.imageAssetId;
    }
    if (lost && !c.hidden) {
      out.hidden = true;
      unmatched.push(c.name || c.id);
    }
    return out;
  });
  return { data: { ...data, background: paint(data.background), components }, unmatched };
}
