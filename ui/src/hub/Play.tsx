// Play: how to play on the left, what to pick for it on the right.
import { useEffect, useState } from "react";
import { assetUrl } from "../api/client";
import { actionAvailable } from "../frontend/model";
import { hasPuzzles } from "../puzzles/model";
import { hasTutorials } from "../tutorials/model";
import type { FrontAction } from "../api/types";
import { isOn } from "../shop/dates";
import { Arrow, Bar, Cta, cx, Go, Panel, Pills, RewardArt, rewardsText, sceneFor, useDeckPicture } from "./bits";
import { useHub } from "./context";
import { backingUrl, SCENES } from "./scenes";
import { deckElements, foesOf, wayOf, type Foe } from "./ways";
import type { PlayerDeck } from "../player/api";
import type { StopType } from "../campaigns/types";

type Mode = "campaign" | "online" | "computer" | "split";
const MODES: Mode[] = ["campaign", "online", "computer", "split"];
interface Picks {
  mode: Mode;
  foe: string;
  mine: string;
  theirs: string;
  camp: string;
}

const remember = (key: string): Partial<Picks> => {
  try {
    return JSON.parse(localStorage.getItem(`hub-play:${key}`) ?? "{}") as Partial<Picks>;
  } catch {
    return {};
  }
};
const scene = (id: string) => SCENES.find((s) => s.id === id)!.url;

export function Play({ at, deck }: { at?: string; deck?: string }) {
  const h = useHub();
  const { snap, data } = h;
  const campaigns = (snap.rules.campaigns?.list ?? []).filter((c) => isOn(c.dates));
  const decks = data.decks.filter((d) => d.kind !== "secondary" && d.cards.length > 0);
  const foes = foesOf(snap, [...data.decks, ...data.rivals]);
  const [p, setP] = useState<Picks>(() => {
    const was = remember(h.gameKey);
    const wanted = at?.startsWith("opp:") ? "computer" : (at as Mode | undefined);
    const there = (m: Mode | undefined): m is Mode => !!m && MODES.includes(m) && (m !== "campaign" || campaigns.length > 0);
    const mode = there(wanted) ? wanted : deck ? (was.mode === "split" ? "split" : "computer") : there(was.mode) ? was.mode : campaigns.length ? "campaign" : "computer";
    const known = (id: string | undefined, or: number) => (id && decks.some((d) => d.id === id) ? id : (decks[Math.min(or, decks.length - 1)]?.id ?? ""));
    const foe = at?.startsWith("opp:") ? at : was.foe;
    return { mode, foe: foes.some((f) => f.id === foe) ? foe! : foes[0].id, mine: known(deck ?? was.mine, 0), theirs: known((at?.startsWith("opp:") && foes.find((f) => f.id === at)?.suggested) || was.theirs, 1), camp: campaigns.some((c) => c.id === was.camp) ? was.camp! : (campaigns[0]?.id ?? "") };
  });
  useEffect(() => {
    try {
      localStorage.setItem(`hub-play:${h.gameKey}`, JSON.stringify(p));
    } catch {
      // Only remembered where there is room.
    }
  }, [p, h.gameKey]);
  const set = (x: Partial<Picks>) => setP((s) => ({ ...s, ...x }));

  const foe = foes.find((f) => f.id === p.foe) ?? foes[0];
  const mine = decks.find((d) => d.id === p.mine);
  // Both sides play the same format.
  const fits = decks.filter((d) => (d.formatId ?? "") === (mine?.formatId ?? ""));
  const theirs = p.mode === "computer" && foe.deck ? [...data.decks, ...data.rivals].find((d) => d.id === foe.deck) : (fits.find((d) => d.id === p.theirs) ?? fits.find((d) => d.id !== p.mine) ?? fits[0]);
  const everyDeck = [...data.decks, ...data.rivals];
  const bad = [mine, theirs].flatMap((d) => [d, everyDeck.find((x) => x.id === d?.secondaryId)]).find((d) => d && data.reports[d.id] && !data.reports[d.id].valid);
  const other = !!mine && !!theirs && (mine.formatId ?? "") !== (theirs.formatId ?? "");
  const camp = campaigns.find((c) => c.id === p.camp);
  const campView = data.campaigns.find((c) => c.id === camp?.id);

  const match = (start: boolean) => mine && theirs && h.play({ mode: p.mode === "split" ? "hotseat" : "computer", ...(p.mode === "computer" ? { computer: foe.id } : {}), decks: [mine.id, theirs.id], ...(data.rivals.includes(theirs) ? { rival: theirs, rivalSecond: data.rivals.find((d) => d.id === theirs.secondaryId) } : {}), start });
  const go = {
    campaign: { label: campView?.started ? "Continue" : "Begin", ok: !!camp, tap: () => h.run({ type: "campaign", campaign: camp!.id }) },
    online: null,
    computer: { label: "Start match", ok: !!mine && !!theirs && !bad && !other, tap: () => match(true) },
    split: { label: "Start match", ok: !!mine && !!theirs && !bad, tap: () => match(true) },
  }[p.mode];

  const face = (id: string | undefined) => (id ? assetUrl(id) : null);
  const portraits = foes.flatMap((f) => face(f.pictureAssetId) ?? []);
  const modes: { id: Mode; name: string; line: string; art: string; who?: string[] }[] = [
    ...(campaigns.length ? [{ id: "campaign" as const, name: "Campaign", line: "Follow a story, fight by fight", art: camp?.imageAssetId ? assetUrl(camp.imageAssetId) : scene("gloom") }] : []),
    { id: "online", name: "Play online", line: "Against other players", art: scene("riftlands") },
    { id: "computer", name: "Against the computer", line: "Pick an opponent and a deck", art: scene("ember"), who: portraits.slice(-1) },
    { id: "split", name: "Split screen", line: "Two players on this device", art: scene("dawn"), who: portraits.slice(0, 2) },
  ];
  const more: { label: string; action: FrontAction }[] = [
    ...(hasTutorials(snap) ? [{ label: "Learn to play", action: { type: "tutorial" } as FrontAction }] : []),
    ...(hasPuzzles(snap) ? [{ label: "Puzzles", action: { type: "puzzles" } as FrontAction }] : []),
    { label: "Sealed & draft", action: { type: "limited" } as FrontAction },
    { label: "Replays", action: { type: "replays" } as FrontAction },
  ].filter((x) => actionAvailable(x.action, snap));

  return (
    <>
      <div className="hub-title-row">
        <button type="button" className="hub-back" aria-label="Back to Home" onClick={() => h.go("home")}>
          <Arrow left />
        </button>
        <h1 className="hub-title">Choose how to play</h1>
        <span className="hub-space" />
        {more.map((x) => (
          <button key={x.label} type="button" className="hub-pill" onClick={() => h.run(x.action)}>
            {x.label}
          </button>
        ))}
        {data.match && (
          <Cta hot onClick={() => h.play(null)}>
            Continue your match
          </Cta>
        )}
      </div>
      <div className="hub-split">
        <div className="hub-side" role="group" aria-label="Ways to play">
          {modes.map((m) => (
            <button key={m.id} type="button" className="hub-mode" aria-pressed={p.mode === m.id} onClick={() => set({ mode: m.id })}>
              <i className="art" style={{ backgroundImage: `url("${m.art}")` }} />
              {m.who?.map((src, i) => <i key={i} className={`who n${i}`} style={{ backgroundImage: `url("${src}")` }} />)}
              <span className="cap">
                <b>{m.name}</b>
                <em>{m.line}</em>
              </span>
            </button>
          ))}
        </div>
        <Panel label="Your match" className="play-panel">
          {p.mode === "campaign" && camp && <CampaignPart ids={campaigns.map((c) => ({ id: c.id, name: c.name }))} at={camp.id} onPick={(id) => set({ camp: id })} />}
          {p.mode === "online" &&
            (h.driver.online ? (
              <div className="play-pick online">
                <div className="play-two">
                  <DeckPick title="Your deck" decks={decks} at={mine?.id} onPick={(id) => set({ mine: id })} />
                  <div className="play-lobby">{h.driver.online(mine)}</div>
                </div>
              </div>
            ) : (
              <div className="play-online">
                <i style={{ backgroundImage: `url("${scene("riftlands")}")` }} />
                <h2>Play online in Homebrew Player</h2>
                <p>Players host and join matches here once the game is published. This preview does not connect to anyone.</p>
              </div>
            ))}
          {p.mode === "computer" && (
            <div className="play-pick">
              <h2 className="hub-sec">Opponent</h2>
              <div className="play-foes">
                {foes.map((f) => (
                  <FoeTile key={f.id} foe={f} on={f.id === foe.id} onPick={() => set({ foe: f.id, ...(f.suggested ? { theirs: f.suggested } : {}) })} />
                ))}
              </div>
              <div className="play-two">
                <DeckPick title="Your deck" decks={decks} at={mine?.id} onPick={(id) => set({ mine: id })} />
                {foe.deck && theirs ? <Brings name={foe.name} deck={theirs} line={foe.line} /> : <DeckPick title={`Pick a deck for ${foe.name}`} decks={fits} at={theirs?.id} onPick={(id) => set({ theirs: id })} />}
              </div>
            </div>
          )}
          {p.mode === "split" && (
            <div className="play-pick">
              <div className="play-two tall">
                <DeckPick title="Player 1" big decks={decks} at={mine?.id} onPick={(id) => set({ mine: id })} />
                <DeckPick title="Player 2" big decks={fits} at={theirs?.id} onPick={(id) => set({ theirs: id })} />
              </div>
              <div className="play-versus" aria-hidden>
                <span>VS</span>
              </div>
            </div>
          )}
          {go && (
          <div className="play-go">
            {(p.mode === "computer" || p.mode === "split") && (
              <span className="play-note">
                {!decks.length ? "There are no decks to play with yet." : bad ? `“${bad.name}” does not follow the deck rules yet.` : other ? `${foe.name} plays another format. Pick a deck built for it.` : null}
                {mine && theirs && (
                  <button type="button" className="hub-link" onClick={() => match(false)}>
                    More settings
                  </button>
                )}
              </span>
            )}
            <Go onClick={go.tap} disabled={!go.ok} style={{ width: 400, height: 104, fontSize: 44 }}>
              {go.label}
            </Go>
          </div>
          )}
        </Panel>
      </div>
    </>
  );
}

function FoeTile({ foe: f, on, onPick }: { foe: Foe; on: boolean; onPick: () => void }) {
  return (
    <button type="button" className={cx("play-foe", !f.pictureAssetId && "plain")} aria-pressed={on} onClick={onPick}>
      <i style={{ backgroundImage: `url("${f.pictureAssetId ? assetUrl(f.pictureAssetId) : sceneFor(f.id)}")` }} />
      <span>
        <b>{f.name}</b>
        <em>{f.deck ? "Brings a deck" : f.line}</em>
      </span>
    </button>
  );
}

function useDeckLine() {
  const h = useHub();
  return (d: PlayerDeck) => {
    const names = deckElements(d, h.cards, h.snap).map((e) => e.name);
    return names.length ? (names.length > 3 ? `${names.slice(0, 3).join(", ")} and more` : names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}` : names[0]) : d.description;
  };
}

function Brings({ name, deck, line }: { name: string; deck: PlayerDeck; line: string }) {
  const picture = useDeckPicture();
  return (
    <div>
      <h2 className="hub-sec">{name} brings a deck</h2>
      <div className="play-own">
        <i style={{ backgroundImage: `url("${picture(deck)}")` }} />
        <div>
          <b>{deck.name}</b>
          <span>{line}</span>
        </div>
      </div>
    </div>
  );
}

function DeckPick({ title, decks, at, onPick, big }: { title: string; decks: PlayerDeck[]; at: string | undefined; onPick: (id: string) => void; big?: boolean }) {
  const h = useHub();
  const picture = useDeckPicture();
  const line = useDeckLine();
  const chosen = decks.find((d) => d.id === at);
  return (
    <div role="group" aria-label={title}>
      <h2 className="hub-sec">{title}</h2>
      {big && chosen && (
        <div className="play-own tall">
          <i style={{ backgroundImage: `url("${picture(chosen)}")` }} />
          <div>
            <b>{chosen.name}</b>
            <span>{line(chosen)}</span>
          </div>
        </div>
      )}
      <div className={cx("play-decks", big && "low")}>
        {decks.map((d) => (
          <button key={d.id} type="button" className={cx("play-deck", h.data.reports[d.id]?.valid === false && "bad")} aria-pressed={d.id === at} onClick={() => onPick(d.id)}>
            <i style={{ backgroundImage: `url("${picture(d)}")` }} />
            <b>{d.name}</b>
          </button>
        ))}
      </div>
    </div>
  );
}

const STOP_ICONS: Record<StopType, string> = {
  battle: "M3 3l4 1 6 7-2 2-7-6zM21 3l-4 1L8 14l-3-1-1 2 2 1-3 3 2 2 3-3 1 2 2-1-1-3 10-9zM14 14l2-2 3 3 2-1 1 2-2 1 2 2-2 2-2-2-2 1-1-2 1-1z",
  conversation: "M3 4h18v12H11l-5 5v-5H3z",
  reward: "M3 10h18v11H3zM2 5h20v4H2zM10.500 5h3v16h-3z",
  shop: "M8 8a4 4 0 0 1 8 0h4l1.500 13h-19L4 8zm2 0h4a2 2 0 0 0-4 0z",
  choice: "M11 22v-8L4 7V3h2l6 7 6-7h2v4l-7 7v8z",
};

function CampaignPart({ ids, at, onPick }: { ids: { id: string; name: string }[]; at: string; onPick: (id: string) => void }) {
  const h = useHub();
  const c = h.snap.rules.campaigns!.list!.find((x) => x.id === at)!;
  const view = h.data.campaigns.find((x) => x.id === at);
  const way = wayOf(c, view);
  const before = way.steps.filter((s) => s.state === "done").length;
  const prizes = (way.next?.rewards ?? []).map((r) => r.reward);
  let first = true;
  return (
    <div className="play-camp">
      <i className="art" style={{ backgroundImage: `url("${c.imageAssetId ? assetUrl(c.imageAssetId) : backingUrl({ scene: "gloom" }, "gloom")}")` }} />
      {ids.length > 1 && <Pills label="Campaigns" list={ids} value={at} onPick={onPick} />}
      <h2 className={c.name.length > 20 ? "long" : undefined}>{c.name}</h2>
      {c.description && <p>{c.description}</p>}
      <div className="play-way" aria-label={`${way.done} of ${way.all} stops done`}>
        <span className="line">
          <Bar part={way.steps.length > 1 ? before / (way.steps.length - 1) : 0} height={6} />
        </span>
        {way.steps.map(({ stop, state }) => {
          const now = state === "open" && first;
          if (now) first = false;
          return (
            <span key={stop.id} className={cx("stop", state, now && "now")}>
              <i>
                <svg width="40" height="40" viewBox="0 0 24 24" fill="currentColor" fillRule="evenodd" aria-hidden>
                  <path d={STOP_ICONS[stop.does.type]} />
                </svg>
              </i>
              <b>{stop.name}</b>
            </span>
          );
        })}
      </div>
      <div className="play-next">
        {prizes[0] && <RewardArt reward={prizes[0]} size={76} />}
        <div>
          <b>{way.next ? `Next: ${way.next.name}` : "You finished this campaign"}</b>
          <span>{way.next ? (prizes.length ? `${way.next.does.type === "battle" ? "Win to earn" : "Brings you"} ${rewardsText(h, prizes)}` : "") : "You can play it again from its map."}</span>
        </div>
      </div>
    </div>
  );
}

