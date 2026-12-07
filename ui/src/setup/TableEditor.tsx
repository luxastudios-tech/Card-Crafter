// Game rules > Table: the game table's look (background, playmat, colors,
// font, card back) and where each zone sits. Stored in `rules.table`; the
// Play screen and (later) the published game draw the table from it.
import type { Asset, BackgroundFit, GameRules, TableArea, TableLayout, TableTheme, ZoneDisplay, ZoneLayout } from "../api/types";
import { assetUrl } from "../api/client";
import { ImageSelect } from "../components/ImageSelect";
import { themeStyle, zoneArea, zoneDisplay } from "../routes/GameTable";
import { ColorInput } from "./controls";

const AREA_LABELS: Record<TableArea, string> = { auto: "By role", main: "Middle", side: "Side column", edge: "Player's edge" };
const DISPLAY_LABELS: Record<ZoneDisplay, string> = { auto: "By role", pile: "Pile", row: "Row", fan: "Fan" };
const FIT_LABELS: Record<BackgroundFit, string> = { cover: "Fill the table", contain: "Show the whole image", tile: "Repeat" };

/** Drop empty values so an untouched table stays out of the rules file. */
export function cleanTable(t: TableLayout): TableLayout | undefined {
  const theme: TableTheme = {};
  for (const [k, v] of Object.entries(t.theme ?? {}) as [keyof TableTheme, string | undefined][]) {
    if (v !== undefined && v !== "" && !(k === "backgroundFit" && v === "cover")) (theme as Record<string, string>)[k] = v;
  }
  const zones: Record<string, ZoneLayout> = {};
  for (const [id, z] of Object.entries(t.zones ?? {})) {
    const area = z.area && z.area !== "auto" ? z.area : undefined;
    const display = z.display && z.display !== "auto" ? z.display : undefined;
    if (area || display) zones[id] = { ...(area ? { area } : {}), ...(display ? { display } : {}) };
  }
  const out: TableLayout = {};
  if (t.cardBackAssetId) out.cardBackAssetId = t.cardBackAssetId;
  if (Object.keys(zones).length) out.zones = zones;
  if (Object.keys(theme).length) out.theme = theme;
  return Object.keys(out).length ? out : undefined;
}

export function TableEditor({ rules, assets, disabled, onChange }: { rules: GameRules; assets: Asset[]; disabled?: boolean; onChange: (table: TableLayout | undefined) => void }) {
  const table = rules.table ?? {};
  const theme = table.theme ?? {};
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  const set = (patch: Partial<TableLayout>) => onChange(cleanTable({ ...table, ...patch }));
  const setTheme = (patch: Partial<TableTheme>) => set({ theme: { ...theme, ...patch } });
  const setZone = (id: string, patch: Partial<ZoneLayout>) => set({ zones: { ...(table.zones ?? {}), [id]: { ...(table.zones?.[id] ?? {}), ...patch } } });
  const color = (label: string, key: keyof TableTheme) => <ColorInput label={label} value={theme[key] ?? ""} disabled={disabled} onChange={(v) => setTheme({ [key]: v })} />;
  const image = (label: string, value: string | undefined, onPick: (id: string | undefined) => void) => (
    <label>
      {label}
      <ImageSelect label={label} kind="backgrounds" value={value ?? null} images={images} disabled={disabled} emptyLabel="None" optionLabel={(a) => `${a.originalFilename} (${a.kind})`} onChange={(id) => onPick(id ?? undefined)} />
    </label>
  );

  return (
    <div className="stack">
      <p className="muted small">How the table looks when the game is played. Everything is optional: leave a field empty to use CardForge's own look.</p>
      <div className="table-editor">
        <div className="stack">
          <div className="row wrap">
            {image("Card back", table.cardBackAssetId, (cardBackAssetId) => set({ cardBackAssetId }))}
            {image("Table background", theme.backgroundAssetId, (backgroundAssetId) => setTheme({ backgroundAssetId }))}
            <label>
              Background fit
              <select aria-label="Background fit" value={theme.backgroundFit ?? "cover"} disabled={disabled || !theme.backgroundAssetId} onChange={(e) => setTheme({ backgroundFit: e.target.value as BackgroundFit })}>
                {Object.entries(FIT_LABELS).map(([k, l]) => (
                  <option key={k} value={k}>
                    {l}
                  </option>
                ))}
              </select>
            </label>
            {image("Playmat image", theme.matAssetId, (matAssetId) => setTheme({ matAssetId }))}
          </div>
          <div className="row wrap">
            {color("Background color", "backgroundColor")}
            {color("Playmat color", "matColor")}
            {color("Zone color", "zoneColor")}
            {color("Zone outline", "zoneBorderColor")}
            {color("Text color", "textColor")}
            {color("Highlight color", "accentColor")}
            <label>
              Font
              <input aria-label="Table font" placeholder="CardForge's font" maxLength={60} value={theme.fontFamily ?? ""} disabled={disabled} onChange={(e) => setTheme({ fontFamily: e.target.value })} />
            </label>
          </div>
        </div>
        <div className="table-preview game-table" style={themeStyle(table)} aria-label="Table preview">
          <div className="table-side far">
            <div className="table-mat">
              <div className="table-main">
                <div className="table-zone">
                  <header className="table-zone-head">
                    <span>Play area</span>
                  </header>
                </div>
              </div>
            </div>
          </div>
          <div className="table-side near">
            <div className="table-mat">
              <div className="table-main">
                <div className="table-zone">
                  <header className="table-zone-head">
                    <span>Play area</span>
                    <span className="table-count">3</span>
                  </header>
                </div>
              </div>
              <div className="table-column">
                <div className="table-zone">
                  {table.cardBackAssetId ? <img className="table-back" alt="Card back preview" src={assetUrl(table.cardBackAssetId)} /> : <span className="table-back table-back-plain" />}
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
      {rules.zones.length > 0 && (
        <table className="table compact" aria-label="Zone placement">
          <thead>
            <tr>
              <th>Zone</th>
              <th>Where on the table</th>
              <th>Cards shown as</th>
            </tr>
          </thead>
          <tbody>
            {rules.zones.map((z) => {
              const l = table.zones?.[z.id];
              return (
                <tr key={z.id}>
                  <td>
                    {z.name}
                    {z.shared && <span className="muted small"> (shared: middle of the table)</span>}
                  </td>
                  <td>
                    <select aria-label={`Where ${z.name} sits`} value={l?.area ?? "auto"} disabled={disabled || z.shared} onChange={(e) => setZone(z.id, { area: e.target.value as TableArea })}>
                      {Object.entries(AREA_LABELS).map(([k, label]) => (
                        <option key={k} value={k}>
                          {k === "auto" ? `${label} (${AREA_LABELS[zoneArea({ zone: z.id, role: z.role }, undefined)].toLowerCase()})` : label}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <select aria-label={`How ${z.name} is shown`} value={l?.display ?? "auto"} disabled={disabled} onChange={(e) => setZone(z.id, { display: e.target.value as ZoneDisplay })}>
                      {Object.entries(DISPLAY_LABELS).map(([k, label]) => (
                        <option key={k} value={k}>
                          {k === "auto" ? `${label} (${DISPLAY_LABELS[zoneDisplay({ zone: z.id, role: z.role }, undefined)].toLowerCase()})` : label}
                        </option>
                      ))}
                    </select>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
