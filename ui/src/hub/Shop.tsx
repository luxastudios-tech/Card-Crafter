// The Shop: what is special today, the events' own shops, decks, packs,
// single cards and cosmetics.
import { useEffect, useState } from "react";
import { assetUrl } from "../api/client";
import { PackArt } from "../packs/PackArt";
import { LOOK_KINDS } from "../progression/goals";
import type { LookKind } from "../progression/goalTypes";
import { paidText } from "../sales/paid";
import { timeLeft } from "../shop/dates";
import { ArtBox, Coin, Cta, Go, GoodTile, num, Pills, PriceTag, sceneFor } from "./bits";
import { useHub } from "./context";
import { featured, type Good } from "./goods";

type Part = "main" | "events" | "decks" | "packs" | "cards" | "looks";

export function Shop({ at }: { at?: string }) {
  const h = useHub();
  const { goods, snap } = h;
  const { shopOpens } = h.driver;
  useEffect(() => shopOpens?.(), [shopOpens]);
  const events = (snap.rules.live?.events ?? []).filter((e) => goods.some((g) => g.event === e.id));
  const on = (shelf: Good["shelf"]) => goods.filter((g) => g.shelf === shelf && !g.event);
  const parts: { id: Part; name: string; there: boolean }[] = [
    { id: "main", name: "Featured", there: !!featured(goods, snap.rules.live?.events ?? []).hero },
    { id: "events", name: "Events", there: events.length > 0 },
    { id: "decks", name: "Decks", there: on("decks").length > 0 },
    { id: "packs", name: "Packs", there: goods.some((g) => g.shelf === "packs") },
    { id: "cards", name: "Cards", there: on("cards").length > 0 },
    { id: "looks", name: "Cosmetics", there: on("looks").length > 0 },
  ];
  const shown = parts.filter((p) => p.there);
  const [picked, setPart] = useState(at);
  const part = (shown.find((p) => p.id === picked) ?? shown[0])?.id ?? "main";
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">Shop</h1>
        <span className="hub-space" />
        {shown.length > 1 && <Pills label="Parts of the shop" list={shown} value={part} onPick={setPart} />}
      </div>
      <div className="hub-body">
        {part === "main" && <Featured />}
        {part === "events" && (
          <div className="hub-scroll shop-events">
            {events.map((e) => (
              <EventShop key={e.id} id={e.id} />
            ))}
          </div>
        )}
        {part === "decks" && (
          <div className="hub-scroll">
            <div className="shop-grid three">
              {on("decks").map((g) => (
                <GoodTile key={g.id} good={g} art={{ w: 420, h: 240 }} style={{ height: 412 }} />
              ))}
            </div>
          </div>
        )}
        {part === "packs" && (
          <div className="hub-scroll">
            <div className="shop-grid four">
              {goods.filter((g) => g.shelf === "packs").map((g) => (
                <PackTile key={g.id} good={g} />
              ))}
            </div>
          </div>
        )}
        {part === "cards" && (
          <div className="hub-scroll">
            <div className="shop-singles">
              {on("cards").map((g) => (
                <button key={g.id} type="button" className="shop-single" onClick={() => h.buy(g)} aria-label={g.name}>
                  <ArtBox art={g.art} w={224} h={314} />
                  {(g.badge || timeLeft(g.dates)) && <span className="tag">{g.badge ?? timeLeft(g.dates)}</span>}
                  <PriceTag good={g} />
                </button>
              ))}
            </div>
          </div>
        )}
        {part === "looks" && <Looks goods={on("looks")} />}
      </div>
    </>
  );
}

function Featured() {
  const h = useHub();
  const { hero, rest } = featured(h.goods, h.snap.rules.live?.events ?? []);
  if (!hero) return <p className="hub-text hub-nothing">Nothing is for sale today. Look in again tomorrow.</p>;
  const pack = hero.art.type === "pack" ? hero.art.pack : null;
  const url = pack?.look.imageAssetId ? assetUrl(pack.look.imageAssetId) : null;
  return (
    <div className="shop-front">
      <section className="hub-panel shop-hero" aria-label={hero.name}>
        <i style={{ backgroundImage: `url("${sceneFor(hero.id)}")` }} />
        {pack ? (
          <span className="shop-packs" aria-hidden>
            {[-1, 1, 0].map((side) => (
              <span key={side} style={{ transform: `translateX(${side * 218}px) rotate(${side * 12}deg)`, zIndex: side ? 0 : 1 }}>
                <PackArt look={pack.look} name={pack.name} imageUrl={url} width={side ? 250 : 292} />
              </span>
            ))}
          </span>
        ) : (
          <span className="shop-packs" aria-hidden>
            <ArtBox art={hero.art} w={560} h={450} />
          </span>
        )}
        <div className="words">
          <div>
            {hero.badge && <span className="tag">{hero.badge}</span>}
            <h2 className={hero.name.length > 22 ? "long" : undefined}>{hero.name}</h2>
            <p className="hub-text">{hero.holds ? `${hero.holds.slice(0, 3).join(", ")}${hero.holds.length > 3 ? " and more" : ""}` : hero.line}</p>
          </div>
          <Go small label={`Buy ${hero.name}`} onClick={() => h.buy(hero)} style={{ width: 270, height: 88 }}>
            {!hero.paid && hero.price.amount > 0 && <Coin id={hero.price.currency} size={44} />}
            {hero.paid ? paidText(hero.paid) : hero.price.amount ? num(hero.price.amount) : "Free"}
          </Go>
        </div>
      </section>
      <div className="hub-scroll">
        <div className="shop-grid two">
          {rest.map((g) => (
            <GoodTile key={g.id} good={g} art={{ w: 230, h: 250 }} style={{ height: 380 }} />
          ))}
        </div>
      </div>
    </div>
  );
}

function EventShop({ id }: { id: string }) {
  const h = useHub();
  const e = h.snap.rules.live!.events!.find((x) => x.id === id)!;
  const left = timeLeft(h.data.progress?.live?.events.find((v) => v.id === id)?.dates ?? e.dates);
  return (
    <section aria-label={e.name}>
      <div className="hub-panel shop-event">
        <i style={{ backgroundImage: `url("${e.banner.imageAssetId ? assetUrl(e.banner.imageAssetId) : sceneFor(e.id)}")` }} />
        <div>
          <h2>{e.banner.title || e.name}</h2>
          <p className="hub-text">{[e.banner.text || e.description, left && `${left}.`].filter(Boolean).join(" ")}</p>
          {h.tabs.includes("events") && <Cta onClick={() => h.go("events", { at: id })}>Go to the event</Cta>}
        </div>
      </div>
      <div className="shop-grid five">
        {h.goods.filter((g) => g.event === id).map((g) => (
          <GoodTile key={g.id} good={g} art={{ w: 230, h: 290, top: 26 }} style={{ height: 480 }} />
        ))}
      </div>
    </section>
  );
}

function PackTile({ good: g }: { good: Good }) {
  const h = useHub();
  const [n, setN] = useState(1);
  if (g.art.type !== "pack") return null;
  const { pack } = g.art;
  return (
    <section className="hub-good still" style={{ height: 780 }} aria-label={g.name}>
      <i className="bg" style={{ backgroundImage: `url("${sceneFor(g.id)}")` }} />
      <i className="fade deep" />
      <span className="pic" style={{ top: 36 }}>
        <PackArt look={pack.look} name={pack.name} imageUrl={pack.look.imageAssetId ? assetUrl(pack.look.imageAssetId) : null} width={278} />
      </span>
      {timeLeft(g.dates) && <span className="tag">{timeLeft(g.dates)}</span>}
      <div className="shop-pack">
        <b>{g.name}</b>
        <em>{g.line}</em>
        <div className="hub-qty" role="group" aria-label={`How many of ${g.name}`}>
          {[1, 5, 10].map((q) => (
            <button key={q} type="button" aria-pressed={q === n} onClick={() => setN(q)}>
              × {q}
            </button>
          ))}
        </div>
        <Cta hot onClick={() => h.buy(g, n)}>
          <span className="hub-hidden">Buy {g.name} for</span>
          {g.price.amount > 0 && <Coin id={g.price.currency} size={34} />}
          {g.price.amount ? num(g.price.amount * n) : "Free"}
        </Cta>
      </div>
    </section>
  );
}

function Looks({ goods }: { goods: Good[] }) {
  const kindOf = (g: Good): LookKind | "title" => g.cosmetic ?? "title";
  const kinds = [...LOOK_KINDS.map((k) => ({ id: k.kind as LookKind | "title", name: k.many })), { id: "title" as const, name: "Titles" }].filter((k) => goods.some((g) => kindOf(g) === k.id));
  const [kind, setKind] = useState(kinds.find((k) => k.id === "sleeve")?.id ?? kinds[0].id);
  const wide = kind === "table" || kind === "playmat";
  const round = kind === "avatar" || kind === "outline" || kind === "title";
  return (
    <div className="shop-looks">
      {kinds.length > 1 && <Pills label="Kind of cosmetic" list={kinds} value={kind} onPick={setKind} />}
      <div className="hub-scroll">
        <div className={`shop-grid ${wide ? "three" : round ? "four" : "five"}`}>
          {goods.filter((g) => kindOf(g) === kind).map((g) => (
            <GoodTile key={g.id} good={g} art={wide ? { w: 400, h: 240 } : round ? { w: 210, h: 210, top: 26 } : { w: 270, h: 378, top: 34 }} style={{ height: wide || round ? 344 : 540 }} />
          ))}
        </div>
      </div>
    </div>
  );
}
