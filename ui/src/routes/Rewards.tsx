// The Rewards screen: what players of the published game reach for besides
// cards. Currencies, looks, achievements and quests are part of the game
// rules, so they are published with the game.
import { useCallback, useEffect, useMemo, useState } from "react";
import { Navigate } from "react-router-dom";
import { Unsaved } from "../studio/unsaved";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, Deck, GameRules, SetupSnapshot } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { Notice, PageHeader, Section } from "../components/ui";
import { DeckStyleEditor } from "../progression/DeckStyleEditor";
import { GoalList } from "../progression/GoalEditor";
import { GoalsView } from "../progression/GoalsView";
import { LooksView } from "../progression/LooksView";
import { LOOK_KINDS, MAX_ACTIVE_QUESTS, NO_QUESTS, currencies, hasDeckLooks, hasGoals, hasLooks, hasTournaments, newCurrency, newLook, tidyProgression, usesOf } from "../progression/goals";
import type { GameCurrency, Look, LookKind, ProgressView, ProgressionRules } from "../progression/goalTypes";
import { TournamentList } from "../progression/TournamentEditor";
import { TournamentsPreview } from "../progression/TournamentsView";
import { LookArt } from "../progression/lookArt";
import { Check, ColorInput, NumberInput } from "../setup/controls";
import { useApp } from "../state/AppContext";

type Tab = "achievements" | "quests" | "tournaments" | "looks" | "currencies" | "player";
const TABS: [Tab, string][] = [
  ["achievements", "Achievements"],
  ["quests", "Quests"],
  ["tournaments", "Tournaments"],
  ["looks", "Looks"],
  ["currencies", "Currencies"],
  ["player", "As a player"],
];
const MAX_AMOUNT = 1000000;
const clamp = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

export function Rewards() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [draft, setDraft] = useState<ProgressionRules>({});
  const [tab, setTab] = useState<Tab>("achievements");
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  useAssetsRefresh(setAssets);

  const load = useCallback(async () => {
    const [s, c, a, d] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets(), api.listDecks()]);
    setSnap(s);
    setCards([...c].sort((x, y) => x.name.localeCompare(y.name)));
    setAssets(a);
    setDecks(d);
    setDraft(s.rules.progression ?? {});
  }, []);
  useEffect(() => {
    void load().catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [load]);

  const images = useMemo(() => assets.filter((a) => a.mime.startsWith("image/")), [assets]);
  /** The game with the unsaved changes, for names, checks and previews. */
  const now = useMemo<SetupSnapshot | null>(() => snap && { ...snap, rules: { ...snap.rules, progression: draft } }, [snap, draft]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !now) return <p className="muted">{status?.text ?? "Loading…"}</p>;
  const readOnly = project.readOnly;
  const dirty = JSON.stringify(tidyProgression(draft)) !== JSON.stringify(tidyProgression(snap.rules.progression));
  const set = (patch: Partial<ProgressionRules>) => setDraft({ ...draft, ...patch });
  const rules = now.rules;

  async function save() {
    setBusy(true);
    setStatus(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const fresh = (await api.getSetup()).rules;
      const next: GameRules = { ...fresh, progression: tidyProgression(draft) };
      if (!next.progression) delete next.progression;
      await api.saveRules(next);
      await load();
      setStatus({ kind: "success", text: "Rewards saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  }
  /** Remove a currency or look, unless something would be left pointing at it. */
  const remove = (what: { currency?: string; look?: string }, name: string, then: () => void) => {
    const uses = usesOf(rules, what);
    if (uses.length) setStatus({ kind: "error", text: `"${name}" is still used by ${uses.slice(0, 4).join(", ")}${uses.length > 4 ? " and more" : ""}. Change that first.` });
    else {
      setStatus(null);
      then();
    }
  };
  const goalProps = { snap: now, cards, images, disabled: readOnly };
  const quests = draft.quests ?? NO_QUESTS;

  return (
    <>
      <Unsaved when={dirty} />
      <PageHeader
        title="Rewards"
        subtitle="Give players of your published game something to reach for: achievements, daily and weekly quests, tournaments, looks to unlock and more currencies. All of it works offline and is published with the game."
        actions={
          dirty ? (
            <>
              <button type="button" disabled={busy} onClick={() => setDraft(snap.rules.progression ?? {})}>
                Discard changes
              </button>
              <button type="button" className="primary" disabled={busy || readOnly} onClick={() => void save()}>
                Save changes
              </button>
            </>
          ) : undefined
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}
      <div className="segmented" role="group" aria-label="Rewards sections">
        {TABS.map(([id, label]) => (
          <button key={id} type="button" aria-pressed={tab === id} onClick={() => setTab(id)}>
            {label}
          </button>
        ))}
      </div>
      {tab === "achievements" && (
        <Section title="Achievements">
          <p className="small muted">Goals a player reaches once, such as winning with only cards of one element. Progress counts in the background, and the reward is given at once. Player 1&apos;s matches count.</p>
          <GoalList title="Achievements" word="achievement" goals={draft.achievements ?? []} canBeSecret {...goalProps} onChange={(achievements) => set({ achievements })} />
        </Section>
      )}
      {tab === "quests" && (
        <Section title="Quests">
          <Check label="Players get quests" checked={quests.enabled} disabled={readOnly} onChange={(enabled) => set({ quests: { ...quests, enabled } })} />
          <p className="small muted">Every day and every week a few quests from these lists come up, by the player&apos;s own clock and without the internet. A quest that is not finished in time makes room for the next. New weekly quests come on Monday.</p>
          <div className="row wrap">
            <NumberInput label="Quests a day" value={quests.perDay} min={0} max={MAX_ACTIVE_QUESTS} disabled={readOnly} onChange={(v) => set({ quests: { ...quests, perDay: clamp(v, 0, MAX_ACTIVE_QUESTS) } })} />
            <NumberInput label="Quests a week" value={quests.perWeek} min={0} max={MAX_ACTIVE_QUESTS} disabled={readOnly} onChange={(v) => set({ quests: { ...quests, perWeek: clamp(v, 0, MAX_ACTIVE_QUESTS) } })} />
          </div>
          <h3>Daily quests</h3>
          <GoalList title="Daily quests" word="daily quest" goals={quests.daily ?? []} {...goalProps} onChange={(daily) => set({ quests: { ...quests, daily } })} />
          <h3>Weekly quests</h3>
          <GoalList title="Weekly quests" word="weekly quest" goals={quests.weekly ?? []} {...goalProps} onChange={(weekly) => set({ quests: { ...quests, weekly } })} />
        </Section>
      )}
      {tab === "tournaments" && (
        <Section title="Tournaments">
          <p className="small muted">Brackets and leagues against computer rivals, with the player&apos;s own decks or with cards opened or drafted for the event. Players enter one at a time and can leave and come back between matches.</p>
          <TournamentList list={draft.tournaments ?? []} snap={now} cards={cards} images={images} decks={decks} disabled={readOnly} onChange={(tournaments) => set({ tournaments })} />
        </Section>
      )}
      {tab === "looks" && (
        <>
          <Section title="Looks">
            <p className="small muted">Looks change only how the game looks to their owner. Give one to everyone, sell it, or make it a reward for an achievement or quest.</p>
            <LookEditor rules={rules} images={images} looks={draft.looks ?? []} disabled={readOnly} onChange={(looks) => set({ looks })} onRemove={(l) => remove({ look: l.id }, l.name, () => set({ looks: draft.looks!.filter((x) => x.id !== l.id) }))} />
          </Section>
          {hasDeckLooks(rules) && (
            <Section title="Premade decks">
              <p className="small muted">Dress the decks you publish. Computer opponents show their deck&apos;s look too, and players can change the look of their own copy.</p>
              {decks.length === 0 && <p className="muted">This project has no decks yet.</p>}
              <div className="grid-2">
                {decks
                  .filter((d) => d.kind !== "secondary")
                  .map((d) => (
                    <div key={d.id} className="stack">
                      <h3>{d.name}</h3>
                      <DeckStyleEditor rules={rules} name={d.name} value={draft.deckStyles?.[d.id] ?? {}} disabled={readOnly} onChange={(s) => set({ deckStyles: { ...draft.deckStyles, [d.id]: s } })} />
                    </div>
                  ))}
              </div>
            </Section>
          )}
        </>
      )}
      {tab === "currencies" && (
        <Section title="Currencies">
          <p className="small muted">
            The shop&apos;s own currency is set up under Card packs. Add more here, such as gems that only quests give. Packs, decks and looks can each be priced in any of them, and a match can pay each one a different amount.
          </p>
          <CurrencyEditor list={draft.currencies ?? []} disabled={readOnly} onChange={(list) => set({ currencies: list })} onRemove={(c) => remove({ currency: c.id }, c.currency.name, () => set({ currencies: draft.currencies!.filter((x) => x.id !== c.id) }))} />
        </Section>
      )}
      {tab === "player" && (
        <Section title="As a player">
          {dirty ? (
            <p className="muted">Save your changes to see them as a new player would.</p>
          ) : hasGoals(rules) || hasLooks(rules) || hasTournaments(rules) ? (
            <div className="stack">
              <p className="small muted">What a new player sees today. In Homebrew Player each of these is a section of the game, and a designed front end can open it with a button.</p>
              {hasGoals(rules) && <RewardsPreview page="goals" />}
              {hasLooks(rules) && <RewardsPreview page="looks" />}
              {hasTournaments(rules) && <TournamentsPreview />}
            </div>
          ) : (
            <p className="muted">Add an achievement, a quest, a look or a tournament first.</p>
          )}
        </Section>
      )}
    </>
  );
}

function CurrencyEditor({ list, onChange, onRemove, disabled }: { list: GameCurrency[]; onChange: (l: GameCurrency[]) => void; onRemove: (c: GameCurrency) => void; disabled?: boolean }) {
  return (
    <div className="stack">
      {list.map((c) => {
        const setC = (patch: Partial<GameCurrency["currency"]>) => onChange(list.map((x) => (x.id === c.id ? { ...x, currency: { ...x.currency, ...patch } } : x)));
        const num = (key: "starting" | "perWin" | "perLoss" | "perMatch" | "minTurns", label: string, max: number) => <NumberInput label={label} value={c.currency[key] ?? 0} min={0} max={max} disabled={disabled} onChange={(v) => setC({ [key]: clamp(v, 0, max) })} />;
        return (
          <fieldset key={c.id} className="stack tight" aria-label={c.currency.name || "Currency"}>
            <div className="row wrap">
              <label>
                Name
                <input value={c.currency.name} maxLength={60} disabled={disabled} onChange={(e) => setC({ name: e.target.value })} />
              </label>
              <label>
                Symbol
                <input value={c.currency.icon ?? ""} placeholder="none" maxLength={4} size={5} disabled={disabled} onChange={(e) => setC({ icon: e.target.value })} />
              </label>
              <button type="button" className="danger" disabled={disabled} aria-label={`Delete ${c.currency.name}`} onClick={() => onRemove(c)}>
                Delete
              </button>
            </div>
            <div className="row wrap">
              {num("starting", "A new player has", MAX_AMOUNT)}
              {num("perWin", "Per win", MAX_AMOUNT)}
              {num("perLoss", "Per loss", MAX_AMOUNT)}
              {num("perMatch", "Per finished match", MAX_AMOUNT)}
              {num("minTurns", "Earned from turn", 1000)}
            </div>
            {!c.currency.name.trim() && <p className="small danger-text">The currency needs a name.</p>}
          </fieldset>
        );
      })}
      <div>
        <button type="button" disabled={disabled || list.length >= 20} onClick={() => onChange([...list, newCurrency(list.length)])}>
          Add a currency
        </button>
      </div>
    </div>
  );
}

function LookEditor({ rules, looks, images, onChange, onRemove, disabled }: { rules: GameRules; looks: Look[]; images: Asset[]; onChange: (l: Look[]) => void; onRemove: (l: Look) => void; disabled?: boolean }) {
  const [open, setOpen] = useState<string | null>(null);
  const money = currencies(rules);
  const tables = rules.frontEnd?.tableLooks ?? [];
  const add = (kind: LookKind) => {
    const k = LOOK_KINDS.find((x) => x.kind === kind)!;
    const l = newLook(kind, `${k.one} ${looks.filter((x) => x.kind === kind).length + 1}`);
    if (kind === "table") l.tableLookId = tables[0]?.id;
    onChange([...looks, l]);
    setOpen(l.id);
  };
  const how = (l: Look) => (l.free ? "Everyone has it" : l.price ? "For sale" : "A reward");
  const l = looks.find((x) => x.id === open);
  const edit = (patch: Partial<Look>) => onChange(looks.map((x) => (x.id === open ? { ...x, ...patch } : x)));
  return (
    <div className="stack">
      <label>
        Add a look
        <select value="" disabled={disabled || looks.length >= 300} onChange={(e) => e.target.value && add(e.target.value as LookKind)}>
          <option value="">Choose a kind…</option>
          {LOOK_KINDS.map((k) => (
            <option key={k.kind} value={k.kind} disabled={k.kind === "table" && tables.length === 0}>
              {k.one}
              {k.kind === "table" && tables.length === 0 ? " (add table looks in the Front End tab first)" : ""}
            </option>
          ))}
        </select>
      </label>
      {looks.length > 0 && (
        <ul className="look-grid" aria-label="Looks">
          {looks.map((x) => (
            <li key={x.id}>
              <button type="button" className={`look look-pick${x.id === open ? " open" : ""}`} aria-expanded={x.id === open} onClick={() => setOpen(x.id === open ? null : x.id)}>
                <span className="look-art">
                  <LookArt look={x} defaultBack={rules.table?.cardBackAssetId} />
                </span>
                <strong>{x.name || "No name"}</strong>
                <span className="small muted">
                  {LOOK_KINDS.find((k) => k.kind === x.kind)!.one} · {how(x)}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {l && (
        <fieldset className="stack" aria-label={`Editing ${l.name}`}>
          <p className="small muted">{LOOK_KINDS.find((k) => k.kind === l.kind)!.about}</p>
          <div className="row wrap">
            <label>
              Name
              <input value={l.name} maxLength={60} disabled={disabled} onChange={(e) => edit({ name: e.target.value })} />
            </label>
            {l.kind === "table" ? (
              <label>
                Table design
                <select value={l.tableLookId ?? ""} disabled={disabled} onChange={(e) => edit({ tableLookId: e.target.value })}>
                  {!tables.some((t) => t.id === l.tableLookId) && <option value={l.tableLookId ?? ""}>Choose one…</option>}
                  {tables.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name}
                    </option>
                  ))}
                </select>
              </label>
            ) : (
              <label>
                Picture
                <ImageSelect label="Picture" kind="artwork" value={l.assetId ?? null} images={images} disabled={disabled} onChange={(id) => edit({ assetId: id ?? undefined })} />
              </label>
            )}
            {l.kind !== "table" && l.kind !== "cardBack" && <ColorInput label={l.kind === "sleeve" ? "Edge color" : "Color"} value={l.color} disabled={disabled} onChange={(color) => edit({ color })} />}
          </div>
          <label>
            Description
            <input value={l.description ?? ""} maxLength={300} disabled={disabled} onChange={(e) => edit({ description: e.target.value })} />
          </label>
          <div className="row wrap">
            <label>
              How players get it
              <select
                value={l.free ? "free" : l.price ? "price" : "reward"}
                disabled={disabled}
                onChange={(e) => edit({ free: e.target.value === "free" || undefined, price: e.target.value === "price" ? { ...(money[0]?.id ? { currency: money[0].id } : {}), amount: 100 } : undefined })}
              >
                <option value="reward">Only as a reward</option>
                <option value="price" disabled={money.length === 0}>
                  They buy it{money.length === 0 ? " (the game has no currency yet)" : ""}
                </option>
                <option value="free">Everyone has it</option>
              </select>
            </label>
            {l.price && (
              <>
                <NumberInput label="Price" value={l.price.amount} min={0} max={MAX_AMOUNT} disabled={disabled} onChange={(v) => edit({ price: { ...l.price, amount: clamp(v, 0, MAX_AMOUNT) } })} />
                <label>
                  Paid in
                  <select value={l.price.currency ?? ""} disabled={disabled} onChange={(e) => edit({ price: { amount: l.price!.amount, ...(e.target.value ? { currency: e.target.value } : {}) } })}>
                    {!money.some((m) => m.id === (l.price!.currency ?? "")) && <option value={l.price.currency ?? ""}>A currency that is off</option>}
                    {money.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.name}
                      </option>
                    ))}
                  </select>
                </label>
              </>
            )}
            <button type="button" className="danger" disabled={disabled} onClick={() => onRemove(l)}>
              Delete {l.name}
            </button>
          </div>
          {l.kind === "avatar" && rules.frontEnd?.profile?.enabled === false && <p className="small danger-text">Player profiles are off in the Front End tab, so avatars are not shown.</p>}
          {(l.kind === "cardBack" || l.kind === "avatar" || l.kind === "playmat") && !l.assetId && <p className="small muted">Add a picture; without one a plain look is shown.</p>}
        </fieldset>
      )}
    </div>
  );
}

/** Goals or looks as a new player sees them, from the saved game. */
export function RewardsPreview({ page }: { page: "goals" | "looks" }) {
  const [data, setData] = useState<{ snap: SetupSnapshot; cards: Map<string, Card>; progress: ProgressView } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void Promise.all([api.getSetup(), api.listCards({}), api.sampleProgress()])
      .then(([snap, c, progress]) => setData({ snap, cards: new Map(c.map((x) => [x.id, x])), progress }))
      .catch((e) => setError(errorMessage(e)));
  }, []);
  if (!data) return <p className="muted">{error ?? "Loading…"}</p>;
  return page === "goals" ? <GoalsView {...data} /> : <LooksView rules={data.snap.rules} progress={data.progress} />;
}
