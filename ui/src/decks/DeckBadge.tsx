import type { DeckReport } from "../api/types";

/** A small "valid / N problems" badge. */
export function DeckBadge({ report }: { report: DeckReport | undefined }) {
  if (!report) return null;
  if (report.valid) return <span className="badge good">Valid</span>;
  const n = report.problems.length;
  return <span className="badge bad">{n === 1 ? "1 problem" : `${n} problems`}</span>;
}
