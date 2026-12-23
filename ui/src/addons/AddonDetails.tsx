// What an addon is and what it brings, shown before anything is installed.
import type { AddonReport, InstallReport } from "../api/types";
import { Notice } from "../components/ui";

export const CONTENT_LABELS: Record<string, string> = {
  cardTypes: "Card types",
  elements: "Elements",
  resources: "Resources",
  keywords: "Keywords",
  requirements: "Summoning requirements",
  rarities: "Rarities",
  templates: "Templates",
  visualEffects: "Visual effects",
  aiOpponents: "Computer opponents",
  cardSets: "Sets",
  scenarios: "Scenarios",
  assets: "Images and fonts",
  effects: "Custom effects",
  cards: "Sample cards",
};

export function AddonDetails({ report }: { report: AddonReport }) {
  const m = report.manifest;
  const counts = Object.entries(report.counts).filter(([, n]) => n > 0);
  return (
    <div className="stack">
      {m ? (
        <div>
          <h3>
            {m.name} <span className="muted small">version {m.version}</span>
          </h3>
          <p className="muted small">
            {m.type === "game" ? "Game addon (a complete game setup)" : "Content pack (adds to a game)"}
            {m.author ? ` · by ${m.author}` : ""}
            {m.license ? ` · ${m.license}` : ""}
            <span className="mono"> · {m.id}</span>
          </p>
          {m.description && <p>{m.description}</p>}
          {m.dependencies.length > 0 && (
            <p className="small">
              Needs: {m.dependencies.map((d) => `${d.id} ${d.version}${d.optional ? " (optional)" : ""}`).join(", ")}
            </p>
          )}
        </div>
      ) : (
        <p className="muted">This file could not be read as an addon.</p>
      )}
      {report.status === "invalid" && (
        <Notice kind="error">
          This addon did not pass its checks and cannot be installed.
          <ul>
            {report.errors.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        </Notice>
      )}
      {report.status === "incompatible" && (
        <Notice kind="warning">
          This addon needs a different version of Homebrew.
          <ul>
            {report.incompatible.map((e) => (
              <li key={e}>{e}</li>
            ))}
          </ul>
        </Notice>
      )}
      {counts.length > 0 && (
        <table className="table" aria-label="Addon contents">
          <tbody>
            {counts.map(([k, n]) => (
              <tr key={k}>
                <td>{CONTENT_LABELS[k] ?? k}</td>
                <td>{n}</td>
              </tr>
            ))}
            {report.hasRules && (
              <tr>
                <td>Game rules</td>
                <td>Included</td>
              </tr>
            )}
          </tbody>
        </table>
      )}
      {report.effects.length > 0 && <p className="small">{report.scripts}</p>}
      {report.warnings.length > 0 && (
        <Notice kind="warning">
          <ul>
            {report.warnings.map((w) => (
              <li key={w}>{w}</li>
            ))}
          </ul>
        </Notice>
      )}
    </div>
  );
}

function Line({ label, items }: { label: string; items: string[] }) {
  if (items.length === 0) return null;
  return (
    <li>
      <strong>{label}:</strong> {items.join(", ")}
    </li>
  );
}

/** What an install did (or, for a preview, would do). */
export function InstallSummary({ report }: { report: InstallReport }) {
  return (
    <ul className="stack small" aria-label={report.preview ? "Install preview" : "Install result"}>
      <Line label="Added" items={report.added} />
      <Line label="Added under a new name" items={report.renamed} />
      <Line label="Uses your existing" items={report.usedExisting} />
      <Line label="Replaced" items={report.replaced} />
      {(report.assetsAdded > 0 || report.assetsReused > 0) && (
        <li>
          <strong>Images and fonts:</strong> {report.assetsAdded} added
          {report.assetsReused > 0 ? `, ${report.assetsReused} already in the project` : ""}
        </li>
      )}
      <Line label="Custom effects added" items={report.effectsAdded} />
      <Line label="Custom effects already in the project" items={report.effectsKept} />
      {report.cardsAdded > 0 && (
        <li>
          <strong>Sample cards:</strong> {report.cardsAdded}
        </li>
      )}
      {(report.cardsReplaced ?? 0) > 0 && (
        <li>
          <strong>Demo cards replaced by the addon&apos;s version:</strong> {report.cardsReplaced}
        </li>
      )}
      <Line label="Cards skipped" items={report.cardsSkipped} />
      {report.rules && <li>{report.rules}</li>}
      {report.warnings.map((w) => (
        <li key={w} className="muted">
          {w}
        </li>
      ))}
      {report.backup && <li className="muted">A backup was saved first: {report.backup}</li>}
      {(report.dependenciesInstalled ?? []).length > 0 && (
        <li>
          <strong>Installed first, from your addon library:</strong>{" "}
          {report.dependenciesInstalled.map((d) => `${d.name} ${d.version}`).join(", ")}
        </li>
      )}
    </ul>
  );
}
