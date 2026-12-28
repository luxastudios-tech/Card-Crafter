// Pick a ready-made front end by sight: every layout in the chosen look,
// drawn with the game's own cards.
import { useMemo, useState } from "react";
import type { FrontEnd, GameRules } from "../api/types";
import { AUTO } from "../hub/styles";
import type { FrontHost } from "./ScreenRenderer";
import { ScreenThumb } from "./ScreenThumb";
import { LAYOUTS, LOOKS, fromTemplate, replaces, withLook } from "./templates";
import { startScreen } from "./model";
import realmsPicture from "../../../art/realms.webp";

export function TemplateGallery({ front, rules, host, cards, onPick }: { front: FrontEnd; rules: GameRules; host: FrontHost; /** Cards to show off. */ cards: string[]; onPick: (f: FrontEnd) => void }) {
  const [lookId, setLookId] = useState<string>(front.theme ? "" : LOOKS[0].id);
  const look = LOOKS.find((l) => l.id === lookId);
  const made = useMemo(() => LAYOUTS.map((l) => ({ ...l, front: withLook(fromTemplate(l.id, front, rules, cards), look) })), [front, rules, cards, look]);
  const gone = replaces(front);
  /** Drawn screens take over from the ready-drawn ones, whose settings stay. */
  const classic = (f: FrontEnd) => onPick(f.hub?.enabled ? { ...f, hub: { ...f.hub, enabled: false } } : f);
  const realms = () => onPick({ ...front, enabled: true, hub: { ...front.hub, enabled: true, style: front.hub ? front.hub.style : AUTO } });
  return (
    <div className="templates">
      {!front.hub?.enabled && (
        <section className="template-ready" aria-label="Realms">
          <button type="button" aria-label="Realms, as players see it" onClick={realms}>
            <img src={realmsPicture} alt="" />
          </button>
          <div className="stack">
            <h3>Realms</h3>
            <p>Seven finished screens that draw themselves from your game: Home with your pop-ups, Play, Shop, Decks, Packs, Events and Profile. New games start with it.</p>
            <p className="small muted">The match table has a Realms look too. Choose it under Game setup, at Table, or in the table designer.</p>
            <div>
              <button type="button" className="primary" onClick={realms}>
                Use Realms
              </button>
            </div>
          </div>
        </section>
      )}
      <h3>Screens to design yourself</h3>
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
            <ScreenThumb screen={startScreen(t.front)!} front={t.front} host={host} onPick={() => classic(t.front)} />
            <button type="button" aria-label={`Use the template ${t.name}`} onClick={() => classic(t.front)}>
              {t.name}
            </button>
            <p className="small muted">{t.description}</p>
          </li>
        ))}
      </ul>
      <div className="row wrap">
        <p className="small muted">{gone.length ? `A template replaces ${gone.join(" and ")}. Your other screens, pictures and fonts stay, and Undo brings everything back.` : "Everything in a template can be changed afterwards."}</p>
        {look && gone.length > 0 && (
          <button type="button" onClick={() => classic(withLook(front, look))}>
            Keep my screens, use only the look
          </button>
        )}
      </div>
    </div>
  );
}
