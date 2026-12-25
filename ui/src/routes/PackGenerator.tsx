// The card pack generator: choices on the left, finished packs to choose
// from on the right. Nothing is saved until packs are kept. What it makes
// are ordinary packs, edited on the Card packs screen. See docs/card-packs.md.
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Asset, Card, SetupSnapshot } from "../api/types";
import { Notice, PageHeader } from "../components/ui";
import { FilterEditor } from "../packs/FilterEditor";
import { filterText, hasConditions } from "../packs/filter";
import { MAX_IDEAS, defaultRecipe, generatePacks, type PackIdea, type PackRecipe, type RarityOdds, type ThemeKind } from "../packs/generate";
import { MAX_PACKS, cardRarity, packCardIds, packRules } from "../packs/model";
import { PackArt } from "../packs/PackArt";
import { CardFace } from "../render/CardFace";
import { Check, NumberInput } from "../setup/controls";
import { tagsInUse } from "../setup/tags";
import { useApp } from "../state/AppContext";
import { termFor } from "../table/terms";

const ODDS: Record<RarityOdds, string> = {
  steep: "Rare cards are rare",
  gentle: "Rare cards come up often",
  even: "Every rarity as often",
};

const whole = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));
const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

export function PackGenerator() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [recipe, setRecipe] = useState<PackRecipe | null>(null);
  const [ideas, setIdeas] = useState<PackIdea[]>([]);
  /** Ids of the ideas ticked to keep. */
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [lock, setLock] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [done, setDone] = useState<ReactNode>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<string | null>(null);

  const load = useCallback(async () => {
    const [s, c, a] = await Promise.all([api.getSetup(), api.listCards({}), api.listAssets()]);
    setSnap(s);
    setCards(c);
    setAssets(a);
    setRecipe((r) => r ?? defaultRecipe(s));
  }, []);
  useEffect(() => {
    if (project) load().catch((e) => setError(errorMessage(e)));
  }, [project, load]);

  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const images = useMemo(() => new Set(assets.filter((a) => a.mime.startsWith("image/")).map((a) => a.id)), [assets]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !recipe)
    return (
      <>
        <PageHeader title="Generate card packs" />
        {error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>}
      </>
    );

  const readOnly = project.readOnly;
  const rules = packRules(snap);
  const existing = rules.packs ?? [];
  const room = MAX_PACKS - existing.length;
  const setWord = termFor(snap.rules.terms, "cardSet");
  const set = (patch: Partial<PackRecipe>) => setRecipe({ ...recipe, ...patch });
  const themes = (
    [
      { kind: "element", label: "Elements", has: snap.elements.length > 0 },
      { kind: "tag", label: "Tags", has: tagsInUse(cards, snap).some((t) => t.cards > 0) },
      { kind: "cardType", label: "Card types", has: snap.cardTypes.length > 0 },
      { kind: "keyword", label: "Keywords", has: snap.keywords.length > 0 },
      { kind: "set", label: `${setWord}s`, has: (snap.cardSets ?? []).length > 0 },
    ] satisfies { kind: ThemeKind; label: string; has: boolean }[]
  ).filter((t) => t.has);

  /** Packs not to repeat: the game's own, and ideas that stay on the table. */
  const avoid = (others: PackIdea[]) => [
    ...existing.map((p) => ({ name: p.name, cardIds: packCardIds(p, cards, snap) })),
    ...others.map((i) => ({ name: i.pack.name, cardIds: i.cardIds })),
  ];
  // A game without a kind of theme does not offer it, so it does not count either.
  const usable: PackRecipe = { ...recipe, around: recipe.around.filter((k) => themes.some((t) => t.kind === k)) };

  /** New ideas; ticked ones stay. */
  function generate() {
    if (!snap) return;
    const keep = ideas.filter((i) => picked.has(i.pack.id));
    const wanted = usable.count - keep.length;
    const old = ideas.filter((i) => !picked.has(i.pack.id));
    setDone(null);
    setError(null);
    if (wanted <= 0) {
      setNote("Every idea is ticked. Untick the ones you want replaced, or raise the number of packs.");
      return;
    }
    // Ideas just turned down come back only when there is nothing else.
    const fresh = generatePacks({ ...usable, count: wanted }, cards, snap, images, avoid([...keep, ...old]));
    if (fresh.short && old.length) fresh.ideas.push(...generatePacks({ ...usable, count: wanted - fresh.ideas.length }, cards, snap, images, avoid([...keep, ...fresh.ideas])).ideas);
    const next = [...keep, ...fresh.ideas];
    setIdeas(next);
    if (!next.length) setNote("No pack fits these choices. Lower “Fewest cards to choose from”, allow more cards, or build around something else.");
    else if (next.length < usable.count) setNote(`Only ${plural(next.length, "different pack")} fit${next.length === 1 ? "s" : ""} these choices.`);
    else setNote(null);
  }

  function swap(idea: PackIdea) {
    if (!snap) return;
    const [other] = generatePacks({ ...usable, count: 1 }, cards, snap, images, avoid(ideas)).ideas;
    if (!other) {
      setNote("There is no other pack that fits these choices.");
      return;
    }
    setNote(null);
    setIdeas(ideas.map((i) => (i === idea ? other : i)));
    drop(idea.pack.id);
  }
  const drop = (id: string) => setPicked((p) => new Set([...p].filter((x) => x !== id)));
  const rename = (idea: PackIdea, name: string) => setIdeas(ideas.map((i) => (i === idea ? { ...i, pack: { ...i.pack, name } } : i)));

  async function keep(list: PackIdea[]) {
    setBusy(true);
    setError(null);
    try {
      // Always start from the stored rules so nothing else is changed.
      const fresh = await api.getSetup();
      const packs = packRules(fresh);
      const next = { ...packs, packs: [...(packs.packs ?? []), ...list.map((i) => ({ ...i.pack, name: i.pack.name.trim() }))] };
      if (lock) next.lockedCards = [...new Set([...(packs.lockedCards ?? []), ...list.flatMap((i) => i.cardIds)])];
      await api.saveRules({ ...fresh.rules, packs: next });
      setIdeas([]);
      setPicked(new Set());
      setNote(null);
      setDone(
        <>
          Added {list.map((i) => i.pack.name.trim()).join(", ")}. <Link to={`/packs?pack=${list[0].pack.id}`}>Open in Card packs</Link> to change {list.length === 1 ? "it" : "them"} or try opening {list.length === 1 ? "it" : "one"}.
        </>,
      );
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  const chosen = ideas.filter((i) => picked.has(i.pack.id));
  const unnamed = (list: PackIdea[]) => list.some((i) => !i.pack.name.trim());
  const cannot = (list: PackIdea[]) => busy || readOnly || !list.length || list.length > room || unnamed(list);

  return (
    <>
      <PageHeader
        title="Generate card packs"
        subtitle="Choose what the packs are about, look over the ideas, and keep the ones you like."
        actions={
          <Link to="/packs" className="button-link">
            Back to Card packs
          </Link>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {done && (
        <Notice kind="success" onDismiss={() => setDone(null)}>
          {done}
        </Notice>
      )}
      {!rules.enabled && <Notice>Card packs are off in this game, so players do not see them yet. Turn them on in Card packs.</Notice>}

      <div className="generator pack-generator">
        <section className="panel" aria-label="Pack choices">
          <NumberInput label={`How many packs (1 to ${MAX_IDEAS})`} value={recipe.count} min={1} max={MAX_IDEAS} onChange={(v) => set({ count: whole(v, 1, MAX_IDEAS) })} />
          <fieldset className="stack tight">
            <legend>Build packs around</legend>
            <div className="row wrap">
              {themes.map((t) => (
                <Check
                  key={t.kind}
                  label={t.label}
                  checked={recipe.around.includes(t.kind)}
                  onChange={(on) => set({ around: on ? [...recipe.around, t.kind] : recipe.around.filter((k) => k !== t.kind) })}
                />
              ))}
            </div>
            <Check label="Also mix two of them, such as an element with a tag" checked={recipe.mix} disabled={!usable.around.length} onChange={(mix) => set({ mix })} />
            {!usable.around.length && <p className="small muted">With nothing ticked you get one pack of every card allowed below.</p>}
          </fieldset>
          <details>
            <summary>
              Only use some cards <span className="small muted">({filterText(recipe.only, snap)})</span>
            </summary>
            <FilterEditor label="Cards allowed in the packs" value={recipe.only} cards={cards} snap={snap} onChange={(only) => set({ only })} />
            {hasConditions(recipe.only) && (
              <button type="button" className="link" onClick={() => set({ only: {} })}>
                Allow every card again
              </button>
            )}
          </details>
          <div className="row wrap">
            <NumberInput label="Cards per pack" value={recipe.cardsPerPack} min={1} max={30} onChange={(v) => set({ cardsPerPack: whole(v, 1, 30) })} />
            <NumberInput label="Fewest cards to choose from" value={recipe.minCards} min={1} max={1000} onChange={(v) => set({ minCards: whole(v, 1, 1000) })} />
          </div>
          {snap.rarities.length > 1 && (
            <>
              <label>
                Rarities
                <select value={recipe.odds} onChange={(e) => set({ odds: e.target.value as RarityOdds })}>
                  {Object.entries(ODDS).map(([k, l]) => (
                    <option key={k} value={k}>
                      {l}
                    </option>
                  ))}
                </select>
                <small className="muted">From {snap.rarities[0].name} up to {snap.rarities[snap.rarities.length - 1].name}, in the order of Game setup.</small>
              </label>
              <Check label={`Promise a card better than ${snap.rarities[0].name} in every pack`} checked={recipe.promise} onChange={(promise) => set({ promise })} />
            </>
          )}
          <Check label="Never the same card twice in one pack" checked={recipe.noDuplicates} onChange={(noDuplicates) => set({ noDuplicates })} />
          <Check label="Add matching cards I make later by themselves" checked={recipe.growing} onChange={(growing) => set({ growing })} />
          <Check label="Put a picture from the pack's cards on the front" checked={recipe.pictures} onChange={(pictures) => set({ pictures })} />
          {rules.shop?.enabled && <NumberInput label={`Price in ${rules.shop.currency.name} (empty: not in the shop)`} value={recipe.price} allowEmpty min={0} max={1_000_000} onChange={(v) => set({ price: v === null ? null : whole(v, 0, 1_000_000) })} />}
          <button type="button" className="primary" disabled={!cards.length} onClick={generate}>
            {ideas.length ? (chosen.length ? "Replace the unticked packs" : "Make new packs") : "Make packs"}
          </button>
          {!cards.length && <p className="small muted">This game has no cards yet. Make some first.</p>}
        </section>

        <section className="panel" aria-label="Packs to look over">
          <div className="panel-head">
            <h2>{ideas.length ? plural(ideas.length, "pack") + " to look over" : "Your packs"}</h2>
            {ideas.length > 0 && (
              <div className="actions">
                <button type="button" className="primary" disabled={cannot(chosen)} onClick={() => void keep(chosen)}>
                  Keep ticked ({chosen.length})
                </button>
                <button type="button" disabled={cannot(ideas)} onClick={() => void keep(ideas)}>
                  Keep all
                </button>
                <button
                  type="button"
                  className="danger"
                  disabled={busy}
                  onClick={() => {
                    setIdeas([]);
                    setPicked(new Set());
                    setNote(null);
                  }}
                >
                  Remove all
                </button>
              </div>
            )}
          </div>
          {note && <p role="status">{note}</p>}
          {ideas.length > 0 && (
            <>
              <Check label="Players must pull these cards (takes them out of “Unlocked by default”)" checked={lock} disabled={readOnly} onChange={setLock} />
              {ideas.length > room && <p className="small danger-text">A game can have {MAX_PACKS} packs, so there is room for {room} more.</p>}
              {unnamed(ideas) && <p className="small danger-text">Every pack you keep needs a name.</p>}
            </>
          )}
          {!ideas.length && !note && <p className="muted">Nothing is saved until you keep a pack.</p>}
          <ul className="pack-ideas" aria-label="Pack ideas">
            {ideas.map((i) => (
              <Idea
                key={i.pack.id}
                idea={i}
                snap={snap}
                byId={byId}
                ticked={picked.has(i.pack.id)}
                onTick={(on) => (on ? setPicked(new Set([...picked, i.pack.id])) : drop(i.pack.id))}
                onRename={(name) => rename(i, name)}
                onSwap={() => swap(i)}
                onRemove={() => {
                  setIdeas(ideas.filter((x) => x !== i));
                  drop(i.pack.id);
                }}
                onPreview={setPreview}
              />
            ))}
          </ul>
        </section>
      </div>

      {preview && byId.get(preview) && (
        <div className="pack-overlay" onMouseDown={(e) => e.target === e.currentTarget && setPreview(null)}>
          <CardFace card={byId.get(preview)!} snap={snap} width={280} live />
          <button type="button" onClick={() => setPreview(null)}>
            Close
          </button>
        </div>
      )}
    </>
  );
}

function Idea({
  idea: { pack, theme, cardIds },
  snap,
  byId,
  ticked,
  onTick,
  onRename,
  onSwap,
  onRemove,
  onPreview,
}: {
  idea: PackIdea;
  snap: SetupSnapshot;
  byId: Map<string, Card>;
  ticked: boolean;
  onTick: (on: boolean) => void;
  onRename: (name: string) => void;
  onSwap: () => void;
  onRemove: () => void;
  onPreview: (cardId: string) => void;
}) {
  const inside = cardIds.flatMap((id) => byId.get(id) ?? []);
  const counts = snap.rarities.map((r) => ({ r, n: inside.filter((c) => cardRarity(c, snap) === r.id).length })).filter((x) => x.n > 0);
  const name = pack.name.trim() || theme;
  return (
    <li className={`pack-idea ${ticked ? "ticked" : ""}`} aria-label={name}>
      <PackArt look={pack.look} name={pack.name} imageUrl={pack.look.imageAssetId ? assetUrl(pack.look.imageAssetId) : null} width={150} />
      <Check label="Keep this pack" checked={ticked} onChange={onTick} />
      <label>
        Name
        <input value={pack.name} maxLength={60} onChange={(e) => onRename(e.target.value)} />
      </label>
      <p className="small">{pack.description}</p>
      <p className="small muted">
        {pack.cardsPerPack} per pack, from {plural(inside.length, "card")}
        {counts.length > 0 && `: ${counts.map((x) => `${x.n} ${x.r.name}`).join(", ")}`}
      </p>
      <details>
        <summary className="small">See the cards</summary>
        <ul className="pack-card-list" aria-label={`Cards in ${name}`}>
          {inside.map((c) => (
            <li key={c.id}>
              <button type="button" className="link" onClick={() => onPreview(c.id)}>
                {c.name}
              </button>
            </li>
          ))}
        </ul>
      </details>
      <div className="row">
        <button type="button" onClick={onSwap}>
          Swap
        </button>
        <button type="button" onClick={onRemove}>
          Remove
        </button>
      </div>
    </li>
  );
}
