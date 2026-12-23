// Editor for the project's game rules document.
import { useEffect, useId, useState } from "react";
import { api, errorMessage } from "../api/client";
import { colorlessName } from "../api/types";
import type { Asset, CombatRules, DeckCardFilter, PoolSettings, DeckRule, DeckRules, LeaderRule, FieldDef, GameRules, Phase, SetupSnapshot, StateCheck, Visibility, WinCondition, Zone, ZoneRole } from "../api/types";
import { Notice } from "../components/ui";
import { Check, MoveButtons, NumberInput, moveItem } from "./controls";
import { slugify } from "./format";
import { ConditionEditor } from "./ConditionEditor";
import { MatchStartEditor, TermsEditor } from "./MatchStartEditor";
import { PaymentEditor, PAYMENT_LABELS } from "./PaymentEditor";
import { RulesSection, RulesSections } from "./RulesSection";
import { SecretPhaseFields } from "./SecretPhaseFields";
import { BoardEditor, boardSummary } from "./BoardEditor";
import { fitTeams, TeamEditor, teamSummary } from "./TeamEditor";
import { CombatEditor, ResourceModesEditor } from "./CombatEditor";
import { TableEditor } from "./TableEditor";
import { ElementDamageEditor } from "./ElementDamageEditor";
import { SecondaryDeckEditor } from "./SecondaryDeckEditor";
import { SoundEditor, soundSummary } from "./SoundEditor";
import { StatesEditor, statesSummary } from "./StatesEditor";
import { MarketsEditor, marketsSummary } from "./MarketsEditor";
import { KnownTagsList } from "./TagsEditor";
import { FormatPartSwitch, FormatsBar } from "./FormatsBar";
import { liveFormat, mainFormatName, rulesFor, setThroughFormat } from "./formats";
import { useUnsaved } from "../studio/unsaved";

const ROLE_LABELS: Record<ZoneRole, string> = { deck: "Deck", hand: "Hand", play: "Play area", discard: "Discard", other: "Other" };
const VIS_LABELS: Record<Visibility, string> = { public: "Everyone", owner: "Owner only", hidden: "Nobody" };

export function RulesEditor({ snap, assets = [], onSaved, disabled }: { snap: SetupSnapshot; assets?: Asset[]; onSaved: () => Promise<void>; disabled?: boolean }) {
  const [base, setBase] = useState<GameRules>(snap.rules);
  // The format whose rules are shown ("" is the main one). The settings below
  // read and change the rules as that format sees them.
  const [picked, setPicked] = useState("");
  const formatId = liveFormat(base, picked);
  const format = base.formats?.find((f) => f.id === formatId);
  const rules = rulesFor(base, formatId);
  const setRules = (next: GameRules | ((r: GameRules) => GameRules)) =>
    setBase((b) => {
      const to = typeof next === "function" ? next(rulesFor(b, formatId)) : next;
      return formatId ? setThroughFormat(b, formatId, to) : to;
    });
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const dirty = JSON.stringify(base) !== JSON.stringify(snap.rules);
  useUnsaved(dirty);
  const set = (patch: Partial<GameRules>) => setRules({ ...rules, ...patch });
  const numberFields: FieldDef[] = [];
  snap.cardTypes.forEach((t) => t.data.fields.forEach((f) => f.kind === "number" && !numberFields.some((x) => x.id === f.id) && numberFields.push(f)));

  async function save() {
    setStatus(null);
    try {
      await api.saveRules(base);
      await onSaved();
      setStatus({ kind: "success", text: "Rules saved." });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    }
  }

  const setZone = (i: number, z: Zone) => set({ zones: rules.zones.map((x, j) => (j === i ? z : x)) });
  const setPhase = (i: number, p: Phase) => set({ phases: rules.phases.map((x, j) => (j === i ? p : x)) });
  const setWin = (i: number, w: WinCondition) => set({ winConditions: rules.winConditions.map((x, j) => (j === i ? w : x)) });
  const autoKey = (oldKey: string, oldName: string, name: string, fallback: string) =>
    oldKey === slugify(oldName, fallback) || oldKey === "" ? slugify(name, fallback) : oldKey;

  // Element costs only matter once the game has elements.
  const showElementCosts = snap.elements.length > 0;
  const sectionIds = ["players", "teams", "start", "turns", "resources", "combat", "zones", "board", "cards", "states", "markets", "winning", "deck", ...(showElementCosts ? ["elementCosts"] : []), "table", "sound"];
  const summaries = rulesSummaries(rules);

  // The parts a format can have its own version of, shown in both places.
  const startingHand = <NumberInput label="Starting hand" value={rules.setup.startingHand} min={0} disabled={disabled} onChange={(v) => set({ setup: { ...rules.setup, startingHand: v ?? 0 } })} />;
  const drawLimits = (
    <>
      <NumberInput label="Cards drawn each turn" value={rules.turn.drawPerTurn} min={0} disabled={disabled} onChange={(v) => set({ turn: { ...rules.turn, drawPerTurn: v ?? 0 } })} />
      <NumberInput label="Maximum hand size" value={rules.turn.maxHandSize} allowEmpty min={0} disabled={disabled} onChange={(v) => set({ turn: { ...rules.turn, maxHandSize: v } })} />
    </>
  );
  const firstPlayer = (
    <>
      <label>
        First player
        <select value={rules.setup.firstPlayer} disabled={disabled} onChange={(e) => set({ setup: { ...rules.setup, firstPlayer: e.target.value as "random" | "choose" } })}>
          <option value="random">Random</option>
          <option value="choose">Players choose</option>
        </select>
      </label>
      <Check label="First player draws on turn one" checked={rules.setup.firstTurnDraw} disabled={disabled} onChange={(firstTurnDraw) => set({ setup: { ...rules.setup, firstTurnDraw } })} />
    </>
  );
  const drawing = (
    <fieldset>
      <legend>Drawing cards</legend>
      <p className="muted small">
        "Cards drawn each turn" is the draw limit: the most cards a player draws for their turn. Cards drawn by card effects never count against it. The draw happens in the draw phase (set under Turn phases and responding).
      </p>
      <div className="row wrap">
        <label>
          How the turn's cards are drawn
          <select aria-label="Draw mode" value={rules.turn.drawMode ?? "automatic"} disabled={disabled} onChange={(e) => set({ turn: { ...rules.turn, drawMode: e.target.value === "manual" ? "manual" : undefined } })}>
            <option value="automatic">Automatically, when the draw phase starts</option>
            <option value="manual">By the player, clicking their deck during the draw phase</option>
          </select>
        </label>
        {rules.turn.drawMode === "manual" && (
          <Check
            label="Draw any cards left when the draw phase ends"
            checked={rules.turn.drawRequired ?? true}
            disabled={disabled}
            onChange={(v) => set({ turn: { ...rules.turn, drawRequired: v ? undefined : false } })}
          />
        )}
      </div>
      <p className="muted small">
        {rules.turn.drawMode === "manual"
          ? `Each turn the active player may draw up to ${rules.turn.drawPerTurn} card${rules.turn.drawPerTurn === 1 ? "" : "s"} from their deck. ${(rules.turn.drawRequired ?? true) ? "Cards they have not drawn are drawn for them when the phase ends." : "Cards they do not draw are skipped."}`
          : `Each turn the active player draws ${rules.turn.drawPerTurn} card${rules.turn.drawPerTurn === 1 ? "" : "s"} on their own; players cannot draw more themselves.`}
      </p>
    </fieldset>
  );
  const turnSettings = (
    <>
      <label>
        Cards are drawn in
        <select aria-label="Draw phase" value={rules.turn.drawPhase ?? ""} disabled={disabled} onChange={(e) => set({ turn: { ...rules.turn, drawPhase: e.target.value || undefined } })}>
          <option value="">The first phase</option>
          {rules.phases.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
      </label>
      <label className="check">
        <input type="checkbox" checked={rules.turn.untapEachTurn ?? true} disabled={disabled} onChange={(e) => set({ turn: { ...rules.turn, untapEachTurn: e.target.checked } })} />
        Tapped cards untap when their controller's turn starts
      </label>
      <label className="check">
        <input
          type="checkbox"
          checked={!!rules.turn.orderTriggers}
          disabled={disabled}
          onChange={(e) => {
            const { orderTriggers: _, ...rest } = rules.turn;
            set({ turn: e.target.checked ? { ...rest, orderTriggers: true } : rest });
          }}
        />
        When several of a player's abilities trigger at once, that player picks the order they resolve in
      </label>
      <label>
        Seconds to answer a decision (0: no limit)
        <input
          type="number"
          min={0}
          max={300}
          aria-label="Seconds to answer a decision"
          value={rules.turn.decisionSeconds ?? 5}
          disabled={disabled}
          onChange={(e) => {
            const n = Math.max(0, Math.min(300, Math.round(Number(e.target.value) || 0)));
            const { decisionSeconds: _, ...rest } = rules.turn;
            set({ turn: n === 5 ? rest : { ...rest, decisionSeconds: n } });
          }}
        />
      </label>
      <p className="muted small">When time runs out, a "you may" is declined, an optional pick is skipped, and anything else is picked at random. The game log says so. The test bench and the table can switch the timer off before a match.</p>
    </>
  );
  const responding = (
    <fieldset>
      <legend>Responding</legend>
      <p className="muted small">
        With responding on, nothing waiting to resolve happens until every player has passed on it. Players respond with cards whose card type has Response speed, and with abilities set to Response speed. Traps are abilities that can be used while the card is face down.
      </p>
      <label className="check">
        <input
          type="checkbox"
          checked={!!rules.turn.responses?.enabled}
          disabled={disabled}
          onChange={(e) => set({ turn: { ...rules.turn, responses: e.target.checked ? { enabled: true, resolve: rules.turn.responses?.resolve, autoPass: rules.turn.responses?.autoPass } : undefined } })}
        />
        Players may respond to each other's actions
      </label>
      {rules.turn.responses?.enabled && (
        <>
          <label>
            Once everyone passes
            <select
              aria-label="Once everyone passes"
              value={rules.turn.responses.resolve ?? "oneAtATime"}
              disabled={disabled}
              onChange={(e) => set({ turn: { ...rules.turn, responses: { ...rules.turn.responses!, resolve: e.target.value as "oneAtATime" | "wholeChain" } } })}
            >
              <option value="oneAtATime">The top item resolves, then players may respond again</option>
              <option value="wholeChain">Everything waiting resolves</option>
            </select>
          </label>
          <label className="check">
            <input
              type="checkbox"
              checked={rules.turn.responses.autoPass ?? true}
              disabled={disabled}
              onChange={(e) => set({ turn: { ...rules.turn, responses: { ...rules.turn.responses!, autoPass: e.target.checked } } })}
            />
            Skip players who have nothing they could respond with (faster, but shows that they have nothing)
          </label>
          <p className="muted small">Tick "Respond before it ends" on a turn phase to let players act at the end of that phase.</p>
        </>
      )}
    </fieldset>
  );
  const winning = (
    <>
      {rules.winConditions.map((w, i) => (
        <div className="row wrap" key={i}>
          <label>
            Condition
            <select
              value={w.type}
              disabled={disabled}
              onChange={(e) => {
                const t = e.target.value as WinCondition["type"];
                const resourceId = snap.resources[0]?.id ?? "";
                const zone = rules.zones.find((z) => z.role === "deck")?.id ?? rules.zones[0]?.id ?? "";
                const play = rules.zones.find((z) => z.role === "play")?.id ?? zone;
                setWin(
                  i,
                  t === "custom"
                    ? { type: t, description: "" }
                    : t === "emptyZoneDraw"
                      ? { type: t, zone }
                      : t === "condition"
                        ? { type: t, result: "win", description: "", condition: { type: "cardCount", zone: play, owner: "self", cardTypeId: null, elementId: null, comparison: "atLeast", count: 5 } }
                        : t === "turnLimit"
                          ? { type: t, turns: 20, resourceId: null }
                          : { type: t, resourceId, value: 0 },
                );
              }}
            >
              <option value="resourceAtOrBelow">A player loses when a resource drops to</option>
              <option value="resourceAtOrAbove">A player wins when a resource reaches</option>
              <option value="emptyZoneDraw">A player loses when they must draw from an empty zone</option>
              <option value="condition">A player wins or loses when a condition is met</option>
              <option value="turnLimit">The match ends after a number of turns</option>
              <option value="custom">Custom (described in words)</option>
            </select>
          </label>
          {w.type === "condition" && (
            <>
              <label>
                The player
                <select aria-label="Win or lose" value={w.result ?? "win"} disabled={disabled} onChange={(e) => setWin(i, { ...w, result: e.target.value as "win" | "lose" })}>
                  <option value="win">wins</option>
                  <option value="lose">loses</option>
                </select>
              </label>
              <label className="grow">
                Reason shown (optional)
                <input value={w.description ?? ""} disabled={disabled} maxLength={200} placeholder="e.g. controls five Dragons" onChange={(e) => setWin(i, { ...w, description: e.target.value })} />
              </label>
              <div className="stack win-condition-tree" style={{ flexBasis: "100%" }}>
                <p className="muted small">Checked for each player after every action, with that player as &quot;you&quot;.</p>
                <ConditionEditor value={w.condition} snap={snap} disabled={disabled} mode="match" onChange={(condition) => setWin(i, { ...w, condition })} />
              </div>
            </>
          )}
          {w.type === "turnLimit" && (
            <>
              <NumberInput label="Turns (every player's turns count)" value={w.turns} min={1} max={1000} disabled={disabled} onChange={(v) => setWin(i, { ...w, turns: v ?? 0 })} />
              <label>
                Then the winner is
                <select aria-label="Turn limit winner" value={w.resourceId ?? ""} disabled={disabled} onChange={(e) => setWin(i, { ...w, resourceId: e.target.value || null })}>
                  <option value="">Nobody (a draw)</option>
                  {snap.resources.map((r) => (
                    <option key={r.id} value={r.id}>
                      The player with the most {r.name}
                    </option>
                  ))}
                </select>
              </label>
            </>
          )}
          {(w.type === "resourceAtOrBelow" || w.type === "resourceAtOrAbove") && (
            <>
              <label>
                Resource
                <select value={w.resourceId} disabled={disabled} onChange={(e) => setWin(i, { ...w, resourceId: e.target.value })}>
                  {!snap.resources.some((r) => r.id === w.resourceId) && <option value={w.resourceId}>Choose…</option>}
                  {snap.resources.map((r) => (
                    <option key={r.id} value={r.id}>
                      {r.name}
                    </option>
                  ))}
                </select>
              </label>
              <NumberInput label="Value" value={w.value} disabled={disabled} onChange={(value) => setWin(i, { ...w, value: value ?? 0 })} />
            </>
          )}
          {w.type === "emptyZoneDraw" && (
            <label>
              Zone
              <select value={w.zone} disabled={disabled} onChange={(e) => setWin(i, { ...w, zone: e.target.value })}>
                {!rules.zones.some((z) => z.id === w.zone) && <option value={w.zone}>Choose…</option>}
                {rules.zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          {w.type === "custom" && (
            <label className="grow">
              Description
              <input value={w.description} disabled={disabled} maxLength={200} onChange={(e) => setWin(i, { ...w, description: e.target.value })} />
            </label>
          )}
          <button type="button" className="link danger-text" disabled={disabled} onClick={() => set({ winConditions: rules.winConditions.filter((_, j) => j !== i) })}>
            Remove
          </button>
        </div>
      ))}
      <div>
        <button type="button" disabled={disabled} onClick={() => set({ winConditions: [...rules.winConditions, { type: "custom", description: "" }] })}>
          Add win condition
        </button>
      </div>
    </>
  );
  const deckRules = (
    <>
      <fieldset>
        <legend>Deck size and copies</legend>
        <div className="row wrap">
          <NumberInput label="Minimum deck size" value={rules.deck.minSize} min={0} disabled={disabled} onChange={(v) => set({ deck: { ...rules.deck, minSize: v ?? 0 } })} />
          <NumberInput label="Maximum deck size" value={rules.deck.maxSize} allowEmpty min={0} disabled={disabled} onChange={(v) => set({ deck: { ...rules.deck, maxSize: v } })} />
          <NumberInput label="Copies of a card" value={rules.deck.maxCopies} allowEmpty min={0} disabled={disabled} onChange={(v) => set({ deck: { ...rules.deck, maxCopies: v } })} />
        </div>
        {snap.rarities.length > 0 && (
          <>
            <p className="small">Copy limit by rarity (blank = use the general limit)</p>
            <div className="row wrap">
              {snap.rarities.map((r) => (
                <NumberInput
                  key={r.id}
                  label={r.name}
                  value={rules.deck.maxCopiesByRarity[r.id] ?? null}
                  allowEmpty
                  min={0}
                  disabled={disabled}
                  onChange={(v) => {
                    const by = { ...rules.deck.maxCopiesByRarity };
                    if (v === null) delete by[r.id];
                    else by[r.id] = v;
                    set({ deck: { ...rules.deck, maxCopiesByRarity: by } });
                  }}
                />
              ))}
            </div>
          </>
        )}
      </fieldset>
      <DeckLimits rules={rules} snap={snap} disabled={disabled} onChange={(deck) => set({ deck })} />
    </>
  );

  const bar = (
    <FormatsBar
      rules={base}
      current={formatId}
      disabled={disabled}
      onPick={setPicked}
      onChange={(r) => {
        setBase(r);
        setStatus(null);
      }}
    />
  );
  const footer = (
    <>
      {status && <Notice kind={status.kind}>{status.text}</Notice>}
      <div className="actions sticky-actions">
        <button className="primary" disabled={disabled || !dirty} onClick={() => void save()}>
          Save rules
        </button>
        <button disabled={disabled || !dirty} onClick={() => setBase(snap.rules)}>
          Discard changes
        </button>
      </div>
    </>
  );

  if (format) {
    const part = { rules: base, format, disabled, onChange: setBase };
    const line = (own: unknown, text: string) => (own ? text : `the same as ${mainFormatName(base)}: ${text}`);
    return (
      <div className="stack">
        {bar}
        <RulesSections ids={["start", "turns", "winning", "deck"]}>
          <RulesSection id="start" title="Starting the match" summary={line(format.setup, `${plural(rules.setup.startingHand, "card")} in the starting hand · ${summaries.start}`)}>
            <FormatPartSwitch {...part} part="setup" what="how the match starts">
              <div className="row wrap">
                {startingHand}
                {firstPlayer}
              </div>
              <MatchStartEditor rules={rules} snap={snap} disabled={disabled} onChange={(setup) => set({ setup })} />
            </FormatPartSwitch>
          </RulesSection>
          <RulesSection id="turns" title="Drawing, turns and responding" summary={line(format.turn, `draw ${rules.turn.drawPerTurn} a turn · responding ${rules.turn.responses?.enabled ? "on" : "off"}`)}>
            <FormatPartSwitch {...part} part="turn" what="drawing, turns and responding">
              <div className="row wrap">{drawLimits}</div>
              {drawing}
              <fieldset className="stack">
                <legend>Turns</legend>
                {turnSettings}
              </fieldset>
              {responding}
            </FormatPartSwitch>
          </RulesSection>
          <RulesSection id="winning" title="How the game is won" summary={line(format.winConditions, summaries.winning)}>
            <FormatPartSwitch {...part} part="winConditions" what="how the game is won">
              {winning}
            </FormatPartSwitch>
          </RulesSection>
          <RulesSection id="deck" title="Deck building" summary={line(format.deck, summaries.deck)}>
            <FormatPartSwitch {...part} part="deck" what="building decks">
              {deckRules}
            </FormatPartSwitch>
          </RulesSection>
        </RulesSections>
        {footer}
      </div>
    );
  }

  return (
    <div className="stack">
      {!snap.rulesConfigured && <Notice kind="info">This project has no game rules yet. Fill these in, or add the demo content to start from an example.</Notice>}
      {bar}

      <RulesSections ids={sectionIds}>
        <RulesSection id="players" title="Players and drawing" summary={summaries.players}>
          <fieldset>
            <legend>Players and turns</legend>
            <div className="row wrap">
              <NumberInput label="Players" value={rules.players} min={1} disabled={disabled} onChange={(v) => set({ players: v ?? 2, ...(rules.teams ? { teams: fitTeams(rules.teams, v ?? 2) } : {}) })} />
              {startingHand}
              {drawLimits}
              {firstPlayer}
            </div>
          </fieldset>

          {drawing}
        </RulesSection>

        <RulesSection id="teams" title="Teams" summary={teamSummary(rules)}>
          <TeamEditor
            rules={rules}
            snap={snap}
            disabled={disabled}
            onChange={(patch) =>
              setRules((r) => {
                const next = { ...r, ...patch };
                if (!next.teams) delete next.teams;
                return next;
              })
            }
          />
        </RulesSection>

        <RulesSection id="start" title="Starting the match" summary={summaries.start}>
          <MatchStartEditor rules={rules} snap={snap} disabled={disabled} onChange={(setup) => set({ setup })} />
        </RulesSection>

        <RulesSection id="turns" title="Turn phases and responding" summary={summaries.turns}>
          <fieldset>
            <legend>Turn phases</legend>
            {rules.phases.map((p, i) => (
              <div className="row wrap" key={i}>
                <label>
                  Name
                  <input value={p.name} maxLength={60} disabled={disabled} onChange={(e) => setPhase(i, { ...p, name: e.target.value, id: autoKey(p.id, p.name, e.target.value, "phase") })} />
                </label>
                <label>
                  Key
                  <input className="mono key-input" value={p.id} maxLength={40} disabled={disabled} onChange={(e) => setPhase(i, { ...p, id: e.target.value })} />
                </label>
                <label className="grow">
                  Description
                  <input value={p.description} maxLength={200} disabled={disabled} onChange={(e) => setPhase(i, { ...p, description: e.target.value })} />
                </label>
                {rules.turn.responses?.enabled && (
                  <label className="check" title="Before this phase ends, the other players may respond">
                    <input type="checkbox" aria-label={`Respond before ${p.name} ends`} checked={!!p.responseWindow} disabled={disabled} onChange={(e) => setPhase(i, { ...p, responseWindow: e.target.checked || undefined })} />
                    Respond before it ends
                  </label>
                )}
                {rules.phases.length > 1 && (
                  <label>
                    On the first turn
                    <select
                      aria-label={`${p.name} on the first turn`}
                      value={p.skipFirstTurn ?? ""}
                      disabled={disabled}
                      onChange={(e) => {
                        const next = { ...p, skipFirstTurn: (e.target.value || undefined) as Phase["skipFirstTurn"] };
                        if (!next.skipFirstTurn) delete next.skipFirstTurn;
                        setPhase(i, next);
                      }}
                    >
                      <option value="">Happens as usual</option>
                      <option value="firstPlayer">Skipped on the first player&apos;s first turn</option>
                      <option value="everyPlayer">Skipped on each player&apos;s first turn</option>
                    </select>
                  </label>
                )}
                <SecretPhaseFields phase={p} snap={snap} disabled={disabled} onChange={(next) => setPhase(i, next)} />
                <MoveButtons index={i} length={rules.phases.length} onMove={(a, b) => set({ phases: moveItem(rules.phases, a, b) })} label={`phase ${p.name}`} disabled={disabled} />
                <button type="button" className="link danger-text" disabled={disabled} onClick={() => set({ phases: rules.phases.filter((_, j) => j !== i) })}>
                  Remove
                </button>
              </div>
            ))}
            <div>
              <button type="button" disabled={disabled} onClick={() => set({ phases: [...rules.phases, { id: `phase_${rules.phases.length + 1}`, name: `Phase ${rules.phases.length + 1}`, description: "" }] })}>
                Add phase
              </button>
            </div>
            {turnSettings}
          </fieldset>

          {responding}
        </RulesSection>

        <RulesSection id="resources" title="Resources in matches" summary={summaries.resources}>
          <ResourceModesEditor
            rules={rules}
            snap={snap}
            disabled={disabled}
            onChange={(resourceModes) =>
              setRules((r) => {
                const next = { ...r, resourceModes };
                if (!resourceModes) delete next.resourceModes;
                return next;
              })
            }
          />
        </RulesSection>

        <RulesSection id="combat" title="Combat" summary={summaries.combat}>
          <CombatEditor
            rules={rules}
            snap={snap}
            disabled={disabled}
            onChange={(combat) =>
              setRules((r) => {
                const next = { ...r, combat };
                if (!combat) delete next.combat;
                return next;
              })
            }
            onAddCheck={(field) =>
              setRules((r) => ({ ...r, stateChecks: [...(r.stateChecks ?? []), { description: "", field, atOrBelow: 0, moveTo: r.zones.find((z) => z.role === "discard")?.id ?? "" }] }))
            }
          />
        </RulesSection>

        <RulesSection id="zones" title="Zones" summary={summaries.zones}>
          <p className="muted small">The places cards can be. Each player gets their own copy of a zone unless it is shared.</p>
          <table className="table compact">
            <thead>
              <tr>
                <th>Name</th>
                <th>Key</th>
                <th>Role</th>
                <th>Who can see cards</th>
                <th>Max cards</th>
                <th>Options</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {rules.zones.map((z, i) => (
                <tr key={i}>
                  <td>
                    <input aria-label="Zone name" value={z.name} disabled={disabled} maxLength={60} onChange={(e) => setZone(i, { ...z, name: e.target.value, id: autoKey(z.id, z.name, e.target.value, "zone") })} />
                  </td>
                  <td>
                    <input aria-label="Zone key" className="mono key-input" value={z.id} disabled={disabled} maxLength={40} onChange={(e) => setZone(i, { ...z, id: e.target.value })} />
                  </td>
                  <td>
                    <select aria-label="Zone role" value={z.role} disabled={disabled} onChange={(e) => setZone(i, { ...z, role: e.target.value as ZoneRole })}>
                      {(Object.keys(ROLE_LABELS) as ZoneRole[]).map((r) => (
                        <option key={r} value={r}>
                          {ROLE_LABELS[r]}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <select aria-label="Zone visibility" value={z.visibility} disabled={disabled} onChange={(e) => setZone(i, { ...z, visibility: e.target.value as Visibility })}>
                      {(Object.keys(VIS_LABELS) as Visibility[]).map((r) => (
                        <option key={r} value={r}>
                          {VIS_LABELS[r]}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <input aria-label="Zone max cards" type="number" className="narrow" min={0} value={z.maxCards ?? ""} placeholder="None" disabled={disabled} onChange={(e) => setZone(i, { ...z, maxCards: e.target.value === "" ? null : Number(e.target.value) })} />
                  </td>
                  <td>
                    <Check label="Ordered" checked={z.ordered} disabled={disabled} onChange={(ordered) => setZone(i, { ...z, ordered })} />
                    <Check label="Shared" checked={z.shared} disabled={disabled} onChange={(shared) => setZone(i, { ...z, shared })} />
                  </td>
                  <td className="nowrap">
                    <MoveButtons index={i} length={rules.zones.length} onMove={(a, b) => set({ zones: moveItem(rules.zones, a, b) })} label={`zone ${z.name}`} disabled={disabled} />
                    <button type="button" className="link danger-text" disabled={disabled} onClick={() => set({ zones: rules.zones.filter((_, j) => j !== i) })}>
                      Remove
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <div>
            <button
              type="button"
              disabled={disabled}
              onClick={() => set({ zones: [...rules.zones, { id: `zone_${rules.zones.length + 1}`, name: `Zone ${rules.zones.length + 1}`, role: "other", visibility: "public", ordered: false, shared: false, maxCards: null }] })}
            >
              Add zone
            </button>
          </div>
        </RulesSection>

        <RulesSection id="board" title="Lanes and grid" summary={boardSummary(rules)}>
          <BoardEditor
            rules={rules}
            snap={snap}
            disabled={disabled}
            onChange={(board) =>
              setRules((r) => {
                const next = { ...r, board };
                if (!board) delete next.board;
                return next;
              })
            }
          />
        </RulesSection>

        <RulesSection id="cards" title="Card states and checks" summary={summaries.cards}>
          <fieldset>
            <legend>Tokens</legend>
            <Check
              label="Tokens cease to exist when they leave play"
              checked={!!rules.tokensVanish}
              disabled={disabled}
              onChange={(v) => {
                const next: GameRules = { ...rules, tokensVanish: v };
                if (!v) delete next.tokensVanish;
                setRules(next);
              }}
            />
            <p className="muted small">Off: a token that leaves play stays in the zone it went to (a hand or a discard pile), like a card.</p>
          </fieldset>
          <fieldset>
            <legend>Face-down cards</legend>
            <Check
              label="Cards can be played face down"
              checked={rules.faceDown?.enabled ?? true}
              disabled={disabled}
              onChange={(enabled) => set({ faceDown: { enabled, reveal: rules.faceDown?.reveal ?? true } })}
            />
            {(rules.faceDown?.enabled ?? true) ? (
              <>
                <p className="muted small">Each card type says whether its cards are played face up (the default), face down, or as the player chooses. A keyword can change that for the cards that have it.</p>
                <Check
                  label="Players may reveal (turn face up) their own face-down cards on their turn"
                  checked={rules.faceDown?.reveal ?? true}
                  disabled={disabled}
                  onChange={(reveal) => set({ faceDown: { enabled: true, reveal } })}
                />
                {!(rules.faceDown?.reveal ?? true) && <p className="muted small">Only abilities turn face-down cards face up, such as one that can be used while face down.</p>}
              </>
            ) : (
              <p className="muted small">Every card is played face up, whatever its card type or keywords say.</p>
            )}
          </fieldset>

          <TermsEditor
            terms={rules.terms}
            disabled={disabled}
            onChange={(terms) =>
              setRules((r) => {
                const next = { ...r, terms };
                if (!terms) delete next.terms;
                return next;
              })
            }
          />

          <fieldset>
            <legend>Checks after every action</legend>
            <p className="muted small">For example, Units with no Health left are destroyed. The match checks these after each action and each ability.</p>
            {(rules.stateChecks ?? []).map((c, i) => {
              const checks = rules.stateChecks ?? [];
              const setCheck = (patch: Partial<StateCheck>) => set({ stateChecks: checks.map((x, j) => (j === i ? { ...x, ...patch } : x)) });
              return (
                <div className="row wrap" key={i}>
                  <label>
                    When a card&apos;s
                    <select aria-label="Checked field" value={c.field} disabled={disabled} onChange={(e) => setCheck({ field: e.target.value })}>
                      {!numberFields.some((f) => f.id === c.field) && <option value={c.field}>{c.field || "Choose…"}</option>}
                      {numberFields.map((f) => (
                        <option key={f.id} value={f.id}>
                          {f.label}
                        </option>
                      ))}
                    </select>
                  </label>
                  <NumberInput label="is at or below" value={c.atOrBelow} disabled={disabled} onChange={(v) => setCheck({ atOrBelow: v ?? 0 })} />
                  <label>
                    it moves to
                    <select aria-label="Move to zone" value={c.moveTo} disabled={disabled} onChange={(e) => setCheck({ moveTo: e.target.value })}>
                      {!rules.zones.some((z) => z.id === c.moveTo) && <option value={c.moveTo}>{c.moveTo || "Choose…"}</option>}
                      {rules.zones.map((z) => (
                        <option key={z.id} value={z.id}>
                          {z.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="grow">
                    Description
                    <input value={c.description} maxLength={200} disabled={disabled} onChange={(e) => setCheck({ description: e.target.value })} />
                  </label>
                  <button type="button" className="link danger-text" disabled={disabled} onClick={() => set({ stateChecks: checks.filter((_, j) => j !== i) })}>
                    Remove
                  </button>
                </div>
              );
            })}
            <div>
              <button
                type="button"
                disabled={disabled}
                onClick={() =>
                  set({
                    stateChecks: [
                      ...(rules.stateChecks ?? []),
                      { description: "", field: numberFields[0]?.id ?? "", atOrBelow: 0, moveTo: rules.zones.find((z) => z.role === "discard")?.id ?? rules.zones[0]?.id ?? "" },
                    ],
                  })
                }
              >
                Add check
              </button>
            </div>
          </fieldset>
          <ElementDamageEditor value={rules.elementDamage ?? []} snap={snap} disabled={disabled} onChange={(elementDamage) => set({ elementDamage: elementDamage.length ? elementDamage : undefined })} />
        </RulesSection>

        <RulesSection id="states" title="Match states" summary={statesSummary(rules)}>
          <StatesEditor
            rules={rules}
            snap={snap}
            disabled={disabled}
            onChange={(states) =>
              setRules((r) => {
                const next = { ...r, states };
                if (!states) delete next.states;
                return next;
              })
            }
          />
        </RulesSection>

        <RulesSection id="markets" title="Markets" summary={marketsSummary(rules)}>
          <MarketsEditor
            rules={rules}
            snap={snap}
            disabled={disabled}
            onChange={(patch) =>
              setRules((r) => {
                const next = { ...r, ...patch };
                if (!next.markets) delete next.markets;
                return next;
              })
            }
          />
        </RulesSection>

        <RulesSection id="winning" title="How the game is won" summary={summaries.winning}>
          {winning}
        </RulesSection>

        <RulesSection id="deck" title="Deck building" summary={summaries.deck}>
          {deckRules}
          <fieldset>
            <legend>Card packs</legend>
            <Check
              label="Use card packs to unlock cards"
              checked={!!rules.packs?.enabled}
              disabled={disabled}
              onChange={(on) => {
                const packs = { ...(rules.packs ?? {}), enabled: on };
                const next: GameRules = { ...rules, packs };
                // Off with nothing else set: leave the rules as they were.
                if (!on && Object.keys(packs).length === 1) delete next.packs;
                setRules(next);
              }}
            />
            <p className="small muted">
              Players of the published game open packs to unlock cards, and build decks only from cards they have. Design the packs and choose the starting cards under{" "}
              <a href="#/packs">Card packs</a>, which has the same switch.
            </p>
          </fieldset>
        </RulesSection>

        {showElementCosts && (
          <RulesSection id="elementCosts" title="Element costs" summary={summaries.elementCosts}>
            <p className="muted small">The default way element costs (a cost field with an amount per element) are paid. Each card type can choose its own way instead.</p>
            <PaymentEditor value={rules.elementPayment} snap={snap} disabled={disabled} onChange={(elementPayment) => set({ elementPayment })} />
            <ColorlessPoolEditor rules={rules} snap={snap} disabled={disabled} onChange={(colorlessPool) => setRules((r) => { const next = { ...r, colorlessPool }; if (!colorlessPool) delete next.colorlessPool; return next; })} />
          </RulesSection>
        )}

        <RulesSection id="table" title="Table" summary={summaries.table}>
          <TableEditor rules={rules} snap={snap} assets={assets} disabled={disabled} onChange={(table) => setRules((r) => { const next = { ...r, table }; if (!table) delete next.table; return next; })} />
        </RulesSection>

        <RulesSection id="sound" title="Sound and music" summary={summaries.sound}>
          <SoundEditor value={rules.sound} assets={assets} disabled={disabled} onChange={(sound) => setRules((r) => { const next = { ...r, sound }; if (!sound) delete next.sound; return next; })} />
        </RulesSection>
      </RulesSections>

      {footer}
    </div>
  );
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** One line per rules section, describing its settings while it is closed. */
export function rulesSummaries(rules: GameRules): Record<string, string> {
  const s = rules.setup;
  const t = rules.turn;
  const start: string[] = [s.mulligan ? `up to ${plural(s.mulligan.max, "mulligan")}` : "no mulligans"];
  if (s.laterPlayerCards || Object.keys(s.laterPlayerResources ?? {}).length) start.push("bonus for going second");
  if (s.openingDeals?.length) start.push(plural(s.openingDeals.length, "opening deal"));
  const phaseNames = rules.phases.map((p) => p.name || p.id);
  const phases = phaseNames.length === 0 ? "no phases" : phaseNames.length > 5 ? `${phaseNames.slice(0, 5).join(" › ")} › …` : phaseNames.join(" › ");
  const deck: string[] = [rules.deck.maxSize === null || rules.deck.maxSize === undefined ? `${rules.deck.minSize}+ cards` : rules.deck.minSize === rules.deck.maxSize ? `${rules.deck.minSize} cards` : `${rules.deck.minSize}–${rules.deck.maxSize} cards`];
  if (rules.deck.maxCopies !== null && rules.deck.maxCopies !== undefined) deck.push(`up to ${rules.deck.maxCopies} ${rules.deck.maxCopies === 1 ? "copy" : "copies"} of a card`);
  if (rules.deck.custom?.length) deck.push(plural(rules.deck.custom.length, "custom rule"));
  if (rules.deck.leader) deck.push(`${rules.deck.leader.label.trim() || "Leader"} card`);
  if (rules.deck.secondary) deck.push(`${rules.deck.secondary.label.trim() || "Secondary"} deck`);
  if (rules.packs?.enabled) deck.push("card packs");
  const checks = rules.stateChecks?.length ?? 0;
  const modes = Object.values(rules.resourceModes ?? {});
  const off = modes.filter((m) => m === "off").length;
  const demo = modes.filter((m) => m === "demo").length;
  const resources = [off ? `${off} off` : "", demo ? `${demo} on demo settings` : ""].filter(Boolean);
  const combat: CombatRules = rules.combat ?? { attackCards: true, attackPlayers: true, blocking: true };
  const attackWords = combat.attackCards && combat.attackPlayers ? "attack creatures and players" : combat.attackPlayers ? "attack only players" : combat.attackCards ? "attack only creatures" : "no attacks";
  return {
    resources: resources.length ? resources.join(" · ") : "all on",
    combat: `${combat.system ? "combat system · " : ""}${attackWords} · blocking ${combat.blocking ? "on" : "off"}`,
    players: `${plural(rules.players, "player")} · ${s.startingHand}-card hand · draw ${t.drawPerTurn} a turn${t.drawMode === "manual" ? " by hand" : ""}`,
    start: start.join(" · "),
    turns: `${phases} · responding ${t.responses?.enabled ? "on" : "off"}`,
    zones: plural(rules.zones.length, "zone"),
    cards: `face-down play ${(rules.faceDown?.enabled ?? true) ? "on" : "off"} · ${checks === 0 ? "no checks" : plural(checks, "check")} after actions${rules.terms ? " · own words" : ""}`,
    winning: rules.winConditions.length === 0 ? "nothing set" : plural(rules.winConditions.length, "way") + " to end the match",
    deck: deck.join(" · "),
    elementCosts: rules.elementPayment ? PAYMENT_LABELS[rules.elementPayment.method] : "spend from element pools",
    table: rules.table ? "custom look" : "default look",
    sound: soundSummary(rules.sound),
  };
}

/** Drop empty optional deck settings so an untouched rule set stays unchanged. */
function tidyDeck(d: DeckRules): DeckRules {
  const out = { ...d };
  if (!out.allowedElements?.length) delete out.allowedElements;
  if (out.maxElements === null || out.maxElements === undefined) delete out.maxElements;
  if (!out.custom?.length) delete out.custom;
  if (!out.leader) delete out.leader;
  if (!out.secondary) delete out.secondary;
  return out;
}

/** Drop empty optional leader settings. */
function tidyLeader(l: LeaderRule): LeaderRule {
  const out: LeaderRule = { ...l };
  const e = { ...(out.eligible ?? {}) };
  if (!e.cardTypeIds?.length) delete e.cardTypeIds;
  if (!e.rarityIds?.length) delete e.rarityIds;
  if (!e.tags?.length) delete e.tags;
  if (Object.keys(e).length) out.eligible = e;
  else delete out.eligible;
  if (!out.startZone) delete out.startZone;
  if (!out.startZone) delete out.playableFromStart;
  if (!out.startZone) delete out.stays;
  if (out.stays) delete out.playableFromStart;
  if (!out.alwaysAllowedElements?.length) delete out.alwaysAllowedElements;
  for (const k of ["countsTowardSize", "playableFromStart", "stays", "matchElements", "onlyElementCosts", "leaderStats"] as const) if (!out[k]) delete out[k];
  if (!out.matchElements) {
    delete out.onlyElementCosts;
    delete out.alwaysAllowedElements;
  }
  return out;
}

/** A comma-separated list, committed when the field loses focus. */
function ListInput({ label, value, disabled, onChange }: { label: string; value: string[]; disabled?: boolean; onChange: (v: string[]) => void }) {
  const [text, setText] = useState(value.join(", "));
  useEffect(() => setText(value.join(", ")), [value.join("\u0000")]);
  const commit = () => onChange([...new Set(text.split(",").map((t) => t.trim()).filter((t) => t.length > 0).map((t) => t.slice(0, 40)))]);
  return (
    <label>
      {label}
      <input value={text} disabled={disabled} placeholder="e.g. Legendary" onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && commit()} />
    </label>
  );
}

/** Toggle `id` in a list. */
const toggle = (list: string[] | undefined, id: string, on: boolean) => (on ? [...(list ?? []).filter((x) => x !== id), id] : (list ?? []).filter((x) => x !== id));

function LeaderEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (l: LeaderRule | undefined) => void }) {
  const l = rules.deck.leader;
  const label = l?.label.trim() || "Leader";
  const set = (patch: Partial<LeaderRule>) => l && onChange(tidyLeader({ ...l, ...patch }));
  const eligible = l?.eligible ?? {};
  return (
    <div className="stack leader-rule" data-testid="leader-rule">
      <Check label="Each deck has a leader card (like a commander)" checked={!!l} disabled={disabled} onChange={(on) => onChange(on ? { label: "Leader" } : undefined)} />
      {l && (
        <>
          <div className="row wrap">
            <label>
              Name for the leader
              <input value={l.label} maxLength={40} disabled={disabled} placeholder="Leader" onChange={(e) => onChange({ ...l, label: e.target.value })} />
            </label>
            <label>
              The {label} starts the match in
              <select value={l.startZone ?? ""} disabled={disabled} onChange={(e) => set({ startZone: e.target.value })}>
                <option value="">the hand</option>
                {rules.zones
                  .filter((z) => z.role !== "hand" && z.role !== "deck")
                  .map((z) => (
                    <option key={z.id} value={z.id}>
                      {z.name}
                    </option>
                  ))}
              </select>
            </label>
          </div>
          <div className="row wrap">
            {!!l.startZone && !l.stays && <Check label={`Can be played from there`} checked={!!l.playableFromStart} disabled={disabled} onChange={(v) => set({ playableFromStart: v })} />}
            {!!l.startZone && <Check label={`Never leaves that zone`} checked={!!l.stays} disabled={disabled} onChange={(v) => set({ stays: v, playableFromStart: v ? false : l.playableFromStart })} />}
            <Check label="Counts toward the deck size" checked={!!l.countsTowardSize} disabled={disabled} onChange={(v) => set({ countsTowardSize: v })} />
          </div>
          {l.stays && <p className="muted small indent">Effects can't move the {label} out of it, and it can't be played. Its triggered abilities about other cards work there when they say “Works while this card is in” that zone.</p>}
          <Check label={`Leaders can set player stats`} checked={!!l.leaderStats} disabled={disabled} onChange={(v) => set({ leaderStats: v })} />
          <p className="muted small indent">
            {l.leaderStats
              ? `Each card can turn on its own ${label} stats in the card editor: starting and per-turn resources (like Health and Mana), hand size, draws per turn, starting cards and deck limits. Cards that leave it off use the game's normal numbers.`
              : `Off: every ${label} plays with the game's normal numbers and the card editor hides the stats section.`}
          </p>
          <p className="small">Which cards can be the {label} (nothing set = any card)</p>
          <ListInput label="Tags it must have (comma separated)" value={eligible.tags ?? []} disabled={disabled} onChange={(tags) => set({ eligible: { ...eligible, tags } })} />
          <p className="muted small">Tags come from tag fields, or the words of a one-line text field such as a Supertype of “Legendary”.</p>
          {snap.cardTypes.length > 0 && (
            <div className="row wrap" aria-label={`${label} card types`}>
              <span className="small">Card type:</span>
              {snap.cardTypes.map((t) => (
                <Check key={t.id} label={t.name} checked={(eligible.cardTypeIds ?? []).includes(t.id)} disabled={disabled} onChange={(on) => set({ eligible: { ...eligible, cardTypeIds: toggle(eligible.cardTypeIds, t.id, on) } })} />
              ))}
            </div>
          )}
          {snap.rarities.length > 0 && (
            <div className="row wrap" aria-label={`${label} rarities`}>
              <span className="small">Rarity:</span>
              {snap.rarities.map((r) => (
                <Check key={r.id} label={r.name} checked={(eligible.rarityIds ?? []).includes(r.id)} disabled={disabled} onChange={(on) => set({ eligible: { ...eligible, rarityIds: toggle(eligible.rarityIds, r.id, on) } })} />
              ))}
            </div>
          )}
          {snap.elements.length > 0 && (
            <>
              <Check label={`Every card must match the ${label}'s elements`} checked={!!l.matchElements} disabled={disabled} onChange={(v) => set({ matchElements: v })} />
              {l.matchElements && (
                <div className="stack indent">
                  <p className="muted small">A card's elements are its element fields and the elements in its element cost. Cards with no element are always allowed.</p>
                  <Check label="Only check cards that have an elemental cost" checked={!!l.onlyElementCosts} disabled={disabled} onChange={(v) => set({ onlyElementCosts: v })} />
                  <p className="small">Elements always allowed (exceptions)</p>
                  <div className="row wrap" aria-label="Always allowed elements">
                    {snap.elements.map((e) => (
                      <Check key={e.id} label={e.name} checked={(l.alwaysAllowedElements ?? []).includes(e.id)} disabled={disabled} onChange={(on) => set({ alwaysAllowedElements: toggle(l.alwaysAllowedElements, e.id, on) })} />
                    ))}
                  </div>
                </div>
              )}
            </>
          )}
        </>
      )}
    </div>
  );
}

const FILTER_KINDS: { key: keyof DeckCardFilter; label: string }[] = [
  { key: "cardTypeId", label: "Card type" },
  { key: "elementId", label: "Element" },
  { key: "keywordId", label: "Keyword" },
  { key: "rarityId", label: "Rarity" },
  { key: "tag", label: "Tag" },
];

/** Counted deck rules ("at most 3 Spells"): the game's custom rules, and a
 * leader card's own deck rules. */
export function DeckRuleList({ rules: custom, snap, disabled, onChange }: { rules: DeckRule[]; snap: SetupSnapshot; disabled?: boolean; onChange: (r: DeckRule[]) => void }) {
  const setRule = (i: number, r: DeckRule) => onChange(custom.map((x, j) => (j === i ? r : x)));
  return (
    <>
      {custom.map((r, i) => {
        const ors = r.orFilters ?? [];
        const setOrs = (list: DeckCardFilter[]) => {
          const next: DeckRule = { ...r, orFilters: list };
          if (!list.length) delete next.orFilters;
          setRule(i, next);
        };
        return (
          <div className="stack deck-rule" key={i} data-testid="deck-rule">
            <div className="row wrap">
              <label>
                Name
                <input value={r.name} maxLength={60} disabled={disabled} placeholder="e.g. Spells" onChange={(e) => setRule(i, { ...r, name: e.target.value })} />
              </label>
              <FilterPick label="Counts cards by" filter={r.filter} snap={snap} disabled={disabled} onChange={(filter) => setRule(i, { ...r, filter })} />
              {!r.everyCard && (
                <>
                  <NumberInput label="At least" value={r.min ?? null} allowEmpty min={0} disabled={disabled} onChange={(v) => setRule(i, { ...r, min: v })} />
                  <NumberInput label="At most" value={r.max ?? null} allowEmpty min={0} disabled={disabled} onChange={(v) => setRule(i, { ...r, max: v })} />
                </>
              )}
              <button type="button" className="link danger-text" disabled={disabled} onClick={() => onChange(custom.filter((_, j) => j !== i))}>
                Remove
              </button>
            </div>
            {ors.map((f, k) => (
              <div className="row wrap indent" key={k} data-testid="deck-rule-or">
                <FilterPick label="or by" filter={f} snap={snap} disabled={disabled} onChange={(nf) => setOrs(ors.map((x, j) => (j === k ? nf : x)))} />
                <button type="button" className="link danger-text" disabled={disabled} onClick={() => setOrs(ors.filter((_, j) => j !== k))}>
                  Remove
                </button>
              </div>
            ))}
            <div className="row wrap indent">
              <button type="button" className="link" disabled={disabled || ors.length >= 9} onClick={() => setOrs([...ors, { cardTypeId: "" }])}>
                + Or another kind of card
              </button>
              <Check
                label="Every card must be one of these"
                checked={!!r.everyCard}
                disabled={disabled}
                onChange={(on) => {
                  const next: DeckRule = { ...r, everyCard: on || undefined };
                  if (on) {
                    next.min = null;
                    next.max = null;
                  }
                  setRule(i, next);
                }}
              />
            </div>
          </div>
        );
      })}
      <div>
        <button
          type="button"
          disabled={disabled || custom.length >= 30}
          onClick={() => onChange([...custom, { name: "", filter: { cardTypeId: "" }, min: null, max: null }])}
        >
          Add deck rule
        </button>
      </div>
    </>
  );
}

/** One kind of card a deck rule counts: a card type, element, keyword, rarity or tag. */
function FilterPick({ label, filter, snap, disabled, onChange }: { label: string; filter: DeckCardFilter; snap: SetupSnapshot; disabled?: boolean; onChange: (f: DeckCardFilter) => void }) {
  const options = (key: keyof DeckCardFilter) =>
    key === "cardTypeId" ? snap.cardTypes : key === "elementId" ? snap.elements : key === "keywordId" ? snap.keywords : key === "rarityId" ? snap.rarities : [];
  const kind = FILTER_KINDS.find((k) => filter[k.key] !== undefined && filter[k.key] !== null)?.key ?? "cardTypeId";
  const value = filter[kind] ?? "";
  const tagListId = `known-tags-${useId()}`;
  return (
    <>
      <label>
        {label}
        <select value={kind} disabled={disabled} onChange={(e) => onChange({ [e.target.value]: "" })}>
          {FILTER_KINDS.map((k) => (
            <option key={k.key} value={k.key}>
              {k.label}
            </option>
          ))}
        </select>
      </label>
      {kind === "tag" ? (
        <label>
          Tag
          <input value={value} maxLength={40} disabled={disabled} list={tagListId} placeholder="e.g. Raccoon" onChange={(e) => onChange({ tag: e.target.value })} />
          <KnownTagsList id={tagListId} snap={snap} />
        </label>
      ) : (
        <label>
          {FILTER_KINDS.find((k) => k.key === kind)?.label}
          <select value={value} disabled={disabled} onChange={(e) => onChange({ [kind]: e.target.value })}>
            <option value="">Choose…</option>
            {options(kind).map((o) => (
              <option key={o.id} value={o.id}>
                {o.name}
              </option>
            ))}
          </select>
        </label>
      )}
    </>
  );
}

function DeckLimits({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (d: DeckRules) => void }) {
  const deck = rules.deck;
  const allowed = deck.allowedElements ?? [];
  const custom = deck.custom ?? [];
  const change = (patch: Partial<DeckRules>) => onChange(tidyDeck({ ...deck, ...patch }));

  return (
    <>
      {snap.elements.length > 0 && (
        <fieldset>
          <legend>Elements</legend>
          <p className="small">Elements decks may use (none ticked = every element)</p>
          <div className="row wrap">
            {snap.elements.map((e) => (
              <Check
                key={e.id}
                label={e.name}
                checked={allowed.includes(e.id)}
                disabled={disabled}
                onChange={(on) => change({ allowedElements: on ? [...allowed, e.id] : allowed.filter((x) => x !== e.id) })}
              />
            ))}
          </div>
          <div className="row wrap">
            <NumberInput label="Most elements in one deck" value={deck.maxElements ?? null} allowEmpty min={0} disabled={disabled} onChange={(v) => change({ maxElements: v })} />
          </div>
        </fieldset>
      )}
      <fieldset>
        <legend>Custom deck rules</legend>
        <p className="muted small">How many cards of a kind a deck must or may have. The Deck Builder checks decks against these limits.</p>
        <DeckRuleList rules={custom} snap={snap} disabled={disabled} onChange={(custom) => change({ custom })} />
      </fieldset>
      <fieldset>
        <legend>Leader</legend>
        <LeaderEditor rules={rules} snap={snap} disabled={disabled} onChange={(leader) => change({ leader })} />
      </fieldset>
      <fieldset>
        <legend>Second deck</legend>
        <SecondaryDeckEditor rules={rules} snap={snap} disabled={disabled} onChange={(secondary) => change({ secondary })} />
      </fieldset>
    </>
  );
}

/** Each player's colorless pool: points of no element, which pay only the "any element" part of costs. */
function ColorlessPoolEditor({ rules, snap, disabled, onChange }: { rules: GameRules; snap: SetupSnapshot; disabled?: boolean; onChange: (p: PoolSettings | undefined) => void }) {
  const pool: PoolSettings = rules.colorlessPool ?? { starting: 0, max: null };
  const name = colorlessName({ rules });
  const set = (patch: Partial<PoolSettings>) => {
    const next: PoolSettings = { ...pool, ...patch };
    if (!next.emptyAtPhase) delete next.emptyAtPhase;
    onChange(next.starting === 0 && next.max == null && !next.emptyAtPhase ? undefined : next);
  };
  return (
    <fieldset data-testid="colorless-pool">
      <legend>{name} pool</legend>
      <p className="muted small">
        Points of no element. They pay only the &quot;any element&quot; part of a cost, and are spent before the element pools. Abilities fill it with the &quot;Change an element pool&quot; effect and the element {name}; a card with no element that adds &quot;this card&apos;s element&quot; (such as a colorless land) adds {name} too. Rename it under Your game&apos;s words.
      </p>
      <div className="row wrap">
        <NumberInput label="Starting amount" value={pool.starting} min={0} disabled={disabled} onChange={(v) => set({ starting: v ?? 0 })} />
        <NumberInput label="Maximum (blank = none)" value={pool.max} allowEmpty min={0} disabled={disabled} onChange={(max) => set({ max })} />
        <label>
          Empties
          <select aria-label={`${name} pool empties`} value={pool.emptyAtPhase ?? ""} disabled={disabled} onChange={(e) => set({ emptyAtPhase: e.target.value || undefined })}>
            <option value="">Never</option>
            {snap.rules.phases.map((p) => (
              <option key={p.id} value={p.id}>
                At the start of {p.name} (active player)
              </option>
            ))}
          </select>
        </label>
      </div>
    </fieldset>
  );
}
