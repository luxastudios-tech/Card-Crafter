// Profile: who the player is, their icon, table and title, what they have
// reached, and the settings.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { assetUrl } from "../api/client";
import type { FrontAction, PlayerProfile } from "../api/types";
import { SettingsView } from "../frontend/FrontEndShell";
import { actionAvailable, chosenTableLook, collectionEntries, setChosenTableLook } from "../frontend/model";
import { GoalsView } from "../progression/GoalsView";
import { frontFor, hasGoals } from "../progression/goals";
import type { Goal } from "../progression/goalTypes";
import { Bar, Cta, cx, Me, Medal, num, Panel, Pills } from "./bits";
import { useHub } from "./context";
import { backingUrl } from "./scenes";
import { cardPicture, onTrack } from "./ways";
import { keptOut } from "../cards/keptOut";

type Part = "icon" | "outline" | "table" | "title" | "goals" | "settings";

export function Profile({ at, onQuit, corner }: { at?: string; onQuit?: () => void; corner?: ReactNode }) {
  const h = useHub();
  const r = h.snap.rules;
  const on = h.front.profile?.enabled !== false;
  const front = frontFor(r, h.front, h.data.progress);
  const tables = h.front.tableLooks ?? [];
  const titles = titleList(h, front.profile?.titles ?? []);
  const parts = [
    { id: "icon" as const, name: "Player icon", there: on },
    { id: "outline" as const, name: "Outline", there: on && !!r.progression?.looks?.some((l) => l.kind === "outline") },
    { id: "table" as const, name: "Table design", there: tables.length > 0 },
    { id: "title" as const, name: "Title", there: on && titles.length > 0 },
    { id: "goals" as const, name: "Achievements", there: hasGoals(r) },
    { id: "settings" as const, name: "Settings", there: true },
  ].filter((p) => p.there);
  const [part, setPart] = useState<Part>(parts.find((p) => p.id === at)?.id ?? parts[0].id);
  return (
    <>
      <div className="hub-title-row">
        <h1 className="hub-title">Profile</h1>
        <span className="hub-space" />
        <Pills label="Parts of the profile" list={parts} value={part} onPick={setPart} />
      </div>
      <div className="hub-split profile">
        <You />
        <Panel label={parts.find((p) => p.id === part)!.name} className="profile-panel">
          {part === "icon" && <Icons mine={front.profile?.avatarAssetIds ?? []} />}
          {part === "outline" && <Outlines mine={new Set(front.profile?.outlineIds)} />}
          {part === "table" && <Tables open={new Set((front.tableLooks ?? []).map((t) => t.id))} />}
          {part === "title" && (
            <>
              <h2 className="hub-sec">Pick a title</h2>
              <div className="hub-scroll profile-titles">
                {[{ name: "", how: "Only your name" }, ...titles].map((t) => (
                  <button key={t.name} type="button" className={cx(t.locked && "lock")} aria-pressed={(h.profile?.title ?? "") === t.name} onClick={() => (t.locked ? h.say(`${t.name}: ${t.how}`) : void h.saveProfile({ ...me(h.profile), title: t.name || undefined }))}>
                    <b>{t.name || "No title"}</b>
                    <em>{t.how}</em>
                  </button>
                ))}
              </div>
            </>
          )}
          {part === "goals" && h.data.progress && (
            <div className="hub-scroll profile-goals">
              <GoalsView snap={h.snap} cards={h.cards} progress={h.data.progress} />
            </div>
          )}
          {part === "settings" && <Settings onQuit={onQuit} corner={corner} />}
        </Panel>
      </div>
    </>
  );
}

const me = (p: PlayerProfile | null): PlayerProfile => p ?? { name: "" };

function You() {
  const h = useHub();
  const [name, setName] = useState(h.profile?.name ?? "");
  const saved = useRef(h.profile?.name ?? "");
  const latest = useRef(name);
  latest.current = name;
  const keep = () => {
    const n = latest.current.trim();
    if (n === saved.current) return;
    saved.current = n;
    void h.saveProfile({ ...me(h.profile), name: n });
  };
  // Saved when the player moves on, however they do it.
  const keepLater = useRef(keep);
  keepLater.current = keep;
  useEffect(() => () => keepLater.current(), []);
  const s = h.data.stats;
  const t = s?.total;
  const played = t ? t.won + t.lost + t.drawn : 0;
  const v = h.data.progress?.live?.tracks[0];
  const track = v && h.snap.rules.live?.tracks?.find((x) => x.id === v.id);
  const now = track && onTrack(track, v.points);
  const entries = collectionEntries([...h.cards.values()].filter((c) => !keptOut(c, h.snap)).map((c) => c.id), h.data.packs?.cards ?? null);
  const facts: [string, string][] = [
    [num(played), played === 1 ? "match" : "matches"],
    [num(t?.won ?? 0), "won"],
    [played ? `${Math.round(((t?.won ?? 0) / played) * 100)}%` : "0%", "win rate"],
    [num(s?.bestStreak ?? 0), "best streak"],
    [`${num(entries.filter((e) => e.owned).length)}`, `of ${num(entries.length)} cards`],
    [num(h.data.packs?.packsOpened ?? 0), "packs opened"],
  ];
  return (
    <Panel label="You" className="profile-you">
      <span className="face">
        <Me size={250} />
        {now && <b title={`Prizes reached on ${track.name}`}>{now.level}</b>}
      </span>
      {h.front.profile?.enabled !== false && <input aria-label="Your player name" placeholder="Your name" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} onBlur={keep} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />}
      {h.profile?.title && <span className="title">{h.profile.title}</span>}
      {now && (
        <div className="track">
          <span>
            <span>{track.name}</span>
            <span>{now.next ? `${num(v.points)} / ${num(now.need)} points` : `${num(v.points)} points`}</span>
          </span>
          <Bar part={now.part} label={track.name} />
        </div>
      )}
      <dl>
        {facts.map(([n, what]) => (
          <div key={what}>
            <dt>{what}</dt>
            <dd>{n}</dd>
          </div>
        ))}
      </dl>
      <button type="button" className="hub-link" onClick={() => h.open({ type: "stats" })}>
        All statistics
      </button>
    </Panel>
  );
}

function Icons({ mine }: { mine: string[] }) {
  const h = useHub();
  const looks = (h.snap.rules.progression?.looks ?? []).filter((l) => l.kind === "avatar" && l.assetId);
  const free = mine.filter((a) => !looks.some((l) => l.assetId === a));
  const have = new Set(mine);
  const allowed = new Map((h.data.packs?.cards ?? []).map((o) => [o.cardId, o.allowed]));
  const cards = h.front.profile?.cardAvatars === false ? [] : [...h.cards.values()].filter((c) => !keptOut(c, h.snap) && allowed.get(c.id) !== 0 && cardPicture(c, h.snap)).sort((a, b) => a.name.localeCompare(b.name));
  // Cards that share a painting are one choice.
  const faces = [...new Map(cards.map((c) => [cardPicture(c, h.snap), c])).values()];
  const p = me(h.profile);
  const pick = (x: Partial<PlayerProfile>) => void h.saveProfile({ ...p, avatarAssetId: undefined, avatarCardId: undefined, ...x });
  return (
    <>
      <h2 className="hub-sec">Pick your player icon</h2>
      <div className="hub-scroll">
        <div className="profile-icons">
          {free.map((a) => (
            <button key={a} type="button" aria-label="Player icon" aria-pressed={p.avatarAssetId === a} onClick={() => pick({ avatarAssetId: a })}>
              <Medal size={150} src={assetUrl(a)} />
            </button>
          ))}
          {looks.map((l) => {
            const good = h.goods.find((g) => g.buy.type === "look" && g.buy.look === l.id);
            const ok = have.has(l.assetId!);
            return (
              <button key={l.id} type="button" className={ok ? undefined : "lock"} aria-pressed={p.avatarAssetId === l.assetId} onClick={() => (ok ? pick({ avatarAssetId: l.assetId }) : good ? h.buy(good) : h.say(`${l.name}: a reward you can still earn.`))}>
                <Medal size={150} src={assetUrl(l.assetId!)} />
                <b>{l.name}</b>
                <em>{ok ? "Yours" : good ? "In the shop" : "Can be earned"}</em>
              </button>
            );
          })}
        </div>
        {faces.length > 0 && (
          <>
            <h3 className="hub-sec small">Or a card you have</h3>
            <div className="profile-icons small">
              {faces.map((c) => (
                <button key={c.id} type="button" aria-label={c.name} aria-pressed={p.avatarCardId === c.id} onClick={() => pick({ avatarCardId: c.id })}>
                  <Medal size={104} src={cardPicture(c, h.snap)} />
                </button>
              ))}
            </div>
          </>
        )}
      </div>
    </>
  );
}

function Outlines({ mine }: { mine: Set<string> }) {
  const h = useHub();
  const p = me(h.profile);
  const wear = (outlineId?: string) => void h.saveProfile({ ...p, outlineId });
  return (
    <>
      <h2 className="hub-sec">Pick an outline</h2>
      <div className="hub-scroll">
        <div className="profile-icons outlines">
          <button type="button" aria-pressed={!mine.has(p.outlineId ?? "")} onClick={() => wear()}>
            <Me size={136} outline={null} />
            <b>No outline</b>
          </button>
          {(h.snap.rules.progression?.looks ?? [])
            .filter((l) => l.kind === "outline")
            .map((l) => {
              const good = h.goods.find((g) => g.buy.type === "look" && g.buy.look === l.id);
              const ok = mine.has(l.id);
              return (
                <button key={l.id} type="button" className={ok ? undefined : "lock"} aria-pressed={ok && p.outlineId === l.id} onClick={() => (ok ? wear(l.id) : good ? h.buy(good) : h.say(`${l.name}: a reward you can still earn.`))}>
                  <Me size={136} outline={l} />
                  <b>{l.name}</b>
                  <em>{ok ? "Yours" : good ? "In the shop" : "Can be earned"}</em>
                </button>
              );
            })}
        </div>
      </div>
    </>
  );
}

function Tables({ open }: { open: Set<string> }) {
  const h = useHub();
  const looks = h.snap.rules.progression?.looks ?? [];
  const [at, setAt] = useState(() => chosenTableLook(h.gameKey) ?? "");
  const all = [{ id: "", name: "Standard table", table: h.snap.rules.table }, ...(h.front.tableLooks ?? [])];
  const picture = (t: (typeof all)[number]) => {
    const theme = t.table?.theme;
    return theme?.backgroundAssetId || theme?.backgroundScene ? `url("${backingUrl({ imageAssetId: theme.backgroundAssetId, scene: theme.backgroundScene }, "")}")` : undefined;
  };
  const paint = (t: (typeof all)[number]) => ({ backgroundColor: t.table?.theme?.backgroundColor ?? "#17212b", backgroundImage: picture(t) });
  const cur = all.find((t) => t.id === at) ?? all[0];
  const zone = { borderColor: cur.table?.theme?.zoneBorderColor ?? undefined };
  return (
    <>
      <h2 className="hub-sec">Table design</h2>
      <div className="profile-table" style={paint(cur)} role="img" aria-label={`The table ${cur.name}`}>
        <i className="zone a" style={zone} />
        <i className="zone b" style={zone} />
        <span className="you">
          <Me size={96} />
        </span>
        <span className="foe">
          <Medal size={96} letter="?" />
        </span>
        <b>{cur.name}</b>
      </div>
      <div className="hub-scroll profile-tables">
        {all.map((t) => {
          const look = looks.find((l) => l.kind === "table" && l.tableLookId === t.id);
          const good = look && h.goods.find((g) => g.buy.type === "look" && g.buy.look === look.id);
          const ok = !t.id || open.has(t.id);
          return (
            <button
              key={t.id}
              type="button"
              className={ok ? undefined : "lock"}
              aria-pressed={t.id === cur.id}
              aria-label={`${t.name}${ok ? "" : good ? ", in the shop" : ", can be earned"}`}
              style={paint(t)}
              onClick={() => {
                if (!ok) return good ? h.buy(good) : h.say(`${t.name}: a reward you can still earn.`);
                setChosenTableLook(h.gameKey, t.id || null);
                setAt(t.id);
              }}
            >
              <span>{t.name}</span>
            </button>
          );
        })}
      </div>
    </>
  );
}

/** Titles the player has, and the ones goals still give. */
function titleList(h: ReturnType<typeof useHub>, mine: string[]): { name: string; how: string; locked?: boolean }[] {
  const p = h.snap.rules.progression;
  const have = new Set(mine);
  const out = mine.map((name) => ({ name, how: "Yours" }) as { name: string; how: string; locked?: boolean });
  const add = (name: string, how: string) => !have.has(name) && !out.some((t) => t.name === name) && out.push({ name, how, locked: true });
  for (const g of (p?.achievements ?? []) as Goal[]) for (const x of g.rewards ?? []) if (x.type === "title" && !g.secret) add(x.title, `Reach "${g.name}"`);
  for (const g of h.goods) if (g.title) add(g.title, "In the shop");
  for (const t of p?.tournaments ?? []) for (const pr of t.prizes ?? []) for (const x of pr.rewards) if (x.type === "title") add(x.title, `Place well in ${t.name}`);
  return out.filter((t) => t.name);
}

function Settings({ onQuit, corner }: { onQuit?: () => void; corner?: ReactNode }) {
  const h = useHub();
  const more: { label: string; action: FrontAction }[] = [
    { label: "What's new", action: { type: "whatsNew" } as FrontAction },
    { label: "Replays", action: { type: "replays" } as FrontAction },
    { label: "Credits", action: { type: "credits" } as FrontAction },
  ].filter((x) => actionAvailable(x.action, h.snap));
  return (
    <div className="hub-scroll profile-settings">
      <h2 className="hub-sec">Settings</h2>
      <SettingsView front={{ ...h.front, settings: { ...h.front.settings, tableLook: false } }} gameKey={h.gameKey} hasSound={!!h.snap.rules.sound} />
      <h2 className="hub-sec">More</h2>
      <div className="hub-row">
        {more.map((x) => (
          <Cta key={x.label} onClick={() => h.open(x.action)}>
            {x.label}
          </Cta>
        ))}
        {onQuit && <Cta onClick={onQuit}>Quit the game</Cta>}
      </div>
      {corner && <div className="corner">{corner}</div>}
    </div>
  );
}
