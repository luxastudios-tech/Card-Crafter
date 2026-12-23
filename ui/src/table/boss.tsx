// A boss at the table: what is left of it, with a mark where each of its
// phases begins and the phase it is in now.
import type { MatchView } from "../api/types";

export function BossBar({ view, nameOf }: { view: MatchView; nameOf: (player: number) => string }) {
  if (!view.bosses?.length) return null;
  return (
    <>
      {view.bosses.map((b) => {
        const has = view.players.find((p) => p.index === b.player)?.resources.find((r) => r.id === b.resource);
        const left = has?.value ?? 0;
        const share = (n: number) => `${Math.min(100, Math.max(0, (n / Math.max(1, b.full)) * 100))}%`;
        const now = b.phases[b.phase - 1];
        const next = b.phases[b.phase];
        const name = nameOf(b.player);
        return (
          <section key={b.player} className="boss-bar" aria-label={`Boss: ${name}`}>
            <div className="row wrap">
              <strong>{name}</strong>
              {now && <span className="badge">{now.name}</span>}
              <span className="boss-left">
                {left} of {b.full} {has?.name ?? ""}
              </span>
            </div>
            <div className="boss-meter" role="meter" aria-label={`${name}: ${has?.name ?? "left"}`} aria-valuemin={0} aria-valuemax={b.full} aria-valuenow={Math.min(b.full, Math.max(0, left))}>
              <span className="boss-fill" style={{ width: share(left) }} />
              {b.phases.map((p, i) => (
                <span key={i} className={i < b.phase ? "boss-mark begun" : "boss-mark"} style={{ left: share(p.at) }} title={`${p.name} at ${p.at}`} />
              ))}
            </div>
            {next && (
              <small className="muted">
                Something changes at {next.at}.
              </small>
            )}
          </section>
        );
      })}
    </>
  );
}
