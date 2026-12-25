// Game rules > Table: the game table's look (background, playmat, colors,
// font, card back) and where each zone sits. Stored in `rules.table`; the
// Play screen and (later) the published game draw the table from it.
import { BackgroundPicker } from "../table/BackgroundPicker";
import type { Asset, BackgroundFit, GameRules, SetupSnapshot, TableArea, TableLayout, TableTheme, ZoneDisplay, ZoneLayout } from "../api/types";
import { assetUrl } from "../api/client";
import { ImageSelect } from "../components/ImageSelect";
import { themeStyle, zoneArea, zoneDisplay } from "../table/TableRenderer";
import { applyStyle, StyleContext } from "../render/gameStyle";
import { ColorInput, StyleFontOptions } from "./controls";
import { cleanTable } from "../table/designModel";
import { looksLike } from "../table/market";
import { BattleSettings, SpreadField, ZoneDrawSettings } from "./BattleEditor";

export { cleanTable };

const AREA_LABELS: Record<TableArea, string> = { auto: "By role", main: "Middle", side: "Side column", edge: "Player's edge" };
const DISPLAY_LABELS: Record<ZoneDisplay, string> = { auto: "By role", pile: "Pile", row: "Row", fan: "Fan", hand: "Held in a hand" };
const FIT_LABELS: Record<BackgroundFit, string> = { cover: "Fill the table", contain: "Show the whole image", tile: "Repeat" };

export function TableEditor({ rules, snap, assets, disabled, inDesigner, onChange }: { rules: GameRules; snap: SetupSnapshot; assets: Asset[]; disabled?: boolean; inDesigner?: boolean; onChange: (table: TableLayout | undefined) => void }) {
  const table = rules.table ?? {};
  const theme = table.theme ?? {};
  const images = assets.filter((a) => a.mime.startsWith("image/"));
  // Font files travel with the game; import them under Game files > Assets.
  const fonts = assets.filter((a) => a.kind === "fonts" || a.mime.startsWith("font/"));
  const styleFonts = rules.style?.fonts ?? [];
  const styleFont = styleFonts.find((f) => f.id === theme.namedFont);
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
    <StyleContext.Provider value={rules.style}>
    <div className="stack">
      <p className="muted small">How the table looks when the game is played. Everything is optional: leave a field empty to use Homebrew's own look.</p>
      <div className="row wrap">
        <div className="segmented" role="group" aria-label="Table layout">
          <button type="button" aria-pressed={table.mode === "realms"} disabled={disabled} onClick={() => set({ mode: "realms" })}>
            Realms
          </button>
          <button type="button" aria-pressed={!table.mode || table.mode === "auto"} disabled={disabled} onClick={() => set({ mode: "auto" })}>
            Automatic layout
          </button>
          <button type="button" aria-pressed={table.mode === "free"} disabled={disabled} onClick={() => set({ mode: "free" })}>
            Designed layout
          </button>
        </div>
        {!inDesigner && (
          <a className="button-link" href="#/table-designer">
            Open the table designer
          </a>
        )}
      </div>
      <p className="muted small">
        {table.mode === "free"
          ? "Zones, playmats and decorations sit where they were placed in the table designer. Save the rules before opening the designer to keep changes made here."
          : table.mode === "realms"
            ? inDesigner ? "The whole match fits the window. Click a piece on the table to change it." : "The whole match fits the window: both sides, the player's hand and the big buttons, with the log folded away. Move and resize anything on it, and add pictures and text, in the table designer. Save the rules before opening the designer to keep changes made here."
            : "Zones are placed by the settings below. Use the table designer to place them freely and add decorations."}
      </p>
      <div className="table-editor">
        <div className="stack">
          <div className="row wrap">
            {image("Card back", table.cardBackAssetId, (cardBackAssetId) => set({ cardBackAssetId }))}
            {table.mode !== "realms" && <label>
              Background fit
              <select aria-label="Background fit" value={theme.backgroundFit ?? "cover"} disabled={disabled || !theme.backgroundAssetId} onChange={(e) => setTheme({ backgroundFit: e.target.value as BackgroundFit })}>
                {Object.entries(FIT_LABELS).map(([k, l]) => (
                  <option key={k} value={k}>
                    {l}
                  </option>
                ))}
              </select>
            </label>}
            {table.mode !== "realms" && image("Playmat image", theme.matAssetId, (matAssetId) => setTheme({ matAssetId }))}
          </div>
          <BackgroundPicker value={theme.backgroundAssetId || theme.backgroundScene ? { scene: theme.backgroundScene, imageAssetId: theme.backgroundAssetId } : undefined} images={images} usual={table.mode === "realms" && !theme.backgroundColor ? "The usual" : "The color below"} disabled={disabled} onChange={(b) => setTheme({ backgroundAssetId: b?.imageAssetId ?? undefined, backgroundScene: b?.scene })} />
          <div className="row wrap">
            {color("Background color", "backgroundColor")}
            {table.mode !== "realms" && color("Playmat color", "matColor")}
            {color("Zone color", "zoneColor")}
            {color("Zone outline", "zoneBorderColor")}
            {color("Text color", "textColor")}
            {color("Highlight color", "accentColor")}
          </div>
          <div className="row wrap" role="group" aria-label="Turn bar, buttons and hands">
            {table.mode !== "realms" && color("Turn bar color", "barColor")}
            {color("Button color", "buttonColor")}
            {color("Button text color", "buttonTextColor")}
            {/* The Realms table draws its own buttons, players and hands. */}
            {table.mode !== "realms" && (
              <>
                {image("Button image", theme.buttonAssetId, (buttonAssetId) => setTheme({ buttonAssetId }))}
                {color("Player info color", "infoColor")}
                {color("Hand backdrop color", "handColor")}
                {image("Hand backdrop image", theme.handAssetId, (handAssetId) => setTheme({ handAssetId }))}
              </>
            )}
          </div>
          <div className="row wrap">
            <label>
              Font
              <input aria-label="Table font" placeholder="Homebrew's font" maxLength={60} value={theme.fontFamily ?? ""} disabled={disabled} onChange={(e) => setTheme({ fontFamily: e.target.value })} />
            </label>
            <label>
              Font file
              <select
                aria-label="Table font file"
                value={styleFont ? `style:${styleFont.id}` : (theme.fontAssetId ?? "")}
                disabled={disabled}
                onChange={(e) => {
                  const s = styleFonts.find((x) => `style:${x.id}` === e.target.value);
                  setTheme(s ? { namedFont: s.id, fontAssetId: s.assetId } : { namedFont: undefined, fontAssetId: e.target.value || undefined });
                }}
              >
                <option value="">None (use the font name)</option>
                <StyleFontOptions fonts={styleFonts} />
                {fonts.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.originalFilename}
                  </option>
                ))}
              </select>
            </label>
          </div>
        </div>
        {!inDesigner && table.mode !== "realms" && <div className="table-preview game-table" style={themeStyle(applyStyle(table, rules.style))} aria-label="Table preview">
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
        </div>}
      </div>
      {rules.zones.length > 0 && !inDesigner && (
        <div className="table-scroll">
          <table className="table compact" aria-label="Zone placement">
            <thead>
              <tr>
                <th>Zone</th>
                <th>Where on the table</th>
                <th>Cards shown as</th>
                <th>Cards drawn from here</th>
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
                            {k === "auto" ? `${label} (${DISPLAY_LABELS[zoneDisplay({ zone: z.id, role: looksLike(z.id, z.role, rules) }, undefined)].toLowerCase()})` : label}
                          </option>
                        ))}
                      </select>
                      {zoneDisplay({ zone: z.id, role: looksLike(z.id, z.role, rules) }, table) === "hand" && <SpreadField name={z.name} zl={l} disabled={disabled} onChange={(spread) => setZone(z.id, { spread })} />}
                    </td>
                    <td>{z.role === "hand" ? <span className="muted small">(a hand)</span> : <ZoneDrawSettings name={z.name} zl={l} snap={snap} disabled={disabled} onChange={(patch) => setZone(z.id, patch)} />}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
      <BattleSettings table={table} snap={snap} assets={assets} disabled={disabled} set={set} />
    </div>
    </StyleContext.Provider>
  );
}
