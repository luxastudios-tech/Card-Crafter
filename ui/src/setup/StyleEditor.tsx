// Game setup, Style: the game's colors and fonts, named once. Templates, the
// table and the front end pick them by name and follow every change.
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Asset, NamedFont, SetupSnapshot, StylePalette } from "../api/types";
import { Notice } from "../components/ui";
import { ensureFonts } from "../render/fonts";
import { linkMatching, PLAIN, plainColors, refreshLinks, styleKey, styleUses } from "../render/gameStyle";
import { fontFamily } from "../render/resolve";
import { ColorInput } from "./controls";

const uses = (n: number) => (n ? `Used in ${n} place${n === 1 ? "" : "s"}` : "Not used yet");

export function StyleEditor({ snap, assets, onSaved, disabled }: { snap: SetupSnapshot; assets: Asset[]; onSaved: () => Promise<void>; disabled?: boolean }) {
  const saved = snap.rules.style;
  const [colors, setColors] = useState(saved?.colors ?? []);
  const [fonts, setFonts] = useState(saved?.fonts ?? []);
  const [link, setLink] = useState(true);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const files = assets.filter((a) => a.mime.startsWith("font/"));
  const look = useMemo(() => [snap.templates.map((t) => t.data), snap.rules.table, snap.rules.frontEnd], [snap]);
  const used = useMemo(() => styleUses(look), [look]);
  const style: StylePalette = { ...(colors.length ? { colors } : {}), ...(fonts.length ? { fonts } : {}) };
  const dirty = JSON.stringify(style) !== JSON.stringify({ ...(saved?.colors?.length ? { colors: saved.colors } : {}), ...(saved?.fonts?.length ? { fonts: saved.fonts } : {}) });
  const bad = colors.find((c) => !PLAIN.test(c.color) || !c.name.trim())?.name ?? fonts.find((f) => !f.name.trim())?.name;
  const common = useMemo(() => plainColors(look).filter((c) => !colors.some((x) => x.color.toLowerCase() === c.color)).slice(0, 12), [look, colors]);
  const matching = linkMatching([snap.rules.table, snap.rules.frontEnd], style).count;

  useEffect(() => {
    ensureFonts(fonts.flatMap((f) => (f.assetId ? [f.assetId] : [])));
  }, [fonts]);

  const addColor = (color: string, name = `Color ${colors.length + 1}`) => setColors([...colors, { id: styleKey(name, [...colors, ...(saved?.colors ?? [])].map((c) => c.id)), name, color }]);
  const setColor = (id: string, p: { name?: string; color?: string }) => setColors(colors.map((c) => (c.id === id ? { ...c, ...p } : c)));
  const setFont = (id: string, p: Partial<NamedFont>) => setFonts(fonts.map((f) => (f.id === id ? { ...f, ...p } : f)));

  async function save() {
    setStatus(null);
    try {
      const fresh = (await api.getSetup()).rules;
      let table = refreshLinks(refreshLinks(fresh.table, saved), style);
      let frontEnd = refreshLinks(refreshLinks(fresh.frontEnd, saved), style);
      if (link) [table, frontEnd] = linkMatching([table, frontEnd] as const, style).out as [typeof table, typeof frontEnd];
      const rules = { ...fresh, style };
      if (table) rules.table = table;
      if (frontEnd) rules.frontEnd = frontEnd;
      await api.saveRules(rules);
      await onSaved();
      setStatus({ kind: "success", text: "Style saved. Everything that uses it has changed." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    }
  }

  return (
    <section className="panel stack" role="tabpanel" aria-label="Style">
      <h2>Style</h2>
      <p className="muted">
        Name your game&apos;s colors and fonts once. The template designer, the table designer and the front end offer them next to every color and font, and whatever uses one changes with it.
      </p>
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      <h3>Colors</h3>
      {colors.length > 0 && (
        <ul className="style-list" aria-label="Style colors">
          {colors.map((c) => (
            <li key={c.id} className="row wrap">
              <input aria-label={`Name of ${c.name}`} value={c.name} maxLength={60} disabled={disabled} onChange={(e) => setColor(c.id, { name: e.target.value })} />
              <ColorInput label="" name={c.name} value={c.color} disabled={disabled} onChange={(color) => setColor(c.id, { color })} />
              <span className="muted small grow">{uses(used.get(`color ${c.id}`) ?? 0)}</span>
              <button type="button" className="link danger-text" aria-label={`Remove ${c.name}`} disabled={disabled} onClick={() => setColors(colors.filter((x) => x.id !== c.id))}>
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="row wrap">
        <button type="button" disabled={disabled || colors.length >= 60} onClick={() => addColor("#6d4aff")}>
          Add a color
        </button>
      </div>
      {common.length > 0 && (
        <div className="stack tight">
          <span className="small">Colors your game uses most. Click one to name it:</span>
          <div className="row wrap" role="group" aria-label="Colors in use">
            {common.map((c) => (
              <button key={c.color} type="button" className="style-chip" disabled={disabled} title={`${c.color}, in ${c.uses} place${c.uses === 1 ? "" : "s"}`} aria-label={`Name ${c.color}`} style={{ background: c.color }} onClick={() => addColor(c.color)} />
            ))}
          </div>
        </div>
      )}
      <h3>Fonts</h3>
      {fonts.length > 0 && (
        <ul className="style-list" aria-label="Style fonts">
          {fonts.map((f) => (
            <li key={f.id} className="row wrap">
              <input aria-label={`Name of ${f.name}`} value={f.name} maxLength={60} disabled={disabled} onChange={(e) => setFont(f.id, { name: e.target.value })} />
              <select
                aria-label={`Font of ${f.name}`}
                value={f.assetId ?? `builtin:${f.family}`}
                disabled={disabled}
                onChange={(e) => setFont(f.id, e.target.value.startsWith("builtin:") ? { assetId: undefined, family: e.target.value.slice(8) as "sans" } : { assetId: e.target.value })}
              >
                <option value="builtin:sans">Sans serif</option>
                <option value="builtin:serif">Serif</option>
                <option value="builtin:mono">Monospace</option>
                {files.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.originalFilename}
                  </option>
                ))}
              </select>
              <span style={{ fontFamily: fontFamily({ assetId: f.assetId ?? null, family: f.family }) }}>Aa Bb 123</span>
              <span className="muted small grow">{uses(used.get(`font ${f.id}`) ?? 0)}</span>
              <button type="button" className="link danger-text" aria-label={`Remove ${f.name}`} disabled={disabled} onClick={() => setFonts(fonts.filter((x) => x.id !== f.id))}>
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="row wrap">
        <button
          type="button"
          disabled={disabled || fonts.length >= 20}
          onClick={() => {
            const name = fonts.length ? `Font ${fonts.length + 1}` : "Titles";
            setFonts([...fonts, { id: styleKey(name, [...fonts, ...(saved?.fonts ?? [])].map((f) => f.id)), name, family: "serif" }]);
          }}
        >
          Add a font
        </button>
        {files.length === 0 && <small className="muted">Add font files (TTF, OTF, WOFF) under Assets to use your own.</small>}
      </div>
      {matching > 0 && (
        <label className="check">
          <input type="checkbox" checked={link} disabled={disabled} onChange={(e) => setLink(e.target.checked)} />
          Also connect the {matching} color{matching === 1 ? "" : "s"} of the table and front end that already match. (In a template, use &quot;Connect matching colors&quot; with no layer selected.)
        </label>
      )}
      <small className="muted">Removing a color leaves it, as a plain color, wherever it was used.</small>
      {bad !== undefined && <Notice kind="warning">{bad.trim() ? `The color of ${bad} must look like #rrggbb.` : "Every color and font needs a name."}</Notice>}
      <div className="row">
        <button className="primary" disabled={disabled || bad !== undefined || (!dirty && !(link && matching > 0))} onClick={() => void save()}>
          Save style
        </button>
        <button disabled={disabled || !dirty} onClick={() => (setColors(saved?.colors ?? []), setFonts(saved?.fonts ?? []))}>
          Discard changes
        </button>
      </div>
    </section>
  );
}
