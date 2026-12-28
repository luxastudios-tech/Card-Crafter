// A page that opens over the tabs, drawn like them: a title with a way
// back, its own scenery, and the design's sizes. Battles inside such a page
// still open the table in the plain frame around it.
import { useContext, type ReactNode } from "react";
import { Arrow } from "./bits";
import { HubContext, HUB_HEAD, useHub } from "./context";
import { useStyled } from "./Styled";
import { backingUrl, USUAL } from "./scenes";

/** Room left and right, above, below and under the title. */
const PAD = { side: 96, top: 30, bottom: 44, title: 60, gap: 28 };

/** Whether something is drawn inside the ready-drawn front end; null: it is not. */
export const useHubMaybe = () => useContext(HubContext);

/** How large a page's content can be, in the design's pixels. */
export function usePageRoom() {
  const { stage } = useHub();
  return { w: stage.width - 2 * PAD.side, h: stage.height - HUB_HEAD - PAD.top - PAD.bottom - PAD.title - PAD.gap };
}

export interface HubPageProps {
  title: string;
  /** Missing: back to the tab it was opened from. */
  onBack?: () => void;
  /** Says where Back leads, when it is not the tab. */
  backLabel?: string;
  /** Beside the title. */
  actions?: ReactNode;
  /** The picture behind it; missing: the one of the Events tab. */
  picture?: string;
  children?: ReactNode;
  /** The app's own screens: not scaled, so that enlarged cards find their place. */
  flat?: ReactNode;
  /** Windows over everything. */
  over?: ReactNode;
}

export function HubPage({ title, onBack, backLabel, actions, picture, children, flat, over }: HubPageProps) {
  const h = useHub();
  const usual = useStyled()?.style.backgrounds ?? USUAL;
  const { scale, width, height } = h.stage;
  const transform = `scale(${scale})`;
  return (
    <div className="hub-sheet">
      <div className="hub-backdrop">
        <i style={{ backgroundImage: `url("${picture ?? backingUrl(h.front.hub?.backgrounds?.events, usual.events)}")` }} />
      </div>
      <div className="hub-stage" style={{ width, height: height - HUB_HEAD, transform }}>
        <div className="hub-page">
          <div className="hub-title-row">
            <button type="button" className="hub-back" aria-label={backLabel ?? "Back"} onClick={onBack ?? h.back}>
              <Arrow left />
            </button>
            <h1 className="hub-title">{title}</h1>
            <span className="hub-space" />
            {actions}
          </div>
          {children}
        </div>
      </div>
      {flat && (
        <div className="hub-flat" style={{ inset: `${(PAD.top + PAD.title + PAD.gap) * scale}px ${PAD.side * scale}px ${PAD.bottom * scale}px` }}>
          {flat}
        </div>
      )}
      {over && (
        <div className="hub-stage hub-over" style={{ top: -HUB_HEAD * scale, width, height, transform }}>
          {over}
        </div>
      )}
    </div>
  );
}

/** While a page's data is on its way, or when it did not come. */
export function HubWait({ title, error }: { title: string; error?: string | null }) {
  return (
    <HubPage title={title}>
      <p className="hub-text hub-nothing" role={error ? "alert" : undefined}>
        {error ?? "Loading…"}
      </p>
    </HubPage>
  );
}

/** A creator's screen, whole, in a gold frame, with a panel beside it. */
export function MapAndSide({ children, side, label }: { children: ReactNode; side: ReactNode; label: string }) {
  const room = usePageRoom();
  const beside = 372;
  const gap = 34;
  const w = Math.min(room.w - beside - gap, (room.h * 16) / 9);
  return (
    <div className="hub-map-row" style={{ height: (w * 9) / 16, gap }}>
      <div className="hub-map" style={{ width: w }}>
        {children}
      </div>
      <section className="hub-panel hub-map-side" aria-label={label} style={{ width: beside }}>
        {side}
      </section>
    </div>
  );
}

export interface ShelfItem {
  id: string;
  name: string;
  text?: string;
  /** What the button does, in a word. */
  verb: string;
  line: string;
  /** 0 to 1; missing: no bar. */
  part?: number;
  cover: ReactNode;
}

/** Several campaigns or runs, to pick one. */
export function Shelf({ list, label, onOpen }: { list: ShelfItem[]; label: string; onOpen: (id: string) => void }) {
  return (
    <div className="hub-scroll hub-shelf-scroll">
      <ul className="hub-shelf" aria-label={label}>
        {list.map((x) => (
          <li key={x.id} aria-label={x.name}>
            <button type="button" className="hub-good" aria-label={`${x.verb} ${x.name}`} onClick={() => onOpen(x.id)}>
              <span className="cover" aria-hidden inert>
                {x.cover}
              </span>
              <i className="fade" />
              <span className="words">
                <b>{x.name}</b>
                {x.text && <em>{x.text}</em>}
                <span className="line">
                  <span>{x.line}</span>
                  <strong>{x.verb}</strong>
                </span>
                {x.part !== undefined && (
                  <span className="hub-bar" style={{ height: 10 }}>
                    <i style={{ width: `${Math.round(x.part * 100)}%` }} />
                  </span>
                )}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
