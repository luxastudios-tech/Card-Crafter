// Tournaments, drawn like the tabs: the ones to enter with their prizes,
// and the one being played with its bracket or its table.
import { useState, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { PlayerDeck } from "../player/api";
import { formatDate } from "../components/ui";
import { priceText } from "../progression/goals";
import { ordinal, roundName, tournamentText } from "../progression/tournaments";
import type { PairingView, TournamentRules, TournamentView, TournamentsState } from "../progression/tournamentTypes";
import { ArtBox, cx, Go, Me, Medal, Panel, Pills, rewardsText, sceneFor, useDeckPicture } from "./bits";
import { useHub } from "./context";
import { rewardArt } from "./goods";
import { HubPage } from "./HubPage";

const pictureOf = (t: TournamentRules) => (t.imageAssetId ? assetUrl(t.imageAssetId) : sceneFor(t.id));

/** "1st", "2nd to 4th", with what each place gets. */
function placesOf(t: TournamentRules) {
  let from = 0;
  return [...(t.prizes ?? [])]
    .filter((p) => p.rewards.length)
    .sort((a, b) => a.place - b.place)
    .map((p) => {
      const first = from + 1;
      from = p.place;
      return { place: p.place, name: first >= p.place ? ordinal(p.place) : `${ordinal(first)} to ${ordinal(p.place)}`, rewards: p.rewards };
    });
}

function Prizes({ cup, won }: { cup: TournamentRules; won?: number }) {
  const h = useHub();
  const places = placesOf(cup);
  // The first prize that reaches down to the player's place.
  const mine = won === undefined ? undefined : places.find((p) => won <= p.place);
  if (!places.length) return null;
  return (
    <ul className="cup-prizes" aria-label="Prizes">
      {places.map((p) => (
        <li key={p.place} className={p === mine ? "mine" : undefined}>
          <b>{p.name}</b>
          <ArtBox art={rewardArt(p.rewards[0], h.snap)} w={56} h={60} />
          <span>{rewardsText(h, p.rewards)}</span>
        </li>
      ))}
    </ul>
  );
}

/** The tournaments to enter, and how earlier ones went. */
export function CupChoices({ list, history, busy, onEnter }: { list: TournamentRules[]; history: TournamentsState["history"]; busy?: boolean; /** Missing: only to look at. */ onEnter?: (id: string) => void }) {
  const h = useHub();
  const [id, setId] = useState(h.pageAt);
  const cur = list.find((t) => t.id === id) ?? list[0];
  if (!cur)
    return (
      <HubPage title="Tournaments">
        <p className="hub-text hub-nothing">This game has no tournaments.</p>
      </HubPage>
    );
  return (
    <HubPage title="Tournaments">
      <div className="hub-split">
        <div className="hub-side events cup-side">
          <div className={cx("cup-list", list.length > 3 && "hub-scroll many")} role="group" aria-label="Tournaments">
            {list.map((t) => (
              <button key={t.id} type="button" className="hub-mode" aria-pressed={t.id === cur.id} onClick={() => setId(t.id)}>
                <i className="art" style={{ backgroundImage: `url("${pictureOf(t)}")` }} />
                <span className="cap">
                  <b>{t.name}</b>
                  <em>{t.entry?.amount ? `Costs ${priceText(h.snap.rules, t.entry)}` : "Free to enter"}</em>
                </span>
              </button>
            ))}
          </div>
          {history.length > 0 && (
            <section className="hub-panel cup-past" aria-label="Past tournaments">
              <h2 className="hub-sec">Past tournaments</h2>
              <ul className="hub-scroll" tabIndex={0} aria-label="Results">
                {history.slice(0, 10).map((x, i) => (
                  <li key={i} className={x.place === 1 ? "first" : undefined}>
                    <b>{ordinal(x.place)}</b>
                    <span>
                      {x.name}
                      <em>
                        of {x.players}, {formatDate(x.at)}
                      </em>
                    </span>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
        <Panel label={cur.name} className="event-panel">
          <div className="event-top">
            <i style={{ backgroundImage: `url("${pictureOf(cur)}")` }} />
            <div>
              <h2 className={cur.name.length > 20 ? "long" : undefined}>{cur.name}</h2>
              {cur.description && <p className="hub-text">{cur.description}</p>}
            </div>
          </div>
          <div className="event-main hub-scroll" tabIndex={0} role="group" aria-label="What to expect">
            <p className="hub-text cup-rules">{tournamentText(cur)}</p>
            {(cur.prizes?.length ?? 0) > 0 && <h3 className="hub-sec">Prizes</h3>}
            <Prizes cup={cur} />
          </div>
          <div className="event-foot">
            <p className="hub-text">{cur.entry?.amount ? `Entering costs ${priceText(h.snap.rules, cur.entry)}.` : "Entry is free."}</p>
            <Go small label={`Enter ${cur.name}`} disabled={busy || !onEnter} onClick={() => onEnter?.(cur.id)} style={{ width: 360, height: 100 }}>
              Enter
            </Go>
          </div>
        </Panel>
      </div>
    </HubPage>
  );
}

const nameOf = (v: TournamentView, i: number | null | undefined) => (i === null || i === undefined ? "Nobody" : i === 0 ? "You" : v.players[i]);

function Pair({ v, p, live, title }: { v: TournamentView; p: PairingView | null; live?: boolean; title?: string }) {
  return (
    <div className={cx("cup-pair", live && "live", !p && "open")}>
      {title && <small>{title}</small>}
      {[0, 1].map((i) => {
        const s = p?.sides[i];
        const over = p?.winner !== undefined;
        return (
          <span key={i} className={cx("seat", s === 0 && "me", over && (p!.winner === s ? "won" : "out"))}>
            <span>{!p ? "?" : s === null ? "No opponent" : nameOf(v, s)}</span>
            {!!p && p.games > 0 && s !== null && <b>{p.wins[i]}</b>}
          </span>
        );
      })}
    </div>
  );
}

function Bracket({ v }: { v: TournamentView }) {
  const first = v.rounds[0]?.length ?? 1;
  return (
    <div className="cup-bracket" role="group" aria-label="Bracket">
      {Array.from({ length: v.roundCount }, (_, r) => {
        const name = roundName(v.format, r, v.roundCount);
        // Rounds nobody reached yet have half as many matches each.
        const round: (PairingView | null)[] = v.rounds[r] ?? Array.from({ length: Math.max(1, first >> r) }, () => null);
        return (
          <section key={r} aria-label={name}>
            <h3 className="hub-sec">{name}</h3>
            <ol>
              {round.map((p, i) => (
                <li key={i}>
                  <Pair v={v} p={p} live={!!v.next && r === v.round && !!p?.sides.includes(0)} />
                </li>
              ))}
            </ol>
          </section>
        );
      })}
    </div>
  );
}

function League({ v }: { v: TournamentView }) {
  return (
    <div className="cup-league">
      <div className="hub-scroll" tabIndex={0} role="group" aria-label="Standings, list">
        <table aria-label="Standings">
          <thead>
            <tr>
              <th />
              <th>Player</th>
              <th>Won</th>
              <th>Lost</th>
              <th>Games</th>
            </tr>
          </thead>
          <tbody>
            {v.standings.map((s) => (
              <tr key={s.entrant} className={s.entrant === 0 ? "me" : undefined}>
                <td>{s.place}</td>
                <td>{nameOf(v, s.entrant)}</td>
                <td>{s.won}</td>
                <td>{s.lost}</td>
                <td>
                  {s.gamesWon}–{s.gamesLost}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <section className="hub-scroll" aria-label="Your matches" tabIndex={0}>
        <h3 className="hub-sec">Your matches</h3>
        {v.rounds.flatMap((round, r) => round.filter((p) => p.sides.includes(0)).map((p) => <Pair key={r} v={v} p={p} title={roundName(v.format, r, v.roundCount)} live={!!v.next && r === v.round} />))}
      </section>
    </div>
  );
}

export interface CupBoardProps {
  v: TournamentView;
  name: string;
  rules?: TournamentRules;
  busy: boolean;
  /** The decks to choose from; missing: the tournament has its own cards. */
  decks?: { list: PlayerDeck[]; at: string; onPick: (id: string) => void; second?: ReactNode };
  ready: boolean;
  /** Drafting, or building the deck for it. */
  cards?: ReactNode;
  drafting: boolean;
  onPlay: () => void;
  onLeave: () => void;
  /** After the last match. */
  onDone: () => void;
  over?: ReactNode;
}

export function CupBoard({ v, name, rules, busy, decks, ready, cards, drafting, onPlay, onLeave, onDone, over }: CupBoardProps) {
  const h = useHub();
  const picture = useDeckPicture();
  // The deck comes first where there is one to build.
  const [picked, setPart] = useState<"cards" | "board" | null>(null);
  const part = !cards ? "board" : drafting ? "cards" : (picked ?? (ready ? "board" : "cards"));
  const n = v.next;
  const rival = n && nameOf(v, n.rival);
  const face = rival && h.snap.aiOpponents?.find((o) => o.name === rival)?.data?.iconAssetId;
  const won = v.place === 1;
  const prize = rules && v.place !== undefined ? placesOf(rules).find((p) => v.place! <= p.place) : undefined;
  return (
    <HubPage
      title={name}
      picture={rules && pictureOf(rules)}
      over={over}
      actions={
        cards && !drafting ? (
          <Pills
            label="Deck or tournament"
            value={part}
            onPick={setPart}
            list={[
              { id: "cards", name: "Your deck" },
              { id: "board", name: v.format === "bracket" ? "Bracket" : "Standings" },
            ]}
          />
        ) : undefined
      }
      flat={part === "cards" ? cards : undefined}
    >
      {part === "board" && (
        <div className="hub-split">
          {v.place !== undefined ? (
            <Panel label="Result" className="cup-now over">
              <span className={cx("cup-place", won && "first")} aria-hidden>
                {ordinal(v.place)}
              </span>
              <h2>{won ? "You won the tournament!" : `You finished ${ordinal(v.place)} of ${v.players.length}.`}</h2>
              {prize ? (
                <div className="cup-got">
                  <p className="hub-text">Your prize</p>
                  {/* Titles have only words. */}
                  <span>
                    {prize.rewards
                      .filter((r) => r.type !== "title")
                      .slice(0, 3)
                      .map((r, i) => (
                        <ArtBox key={i} art={rewardArt(r, h.snap)} w={92} h={110} />
                      ))}
                  </span>
                  <b>{rewardsText(h, prize.rewards)}</b>
                </div>
              ) : (
                <p className="hub-text">No prize this time. The next one is yours to win.</p>
              )}
              <span className="hub-space" />
              <Go small label="Back to the tournaments" disabled={busy} onClick={onDone} style={{ width: "100%", height: 96 }}>
                Go on
              </Go>
            </Panel>
          ) : (
            <Panel label="Your next match" className="cup-now">
              {n && (
                <>
                  <h2>{roundName(v.format, v.round, v.roundCount)}</h2>
                  <div className="cup-versus" aria-label="Next match">
                    <span>
                      <Me size={132} />
                      <b>You</b>
                    </span>
                    <i>{v.bestOf > 1 ? `${n.score[0]} : ${n.score[1]}` : "VS"}</i>
                    <span>
                      <Medal size={132} src={face ? assetUrl(face) : null} letter={rival || "?"} />
                      <b>{rival}</b>
                    </span>
                  </div>
                  {v.bestOf > 1 && (
                    <p className="hub-text">
                      Game {n.game}, best of {v.bestOf}
                    </p>
                  )}
                </>
              )}
              {decks ? (
                <div className="cup-decks" role="group" aria-label="Your deck">
                  <h3 className="hub-sec">Your deck</h3>
                  {decks.list.length ? (
                    <div className="play-decks">
                      {decks.list.map((d) => (
                        <button key={d.id} type="button" className={cx("play-deck", h.data.reports[d.id]?.valid === false && "bad")} aria-pressed={d.id === decks.at} title={d.name} disabled={busy} onClick={() => decks.onPick(d.id)}>
                          <i style={{ backgroundImage: `url("${picture(d)}")` }} />
                          <b>{d.name}</b>
                        </button>
                      ))}
                    </div>
                  ) : (
                    <p className="hub-text">You have no deck yet.</p>
                  )}
                  {decks.second}
                </div>
              ) : (
                <span className="hub-space" />
              )}
              <Go small disabled={busy || !ready} onClick={onPlay} style={{ width: "100%", height: 96 }}>
                {n && n.game > 1 ? `Play game ${n.game}` : "Play the match"}
              </Go>
              <button type="button" className="hub-link" disabled={busy} onClick={onLeave}>
                Leave the tournament
              </button>
            </Panel>
          )}
          <Panel label={v.format === "bracket" ? "The bracket" : "The standings"} className="cup-board">
            {v.format === "bracket" ? <Bracket v={v} /> : <League v={v} />}
            {rules && <Prizes cup={rules} won={v.place} />}
          </Panel>
        </div>
      )}
    </HubPage>
  );
}
