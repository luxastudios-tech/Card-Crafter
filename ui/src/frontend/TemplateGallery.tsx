// Pick a ready-made front end by sight: every layout in the chosen look,
// drawn with the game's own cards.
import { useMemo, useState } from "react";
import type { FrontEnd, GameRules } from "../api/types";
import type { FrontHost } from "./ScreenRenderer";
import { ScreenThumb } from "./ScreenThumb";
import { LAYOUTS, LOOKS, fromTemplate, replaces, withLook } from "./templates";
import { startScreen } from "./model";

export function TemplateGallery({ front, rules, host, cards, onPick }: { front: FrontEnd; rules: GameRules; host: FrontHost; /** Cards to show off. */ cards: string[]; onPick: (f: FrontEnd) => void }) {
  const [lookId, setLookId] = useState<string>(front.theme ? "" : LOOKS[0].id);
  const look = LOOKS.find((l) => l.id === lookId);
  const made = useMemo(() => LAYOUTS.map((l) => ({ ...l, front: withLook(fromTemplate(l.id, front, rules, cards), look) })), [front, rules, cards, look]);
  const gone = replaces(front);
  return (
    <div className="templates">
      <div className="look-row" role="group" aria-label="Look">
        {front.theme && (
          <button type="button" className="look-chip" aria-pressed={!look} onClick={() => setLookId("")}>
            Your look
          </button>
        )}
        {LOOKS.map((l) => (
          <button key={l.id} type="button" className="look-chip" aria-pressed={l.id === lookId} onClick={() => setLookId(l.id)}>
            <span className="dots" aria-hidden>
              {l.colors.map((c, i) => (
                <i key={i} style={{ background: c }} />
              ))}
            </span>
            {l.name}
          </button>
        ))}
      </div>
      <ul className="template-grid" aria-label="Templates">
        {made.map((t) => (
          <li key={t.id}>
            <ScreenThumb screen={startScreen(t.front)!} front={t.front} host={host} onPick={() => onPick(t.front)} />
            <button type="button" aria-label={`Use the template ${t.name}`} onClick={() => onPick(t.front)}>
              {t.name}
            </button>
            <p className="small muted">{t.description}</p>
          </li>
        ))}
      </ul>
      <div className="row wrap">
        <p className="small muted">{gone.length ? `A template replaces ${gone.join(" and ")}. Your other screens, pictures and fonts stay, and Undo brings everything back.` : "Everything in a template can be changed afterwards."}</p>
        {look && gone.length > 0 && (
          <button type="button" onClick={() => onPick(withLook(front, look))}>
            Keep my screens, use only the look
          </button>
        )}
      </div>
    </div>
  );
}
