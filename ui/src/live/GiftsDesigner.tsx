// Front End > Daily gifts: the page where players take their daily gift,
// designed like any other screen.
import { useMemo, useState } from "react";
import { Link } from "react-router-dom";
import type { Asset, Card, FrontEnd, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { BackgroundFields } from "../frontend/BlockEditor";
import { TransitionEditor } from "../frontend/MotionEditors";
import { ScreenDesigner } from "../frontend/ScreenDesigner";
import type { FrontHost } from "../frontend/ScreenRenderer";
import { ScreenThumb } from "../frontend/ScreenThumb";
import { GIFT_PARTS } from "../frontend/model";
import { giftParts } from "./GiftsScreen";
import { GIFT_LOOKS, giftsDesign, lacksTake, type GiftLook } from "./giftsDesign";
import { hasGifts } from "./model";

export function GiftsDesigner({ front, snap, cards, images, host, onChange }: { front: FrontEnd; snap: SetupSnapshot; cards: Card[]; images: Asset[]; host: FrontHost; onChange: (f: FrontEnd) => void }) {
  const [ready, setReady] = useState(true);
  const count = snap.rules.live?.login?.days?.length ?? 0;
  const drawn = useMemo<FrontHost>(() => ({ ...host, renderGift: giftParts({ snap: host.snap, cards: host.cards, state: { taken: Math.min(2, Math.max(0, count - 1)), ready } }) }), [host, count, ready]);
  const page = front.gifts;
  const content = <Link to="/events?tab=gifts">Events, Daily gifts</Link>;
  if (!hasGifts(snap.rules) && !page)
    return (
      <section className="panel stack" aria-label="Daily gifts page">
        <h3>Daily gifts are off</h3>
        <p>Turn them on and choose the gifts under {content}. Then you can design their page here.</p>
      </section>
    );
  const start = (look: GiftLook) => onChange({ ...front, gifts: giftsDesign(look, front, snap.rules) });
  if (!page)
    return (
      <section className="panel stack" aria-label="Daily gifts page">
        <h3>Daily gifts page</h3>
        <p>Players see the page Homebrew draws. To make your own, pick one to start from, then move, change or remove anything on it. What each day gives stays under {content}.</p>
        <ul className="template-grid" aria-label="Designs to start from">
          {GIFT_LOOKS.map((l) => (
            <li key={l.id}>
              <ScreenThumb screen={giftsDesign(l.id, front, snap.rules)} front={front} host={drawn} onPick={() => start(l.id)} />
              <button type="button" onClick={() => start(l.id)}>
                {l.name}
              </button>
            </li>
          ))}
        </ul>
      </section>
    );
  const set = (patch: Partial<typeof page>) => onChange({ ...front, gifts: { ...page, ...patch } });
  return (
    <div className="stack">
      {!hasGifts(snap.rules) && <Notice>Daily gifts are off, so players do not see this page. Turn them on under {content}.</Notice>}
      {!front.enabled && <Notice>Players see your design once the front end is shown in Homebrew Player.</Notice>}
      {lacksTake(page) && <Notice kind="error">Add the Take button, or players cannot take their gift.</Notice>}
      <div className="row wrap">
        <label>
          Start again from
          <select value="" onChange={(e) => e.target.value && start(e.target.value as GiftLook)}>
            <option value="">Choose a design…</option>
            {GIFT_LOOKS.map((l) => (
              <option key={l.id} value={l.id}>
                {l.name}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          onClick={() => {
            const { gifts: _g, ...rest } = front;
            onChange(rest);
          }}
        >
          Use Homebrew&apos;s own page
        </button>
        <span className="small muted">The gifts and the heading are under {content}.</span>
      </div>
      <ScreenDesigner
        screen={page}
        onChange={(gifts) => onChange({ ...front, gifts })}
        front={front}
        snap={snap}
        cards={cards}
        images={images}
        host={drawn}
        gifts={GIFT_PARTS}
        without={["profile", "collection"]}
        rootClass={front.hub?.enabled ? "realms-fonts" : undefined}
        tools={
          <label className="inline">
            Show{" "}
            <select aria-label="Show the page" value={ready ? "ready" : "taken"} onChange={(e) => setReady(e.target.value === "ready")}>
              <option value="ready">with a gift to take</option>
              <option value="taken">after taking it</option>
            </select>
          </label>
        }
        fields={
          <div className="stack" role="group" aria-label="Background">
            <h3>Background</h3>
            <BackgroundFields screen={page} set={set} front={front} images={images} />
            {!front.hub?.enabled && (
              <>
                <TransitionEditor value={page.transition} inherit="As the theme says" onChange={(transition) => set({ transition })} />
                {front.menu && (
                  <label className="check">
                    <input type="checkbox" checked={!!page.showMenu} onChange={(e) => set({ showMenu: e.target.checked })} />
                    Show the menu bar on this page
                  </label>
                )}
              </>
            )}
            <p className="small muted">Click anything on the page to change it.</p>
          </div>
        }
      />
    </div>
  );
}
