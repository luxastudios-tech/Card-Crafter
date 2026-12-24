// The Card packs screen: turn packs on, decide which cards every player
// starts with, and design each pack (contents, odds and outside look).
// Packs are part of the game rules, so they are published with the game.
import { Unsaved } from "../studio/unsaved";
import { playEvent } from "../audio/player";
import { useCallback, useEffect, useMemo, useState, type CSSProperties } from "react";
import { Link, Navigate, useSearchParams } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Asset, Card, CardPack, CollectionMode, Deck, PackRules, SetupSnapshot } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { ConfirmDialog, Notice, PageHeader, Section } from "../components/ui";
import { PackArt } from "../packs/PackArt";
import { PackOpener } from "../packs/PackOpener";
import { LimitedSettings, tidyLimited, withoutPack } from "../packs/LimitedSettings";
import { FilterEditor } from "../packs/FilterEditor";
import { filterText, tidyFilter } from "../packs/filter";
import { FoilSettings, PackFoils } from "../packs/FoilSettings";
import { NO_EARNING, NO_SHOP, PackPrice, PointsSettings, ShopSettings, tidyEarning, tidyShop } from "../packs/ShopSettings";
import { DEFAULT_RARITY_WEIGHT, MAX_OPEN_AT_ONCE, MAX_PACKS, cardRarity, cardSetId, newPack, packCardIds, packOdds, packRules, percent, rarityLook, simulateFoils, simulateVersions, simulateOpen } from "../packs/model";
import { CraftSettings } from "../progression/CraftSettings";
import { GuaranteeSettings } from "../progression/GuaranteeSettings";
import { tidyCrafting } from "../progression/model";
import { CardFace } from "../render/CardFace";
import { versionCard } from "../render/versions";
import { Check, ColorInput, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { useApp } from "../state/AppContext";
import { termFor } from "../table/terms";

/** The "Cards in this pack" choice for a filter; the others are "" and set ids. */
const BY_FILTER = "filter";

const MODE_TEXT: Record<CollectionMode, string> = {
  unlock: "Pulling a card once unlocks it: decks may use as many copies as the deck rules allow",
  copies: "Each pulled card is one copy: decks may use only the copies a player owns",
};

/** Drop empty optional parts so untouched settings save exactly as before. */
function tidy(p: PackRules): PackRules {
  const out: PackRules = { enabled: p.enabled };
  if (p.collection && p.collection !== "unlock") out.collection = p.collection;
  if (p.lockedCards?.length) out.lockedCards = p.lockedCards;
  if (p.packs?.length) out.packs = p.packs;
  const e = tidyEarning(p.earning);
  if (e) out.earning = e;
  const limited = tidyLimited(p.limited);
  if (limited) out.limited = limited;
  if (p.foils?.length) out.foils = p.foils;
  const shop = tidyShop(p.shop);
  if (shop) out.shop = shop;
  const crafting = tidyCrafting(p.crafting);
  if (crafting) out.crafting = crafting;
  return out;
}


const same = (a: PackRules, b: PackRules) => JSON.stringify(tidy(a)) === JSON.stringify(tidy(b));

/** Search and filter a card list by name, type and rarity. */
function useCardFilter(cards: Card[], snap: SetupSnapshot | null) {
  const [search, setSearch] = useState("");
  const [typeId, setTypeId] = useState("");
  const [rarityId, setRarityId] = useState("");
  const [setId, setSetId] = useState("");
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return cards.filter(
      (c) =>
        (!q || c.name.toLowerCase().includes(q)) &&
        (!typeId || c.cardTypeId === typeId) &&
        (!rarityId || (snap && cardRarity(c, snap) === rarityId)) &&
        (!setId || (snap && cardSetId(c, snap) === setId)),
    );
  }, [cards, snap, search, typeId, rarityId, setId]);
  const sets = snap?.cardSets ?? [];
  const setWord = termFor(snap?.rules.terms, "cardSet");
  const controls = (
    <div className="row wrap">
      <input type="search" aria-label="Search cards" placeholder="Search cards" value={search} onChange={(e) => setSearch(e.target.value)} />
      <select aria-label="Card type" value={typeId} onChange={(e) => setTypeId(e.target.value)}>
        <option value="">All types</option>
        {snap?.cardTypes.map((t) => (
          <option key={t.id} value={t.id}>
            {t.name}
          </option>
        ))}
      </select>
      {snap && snap.rarities.length > 0 && (
        <select aria-label="Rarity" value={rarityId} onChange={(e) => setRarityId(e.target.value)}>
          <option value="">Any rarity</option>
          {snap.rarities.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
      )}
      {sets.length > 0 && (
        <select aria-label={setWord} value={setId} onChange={(e) => setSetId(e.target.value)}>
          <option value="">Any {setWord.toLowerCase()}</option>
          {sets.map((s) => (
            <option key={s.id} value={s.id}>
              {s.name}
            </option>
          ))}
        </select>
      )}
    </div>
  );
  return { shown, controls };
}

export function CardPacks() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [draft, setDraft] = useState<PackRules>({ enabled: false });
  // The pack generator links to a pack it made.
  const [params] = useSearchParams();
  const [selected, setSelected] = useState<string | null>(params.get("pack"));
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [trying, setTrying] = useState<CardPack | null>(null);
  const [tryKey, setTryKey] = useState(0);
  const [tryCount, setTryCount] = useState(1);
  const [deleting, setDeleting] = useState<CardPack | null>(null);
  const [preview, setPreview] = useState<string | null>(null);
  useAssetsRefresh(setAssets);

  const load = useCallback(async (keepDraft = false) => {
    const [s, c, a, d] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets(), Promise.resolve().then(() => api.listDecks()).catch(() => [] as Deck[])]);
    setSnap(s);
    setCards(c);
    setAssets(a);
    setDecks(d);
    if (!keepDraft) setDraft(packRules(s));
    return s;
  }, []);
  useEffect(() => {
    void load().catch((e) => setStatus({ kind: "error", text: errorMessage(e) }));
  }, [load]);

  const packs = draft.packs ?? [];
  useEffect(() => {
    if (!snap) return;
    if (!selected || !packs.some((p) => p.id === selected)) setSelected(packs[0]?.id ?? null);
  }, [snap, packs, selected]);

  const locked = useMemo(() => new Set(draft.lockedCards ?? []), [draft.lockedCards]);
  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const poolOf = useCallback((p: CardPack) => (snap ? packCardIds(p, cards, snap) : p.cards), [snap, cards]);
  const inSomePack = useMemo(() => new Set(packs.flatMap(poolOf)), [packs, poolOf]);
  const pack = packs.find((p) => p.id === selected) ?? null;
  const contents = useCardFilter(cards, snap);
  const unlocks = useCardFilter(cards, snap);
  const images = useMemo(() => assets.filter((a) => a.mime.startsWith("image/")), [assets]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return <p className="muted">{status?.text ?? "Loading…"}</p>;

  const readOnly = project.readOnly;
  const setWord = termFor(snap.rules.terms, "cardSet");
  const saved = packRules(snap);
  const dirty = !same(draft, saved);

  async function save(next: PackRules, message: string) {
    setBusy(true);
    setStatus(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const fresh = await api.getSetup();
      await api.saveRules({ ...fresh.rules, packs: tidy(next) });
      await load(true);
      setStatus({ kind: "success", text: message });
      return true;
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
      return false;
    } finally {
      setBusy(false);
    }
  }

  /** The on/off switch saves at once (it is the same setting as in Game setup). */
  async function setEnabled(on: boolean) {
    if (await save({ ...saved, enabled: on }, on ? "Card packs are on." : "Card packs are off: every card is available to players.")) {
      setDraft({ ...draft, enabled: on });
    }
  }

  const setPacks = (list: CardPack[]) => setDraft({ ...draft, packs: list });
  const setPack = (p: CardPack) => setPacks(packs.map((x) => (x.id === p.id ? p : x)));
  const setLocked = (ids: Set<string>) => setDraft({ ...draft, lockedCards: cards.filter((c) => ids.has(c.id)).map((c) => c.id) });
  const imageUrl = (p: CardPack) => (p.look.imageAssetId && assets.some((a) => a.id === p.look.imageAssetId) ? assetUrl(p.look.imageAssetId) : null);
  const odds = pack ? new Map(packOdds(pack, cards, snap).map((o) => [o.cardId, o])) : new Map();
  const pool = new Set(pack ? poolOf(pack) : []);
  const lockedNowhere = cards.filter((c) => locked.has(c.id) && !inSomePack.has(c.id));

  function addPack() {
    const p = newPack(`Pack ${packs.length + 1}`);
    setPacks([...packs, p]);
    setSelected(p.id);
  }
  function duplicate(p: CardPack) {
    const copy = { ...structuredClone(p), id: newPack().id, name: `${p.name} (copy)`.slice(0, 60) };
    setPacks([...packs, copy]);
    setSelected(copy.id);
  }

  return (
    <>
      <Unsaved when={dirty} />
      <PageHeader
        title="Card packs"
        subtitle="Let players of your published game open packs to unlock cards. Packs are saved with the game rules and published with the game."
        actions={
          dirty ? (
            <>
              <button type="button" onClick={() => setDraft({ ...saved })} disabled={busy}>
                Discard changes
              </button>
              <button type="button" className="primary" disabled={busy || readOnly} onClick={() => void save(draft, "Card packs saved.")}>
                Save changes
              </button>
            </>
          ) : saved.enabled ? (
            <Link to="/pack-test" className="button-link" title="Open every pack as a player of the published game would">
              Test as a player
            </Link>
          ) : undefined
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}

      <section className="panel stack" aria-label="Card pack setting">
        <Check label="Use card packs to unlock cards" checked={saved.enabled} disabled={busy || readOnly} onChange={(on) => void setEnabled(on)} />
        <p className="small muted">
          {saved.enabled
            ? "On: players start with the cards marked “Unlocked by default” and open packs for the rest. In the published game, Packs sits next to Play and Decks, and decks can only use cards the player has. The same switch is under Game setup, Rules."
            : "Off: every card is available, as before. Turn it on to give the published game a Packs screen. The same switch is under Game setup, Rules."}
        </p>
        <label>
          What a pulled card gives
          <select value={draft.collection ?? "unlock"} disabled={readOnly} onChange={(e) => setDraft({ ...draft, collection: e.target.value as CollectionMode })}>
            <option value="unlock">{MODE_TEXT.unlock}</option>
            <option value="copies">{MODE_TEXT.copies}</option>
          </select>
        </label>
        <PointsSettings value={draft.earning ?? NO_EARNING} disabled={readOnly} onChange={(earning) => setDraft({ ...draft, earning })} />
      </section>

      <Section title="Shop">
        <ShopSettings value={draft.shop ?? NO_SHOP} decks={decks} others={snap.rules.progression?.currencies} disabled={readOnly} onChange={(shop) => setDraft({ ...draft, shop })} />
      </Section>

      <div className="grid-2" style={{ gridTemplateColumns: "minmax(220px, 1fr) 3fr" }}>
        <Section
          title="Packs"
          actions={
            <>
              <button type="button" disabled={readOnly || packs.length >= MAX_PACKS} onClick={addPack}>
                New pack
              </button>
              <Link to="/packs/generate" className="button-link" title="Get a few finished packs to choose from">
                Generate packs…
              </Link>
            </>
          }
        >
          {packs.length === 0 ? (
            <p className="muted">No packs yet. Click New pack to make one.</p>
          ) : (
            <ul className="pack-list" aria-label="Packs">
              {packs.map((p, i) => (
                <li key={p.id} className="row">
                  <button type="button" aria-pressed={p.id === selected} onClick={() => setSelected(p.id)}>
                    <span className="pack-swatch" style={{ "--pack-c1": p.look.color, "--pack-c2": p.look.color2 } as CSSProperties} />
                    <span>
                      {p.name || "Unnamed pack"}
                      <br />
                      <span className="small muted">
                        {p.setId ? `${snap.cardSets?.find((s) => s.id === p.setId)?.name ?? "Missing set"}: ` : p.filter ? `${filterText(p.filter, snap)}: ` : ""}
                        {poolOf(p).length} cards · {p.cardsPerPack} per pack
                      </span>
                    </span>
                  </button>
                  <MoveButtons index={i} length={packs.length} label={p.name} disabled={readOnly} onMove={(a, b) => setPacks(moveItem(packs, a, b))} />
                </li>
              ))}
            </ul>
          )}
        </Section>

        {pack ? (
          <div className="stack">
            <Section
              title={pack.name || "Pack"}
              actions={
                <>
                  <select aria-label="Packs to try" value={tryCount} onChange={(e) => setTryCount(Number(e.target.value))}>
                    {Array.from({ length: MAX_OPEN_AT_ONCE }, (_, i) => (
                      <option key={i + 1} value={i + 1}>
                        {i + 1} {i === 0 ? "pack" : "packs"}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    className="primary"
                    disabled={odds.size === 0}
                    title={odds.size === 0 ? "Add cards to the pack first" : "Open this pack here to try it. Nothing is unlocked."}
                    onClick={() => {
                      setTrying(pack);
                      setTryKey((k) => k + 1);
                    }}
                  >
                    Try opening
                  </button>
                  <button type="button" disabled={readOnly} onClick={() => duplicate(pack)}>
                    Duplicate
                  </button>
                  <button type="button" className="danger" disabled={readOnly} onClick={() => setDeleting(pack)}>
                    Delete
                  </button>
                </>
              }
            >
              <div className="row wrap" style={{ alignItems: "flex-start", gap: 24 }}>
                <PackArt look={pack.look} name={pack.name} imageUrl={imageUrl(pack)} width={200} />
                <div className="stack" style={{ flex: 1, minWidth: 260 }}>
                  <div className="row wrap">
                    <label>
                      Name
                      <input value={pack.name} maxLength={60} disabled={readOnly} onChange={(e) => setPack({ ...pack, name: e.target.value })} />
                    </label>
                    <label>
                      Tagline
                      <input value={pack.look.tagline ?? ""} maxLength={60} placeholder="Booster pack" disabled={readOnly} onChange={(e) => setPack({ ...pack, look: { ...pack.look, tagline: e.target.value } })} />
                    </label>
                  </div>
                  <label>
                    Description (shown to players)
                    <input value={pack.description ?? ""} maxLength={200} disabled={readOnly} onChange={(e) => setPack({ ...pack, description: e.target.value })} />
                  </label>
                  <div className="row wrap">
                    <ColorInput label="Color" value={pack.look.color} disabled={readOnly} onChange={(v) => setPack({ ...pack, look: { ...pack.look, color: v } })} />
                    <ColorInput label="Fades to" value={pack.look.color2} disabled={readOnly} onChange={(v) => setPack({ ...pack, look: { ...pack.look, color2: v } })} />
                    <ColorInput label="Text color" value={pack.look.textColor} disabled={readOnly} onChange={(v) => setPack({ ...pack, look: { ...pack.look, textColor: v } })} />
                  </div>
                  <div className="row wrap">
                    <label>
                      Picture
                      <ImageSelect label="Pack picture" value={pack.look.imageAssetId ?? null} images={images} kind="artwork" disabled={readOnly} onChange={(id) => setPack({ ...pack, look: { ...pack.look, imageAssetId: id } })} />
                    </label>
                    <label>
                      Picture fills
                      <select value={pack.look.imageFit} disabled={readOnly} onChange={(e) => setPack({ ...pack, look: { ...pack.look, imageFit: e.target.value as "cover" | "window" } })}>
                        <option value="window">A framed window under the name</option>
                        <option value="cover">The whole front</option>
                      </select>
                    </label>
                    <Check label="Foil shine" checked={pack.look.foil} disabled={readOnly} onChange={(foil) => setPack({ ...pack, look: { ...pack.look, foil } })} />
                  </div>
                  <Check
                    label="Opening effects (sparks, a burst of light, cards glow in their rarity color)"
                    checked={pack.look.effects !== false}
                    disabled={readOnly}
                    onChange={(effects) => setPack({ ...pack, look: { ...pack.look, effects } })}
                  />
                  {pack.look.effects !== false && snap.rarities.length > 0 && (
                    <div className="row wrap" role="group" aria-label="Big reveal for">
                      <span className="small">Big reveal for:</span>
                      {snap.rarities.map((r) => {
                        const on = !!pack.look.specialRarities?.includes(r.id);
                        return (
                          <Check
                            key={r.id}
                            label={r.name}
                            checked={on}
                            disabled={readOnly}
                            onChange={(v) => {
                              const list = (pack.look.specialRarities ?? []).filter((x) => x !== r.id);
                              setPack({ ...pack, look: { ...pack.look, specialRarities: v ? [...list, r.id] : list } });
                            }}
                          />
                        );
                      })}
                    </div>
                  )}
                </div>
              </div>
            </Section>

            <Section title="Cost">
              <PackPrice others={snap.rules.progression?.currencies} pack={pack} earning={draft.earning ?? NO_EARNING} shop={draft.shop ?? NO_SHOP} disabled={readOnly} onChange={setPack} />
            </Section>

            <Section title="Guaranteed pulls">
              <GuaranteeSettings pack={pack} snap={snap} disabled={readOnly} onChange={setPack} inPack={new Set(poolOf(pack).map((id) => (byId.get(id) ? (cardRarity(byId.get(id)!, snap) ?? "") : "")))} />
            </Section>

            <Section title="Foils in this pack">
              <PackFoils
                chance={pack.foilChance ?? 0}
                kinds={pack.foilKinds ?? []}
                all={draft.foils ?? []}
                disabled={readOnly}
                onChange={(foilChance, foilKinds) => {
                  const next: CardPack = { ...pack, foilChance, foilKinds };
                  if (!foilChance) delete next.foilChance;
                  if (!foilKinds.length) delete next.foilKinds;
                  setPack(next);
                }}
              />
            </Section>

            <Section title="What's inside">
              <div className="row wrap">
                <NumberInput label="Cards per pack" value={pack.cardsPerPack} min={1} max={30} disabled={readOnly} onChange={(v) => setPack({ ...pack, cardsPerPack: Math.max(1, Math.min(30, v ?? 1)) })} />
                <Check label="Never the same card twice in one pack" checked={!!pack.noDuplicates} disabled={readOnly} onChange={(noDuplicates) => setPack({ ...pack, noDuplicates })} />
              </div>
              {snap.rarities.length > 0 && (
                <div className="stack">
                  <p className="small muted">
                    How often each rarity comes up, compared with the others (0 means never). A card with no rarity weighs {DEFAULT_RARITY_WEIGHT}.
                  </p>
                  <div className="row wrap" aria-label="Rarity weights">
                    {snap.rarities.map((r) => (
                      <NumberInput
                        key={r.id}
                        label={r.name}
                        value={pack.rarityWeights?.[r.id] ?? DEFAULT_RARITY_WEIGHT}
                        min={0}
                        max={1000}
                        disabled={readOnly}
                        onChange={(v) => {
                          const w = { ...(pack.rarityWeights ?? {}) };
                          const n = Math.max(0, Math.min(1000, v ?? 0));
                          if (n === DEFAULT_RARITY_WEIGHT) delete w[r.id];
                          else w[r.id] = n;
                          setPack({ ...pack, rarityWeights: w });
                        }}
                      />
                    ))}
                  </div>
                </div>
              )}
              <label>
                Cards in this pack
                <select
                  aria-label="Pack contents"
                  value={pack.filter ? BY_FILTER : (pack.setId ?? "")}
                  disabled={readOnly}
                  onChange={(e) => {
                    const next = { ...pack };
                    delete next.setId;
                    delete next.filter;
                    if (e.target.value === BY_FILTER) next.filter = pack.setId ? { setIds: [pack.setId] } : {};
                    else if (e.target.value) next.setId = e.target.value;
                    setPack(next);
                  }}
                >
                  <option value="">Cards I pick from the list below</option>
                  <option value={BY_FILTER}>Every card that fits a filter (elements, tags and more)</option>
                  {(snap.cardSets ?? []).map((s) => (
                    <option key={s.id} value={s.id}>
                      Every card of the {setWord.toLowerCase()} {s.name}
                    </option>
                  ))}
                </select>
              </label>
              {pack.setId && (
                <p className="small muted">
                  The pack draws from every card in this {setWord.toLowerCase()}, so cards you add to it later are in the pack too. Change a card&apos;s {setWord.toLowerCase()} in the
                  card editor.
                </p>
              )}
              {pack.filter && (
                <>
                  <FilterEditor label="Pack filter" value={pack.filter} cards={cards} snap={snap} disabled={readOnly} onChange={(filter) => setPack({ ...pack, filter })} />
                  <p className="small muted">
                    {filterText(pack.filter, snap)}. A card needs one match in every group you use. Cards you make later join the pack by themselves when they fit; untick a card below to leave it out.
                  </p>
                </>
              )}
              {contents.controls}
              <div className="row wrap">
                <span className="muted small">
                  {poolOf(pack).length} of {cards.length} cards can come out of this pack
                </span>
                <span className="spacer" />
                {pack.filter && (
                  <button
                    type="button"
                    disabled={readOnly}
                    title="Keep the cards that fit now as a list you pick by hand"
                    onClick={() => {
                      const next = { ...pack, cards: poolOf(pack) };
                      delete next.filter;
                      setPack(next);
                    }}
                  >
                    Turn into a hand-picked list
                  </button>
                )}
                {!pack.setId && !pack.filter && (
                  <>
                    <button type="button" disabled={readOnly} onClick={() => setPack({ ...pack, cards: [...new Set([...pack.cards, ...contents.shown.map((c) => c.id)])] })}>
                      Add all shown
                    </button>
                    <button type="button" disabled={readOnly} onClick={() => setPack({ ...pack, cards: pack.cards.filter((id) => !contents.shown.some((c) => c.id === id)) })}>
                      Remove all shown
                    </button>
                  </>
                )}
              </div>
              <ul className="pack-card-list" aria-label="Cards in this pack">
                {contents.shown.map((c) => {
                  const inPack = pool.has(c.id);
                  const leftOut = !!pack.filter?.exclude?.includes(c.id);
                  const o = odds.get(c.id);
                  return (
                    <li key={c.id}>
                      <label>
                        <input
                          type="checkbox"
                          checked={inPack}
                          disabled={readOnly || !!pack.setId || (!!pack.filter && !inPack && !leftOut)}
                          aria-label={`${c.name} in this pack`}
                          onChange={(e) => {
                            const others = (list: string[] | undefined) => (list ?? []).filter((x) => x !== c.id);
                            if (pack.filter) setPack({ ...pack, filter: tidyFilter({ ...pack.filter, exclude: e.target.checked ? others(pack.filter.exclude) : [...others(pack.filter.exclude), c.id] }) });
                            else setPack({ ...pack, cards: e.target.checked ? [...pack.cards, c.id] : others(pack.cards) });
                          }}
                        />
                        <button type="button" className="link" onClick={() => setPreview(c.id)}>
                          {c.name}
                        </button>
                      </label>
                      <span className="spacer" />
                      {leftOut && <span className="badge">Left out</span>}
                      {locked.has(c.id) && <span className="badge">Pack only</span>}
                      {inPack && o && <span className="small muted">{percent(o.chance)} each pull</span>}
                    </li>
                  );
                })}
              </ul>
            </Section>
          </div>
        ) : (
          <Section title="Pack">
            <p className="muted">Pick a pack, or make a new one.</p>
          </Section>
        )}
      </div>

      <LimitedSettings value={draft.limited ?? {}} onChange={(limited) => setDraft({ ...draft, limited })} packs={packs} cards={cards} snap={snap} disabled={readOnly} />
      {(saved.limited?.sealed?.enabled || saved.limited?.draft?.enabled) && !dirty && (
        <p className="small">
          <Link to="/limited-test">Try sealed and draft as a player</Link>
        </p>
      )}

      <Section title="Crafting">
        <CraftSettings value={draft.crafting} snap={snap} copies={draft.collection === "copies"} disabled={readOnly} onChange={(crafting) => setDraft({ ...draft, crafting })} />
      </Section>

      <Section title="Foils">
        <FoilSettings
          value={draft.foils ?? []}
          cards={cards}
          snap={snap}
          images={images}
          disabled={readOnly}
          onChange={(foils) => {
            // A deleted kind leaves the packs that listed it.
            const ids = new Set(foils.map((f) => f.id));
            setDraft({
              ...draft,
              foils,
              packs: packs.map((pk) => (pk.foilKinds?.some((k) => !ids.has(k)) ? { ...pk, foilKinds: pk.foilKinds.filter((k) => ids.has(k)) } : pk)),
            });
          }}
        />
      </Section>

      <Section title="Unlocked by default">
        <p className="small muted">
          Ticked cards are in every player's collection from the start. Unticked cards have to be pulled from a pack. You can also set this on each card in the card editor.
        </p>
        {lockedNowhere.length > 0 && (
          <Notice kind="warning">
            {lockedNowhere.length === 1 ? "1 card needs" : `${lockedNowhere.length} cards need`} a pack to unlock but {lockedNowhere.length === 1 ? "is" : "are"} in no pack, so players can never get{" "}
            {lockedNowhere.length === 1 ? "it" : "them"}: {lockedNowhere.slice(0, 8).map((c) => c.name).join(", ")}
            {lockedNowhere.length > 8 ? "…" : ""}
          </Notice>
        )}
        {unlocks.controls}
        <div className="row wrap">
          <span className="muted small">
            {cards.length - cards.filter((c) => locked.has(c.id)).length} of {cards.length} cards unlocked by default
          </span>
          <span className="spacer" />
          <button type="button" disabled={readOnly} onClick={() => setLocked(new Set([...locked].filter((id) => !unlocks.shown.some((c) => c.id === id))))}>
            Unlock all shown
          </button>
          <button type="button" disabled={readOnly} onClick={() => setLocked(new Set([...locked, ...unlocks.shown.map((c) => c.id)]))}>
            Lock all shown
          </button>
        </div>
        <ul className="pack-card-list" aria-label="Cards unlocked by default">
          {unlocks.shown.map((c) => {
            const packsWith = packs.filter((p) => poolOf(p).includes(c.id));
            return (
              <li key={c.id}>
                <label>
                  <input
                    type="checkbox"
                    checked={!locked.has(c.id)}
                    disabled={readOnly}
                    aria-label={`${c.name} unlocked by default`}
                    onChange={(e) => {
                      const next = new Set(locked);
                      if (e.target.checked) next.delete(c.id);
                      else next.add(c.id);
                      setLocked(next);
                    }}
                  />
                  <button type="button" className="link" onClick={() => setPreview(c.id)}>
                    {c.name}
                  </button>
                </label>
                <span className="spacer" />
                <span className="small muted">{packsWith.length > 0 ? `In ${packsWith.map((p) => p.name).join(", ")}` : locked.has(c.id) ? "" : "In no pack"}</span>
                {locked.has(c.id) && packsWith.length === 0 && <span className="badge bad">Can't be pulled</span>}
              </li>
            );
          })}
        </ul>
      </Section>

      {preview && byId.get(preview) && (
        <div className="pack-overlay" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <CardFace card={byId.get(preview)!} snap={snap} width={280} />
          <button type="button" onClick={() => setPreview(null)}>
            Close
          </button>
        </div>
      )}

      {trying && (
        <div className="pack-overlay" role="dialog" aria-label="Try opening a pack">
          <h2>{trying.name}</h2>
          <p className="muted small">A preview: nothing is unlocked. Players open packs in the published game.</p>
          <PackOpener
            onTear={() => playEvent(snap.rules.sound, "packOpen")}
            key={tryKey}
            pack={trying}
            count={tryCount}
            imageUrl={imageUrl(trying)}
            open={async () => {
              const since: Record<string, number> = {};
              return Array.from({ length: tryCount }, () => {
                const ids = simulateOpen(trying, cards, snap, since);
                const shine = simulateFoils(trying, draft.foils ?? [], ids.length);
                const which = simulateVersions(ids, byId);
                return ids.map((cardId, i) => ({ cardId, isNew: locked.has(cardId), foil: shine[i], version: which[i] }));
              });
            }}
            rarityOf={(id, version) => rarityLook(trying, byId.has(id) ? versionCard(byId.get(id)!, version ?? undefined) : undefined, snap)}
            renderCard={(id, foil, version) => (byId.get(id) ? <CardFace card={versionCard(byId.get(id)!, version ?? undefined)} snap={snap} width="100%" foil={foil} /> : null)}
            onDone={() => setTrying(null)}
            onAgain={() => setTryKey((k) => k + 1)}
          />
        </div>
      )}

      {deleting && (
        <ConfirmDialog
          title="Delete pack"
          message={`Delete the pack “${deleting.name}”? Players' cards are kept. This takes effect when you save.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setDeleting(null)}
          onConfirm={() => {
            setDraft({ ...draft, packs: packs.filter((p) => p.id !== deleting.id), limited: withoutPack(draft.limited, deleting.id) });
            setDeleting(null);
          }}
        />
      )}
    </>
  );
}

/** How players get packs: open freely, or earn them by playing matches. */
