// Types mirroring the Rust core's serialized structures (camelCase).
import type { Backing } from "../hub/types";
import type { PuzzleView } from "../puzzles/model";
import type { TutorialView } from "../tutorials/model";

import type { CampaignPart, CampaignRules } from "../campaigns/types";
import type { GiftDays, GiftPart, LiveRules } from "../live/types";
import type { Backdrop, BlockMotion, HoverMotion, PressMotion, Scatter, SceneryKind, SpriteSheet, Transition } from "../frontend/motionTypes";
import type { DeckStyle, Money, ProgressionRules } from "../progression/goalTypes";
import type { CraftRules, CraftStatus, GuaranteeStatus, PullGuarantee } from "../progression/types";
import type { Hub, Popups } from "../hub/types";

export interface CoreError {
  code: string;
  message: string;
}

export type Theme = "system" | "light" | "dark" | "homebrew";

export interface RecentProject {
  id: string;
  path: string;
  name: string;
  openedAt: string;
}

export interface AppConfig {
  configVersion: number;
  projectsDirectory: string;
  customEffectsDirectory: string;
  addonLibraryDirectory: string;
  framesDirectory: string;
  recentProjects: RecentProject[];
  ui: {
    theme: Theme;
    window: { width: number; height: number; maximized: boolean };
    /** Missing in settings from before the guide existed; treat as "new". */
    guide?: GuideSettings;
  };
  backups: { onOpen: boolean; keep: number };
}

/** The getting started guide: whether it is offered, open or put away. */
export type GuideStatus = "new" | "active" | "skipped" | "finished";

export interface GuideSettings {
  status: GuideStatus;
  /** The step the guide shows, counted from 0. */
  step: number;
}

export interface ConfigNotice {
  kind: "created_defaults" | "restored_from_backup" | "invalid_file_quarantined" | "field_reset";
  message: string;
}

export interface AppInfo {
  version: string;
  scriptingApiVersion: string;
  databaseSchemaVersion: number;
  projectFormatVersion: number;
  configPath: string;
  logDir: string;
  officialEffectsDir: string;
  startupNotices: ConfigNotice[];
  /** Whether the terms of use in force were agreed to on this computer. */
  termsAccepted: boolean;
}

/** One "I agree". */
export interface TermsAgreement {
  version: string;
  textSha256: string;
  agreedAt: string;
  appVersion: string;
}

/** A text to agree to: Homebrew's terms, or those of a game's creator. */
export interface TermsView {
  title: string;
  version: string;
  text: string;
  textSha256: string;
  /** What the person confirms, one box each. */
  statements: string[];
  /** Only a creator's terms have one. */
  publisherKey?: string;
  /** The agreement to this text, if there is one. */
  agreement: TermsAgreement | null;
  /** The record of agreements was edited or damaged. */
  recordChanged: boolean;
}

/** The terms a creator wrote for players. */
export interface PlayerTermsView {
  text: string;
  /** Why the game can't be published with them. */
  problem: string | null;
}

export interface ProjectSummary {
  id: string;
  name: string;
  description: string;
  path: string;
  modifiedAt: string;
}

export interface ListedProject {
  path: string;
  summary: ProjectSummary | null;
  error: string | null;
}

export interface ProjectOpenReport {
  database: { fromVersion: number; toVersion: number; applied: string[]; preMigrationBackup: string | null };
  recreatedDirs: string[];
  manifestRestoredFromBackup: boolean;
  readOnlyReason: string | null;
  backup: string | null;
  warnings: string[];
}

export interface ProjectView {
  summary: ProjectSummary;
  readOnly: boolean;
  openReport: ProjectOpenReport;
  schemaVersion: number;
  createdAt: string;
  formatVersion: number;
}

export interface Finding {
  severity: "error" | "warning";
  message: string;
}

export interface ValidationReport {
  path: string;
  ok: boolean;
  summary: ProjectSummary | null;
  findings: Finding[];
}

export type AssetKind = "artwork" | "icons" | "backgrounds" | "fonts" | "sounds" | "other";
export const ASSET_KINDS: AssetKind[] = ["artwork", "icons", "backgrounds", "fonts", "sounds", "other"];

export interface Asset {
  id: string;
  kind: AssetKind;
  relativePath: string;
  originalFilename: string;
  sha256: string;
  sizeBytes: number;
  mime: string;
  importedAt: string;
  /** Who made it; missing until the creator writes it down. */
  credit?: AssetCredit;
  /** Set on a picture touched up in the app: the picture it was made from, and how. */
  edited?: { from: string; edits: unknown };
}

/** Who made an asset, where it came from and how it may be used. */
export interface AssetCredit {
  artist?: string;
  source?: string;
  license?: string;
}

export type ImportOutcome = { status: "imported"; asset: Asset } | { status: "duplicate"; existing: Asset };

export interface ImportResult {
  source: string;
  outcome: ImportOutcome | null;
  error: CoreError | null;
}

export interface ScanReport {
  missing: Asset[];
  changed: Asset[];
  untracked: string[];
}

export interface BackupEntry {
  name: string;
  path: string;
  kind: string;
}

export type EffectStatus = "valid" | "incompatible" | "invalid";
export type EffectSource = "official" | "project" | "custom";

export interface DiscoveredEffect {
  source: EffectSource;
  folder: string;
  id: string | null;
  name: string | null;
  version: string | null;
  status: EffectStatus;
  errors: string[];
  active: boolean;
}

export interface EffectRegistry {
  effects: DiscoveredEffect[];
  conflicts: { id: string; folders: string[]; chosen: string; reason: string }[];
}

/** One effect the editor can offer: built-in or Lua. Mirrors effects/library.rs. */
export interface LibraryParam {
  key: string;
  label: string;
  /** integer, number, boolean, text, choice, field, zone, resource, element,
   * keyword, card, cardType, duration, keywordValues or targetRef. */
  kind: string;
  required: boolean;
  default?: unknown;
  min?: number;
  max?: number;
  options?: string[];
  description?: string;
}
export type LibrarySource = "builtin" | "official" | "project" | "custom";
export type EffectKindName = "action" | "condition" | "payment";
export interface LibraryEffect {
  id: string;
  name: string;
  description: string;
  version: string;
  source: LibrarySource;
  kind: EffectKindName;
  targets: "cards" | "players" | "cardsOrPlayers" | "none";
  params: LibraryParam[];
  modifier: boolean;
  author?: string;
}
export interface ExtensionDependency {
  id: string;
  version: string;
  bundled: boolean;
}
export interface EffectWarning {
  effectId: string;
  place: string;
  message: string;
}
export interface EffectReport {
  dependencies: ExtensionDependency[];
  warnings: EffectWarning[];
}

export interface SettingsPatch {
  projectsDirectory?: string;
  customEffectsDirectory?: string;
  addonLibraryDirectory?: string;
  framesDirectory?: string;
  theme?: Theme;
  backupOnOpen?: boolean;
  backupsKeep?: number;
  guide?: GuideSettings;
}

export type RevealTarget = "project" | "projectsDirectory" | "customEffects" | "addonLibrary" | "frames" | "logs" | "config";

// ---------------------------------------------------------------- game setup
// Mirrors crates/cardforge-core/src/setup/model.rs.

export type SetupKind = "cardType" | "element" | "resource" | "keyword" | "requirement" | "rarity" | "template" | "visualEffect" | "aiOpponent" | "cardSet" | "scenario";

export interface SetupItem<D = unknown> {
  id: string;
  kind: SetupKind;
  name: string;
  sortOrder: number;
  isDemo: boolean;
  data: D;
  createdAt: string;
  updatedAt: string;
}

export type FieldKind =
  | "text"
  | "longText"
  | "number"
  | "boolean"
  | "choice"
  | "tags"
  | "image"
  | "element"
  | "keywords"
  | "rarity"
  | "cost"
  | "requirements"
  | "elementCost"
  | "abilities"
  | "xValue"
  | "cardSet";

/** Key of the generic ("any element") amount in an element cost. */
export const ANY_ELEMENT = "any";
/** The game's word for points of no element, which fill the colorless pool (key "any"). */
export const colorlessName = (snap: { rules: { terms?: GameTerms } }) => snap.rules.terms?.colorless?.trim() || "Colorless";
/** A cost change for every element of a cost. */
export const ALL_ELEMENTS = "all";
/** The value of a number field or cost amount that stands for the card's X. */
export const X_VALUE = "X";
export const isX = (v: unknown): boolean => typeof v === "string" && v.trim().toUpperCase() === X_VALUE;

export type XSource = "choose" | "count" | "resource" | "pool";
/** How a card's X is worked out when it is played (a field of the X value kind). */
export interface XRule {
  source?: XSource;
  min?: number | null;
  max?: number | null;
  filter?: CardFilter | null;
  resourceId?: string | null;
  elementId?: string | null;
}
/** "Pay X" in an activated ability's cost. */
export interface XCost {
  resourceId?: string | null;
  elementId?: string | null;
  min?: number | null;
  max?: number | null;
}
/** A keyword's copy limit for decks: copies (none: no limit), or a number value of the keyword. */
export interface DeckCopies {
  copies?: number | null;
  param?: string | null;
}

export interface FieldDef {
  id: string;
  label: string;
  kind: FieldKind;
  required?: boolean;
  default?: unknown;
  help?: string;
  options?: string[];
  multiple?: boolean;
  min?: number | null;
  max?: number | null;
  maxLength?: number | null;
  recommendedLength?: number | null;
}

export interface CardTypeData {
  description: string;
  color: string | null;
  fields: FieldDef[];
  requirementIds: string[];
  restrictions: {
    maxCopiesPerDeck: number | null;
    playZones: string[];
    /** Cards of this type each player may play per turn; missing = no limit. */
    maxPlaysPerTurn?: number | null;
    /** Cards of this type only come up during a match (tokens): not for decks or the collection. */
    keptOut?: boolean;
  };
  templateId?: string | null;
  /** Template the back sides of these cards use unless a card picks one. */
  backTemplateId?: string | null;
  /** How element costs of these cards are paid; missing = the rules' default. */
  elementPayment?: ElementPayment;
  /** Zone a played card moves to after its "when played" abilities resolve. */
  afterPlay?: string;
  /** When cards of this type can be played (with responses on); missing = normal. */
  speed?: Speed;
  /** Face up (missing), face down, or the player's choice. Keywords can change it. */
  playFace?: PlayFace;
  /** Innate abilities every card of this type has. */
  abilities?: Ability[];
  /** Using any activated ability taps the card (it must be untapped). */
  abilitiesTap?: boolean;
  /** Innate keywords: every card of this type has them, but they are not printed. Same format as a Keywords field. */
  keywords?: KeywordEntry[];
  /** Default visual effects for cards of this type. */
  visuals?: TypeVisuals;
}

// ---------------------------------------------------------------- visual effects
// Mirrors crates/cardforge-core/src/setup/visuals.rs.

export type VisualLayerKind = "projectile" | "beam" | "burst" | "ring" | "particles" | "glow" | "shake" | "flash" | "text";
export type VisualEasing = "easeOut" | "easeIn" | "linear" | "bounce";

export interface VisualLayer {
  kind: VisualLayerKind;
  /** Non-travelling layers: on each target (default) or on the source card. */
  at?: "target" | "source";
  color: string;
  color2?: string | null;
  /** Symbol or emoji (the text itself for text layers). */
  glyph?: string;
  imageAssetId?: string | null;
  size: number;
  delayMs: number;
  durationMs: number;
  easing?: VisualEasing;
  count?: number;
  trail?: boolean;
  arc?: boolean;
  spin?: boolean;
  opacity?: number;
}

export interface VisualEffectData {
  description: string;
  layers: VisualLayer[];
}

/** Which visual effect plays at one moment. Nothing set = the default applies; `off` = play nothing. */
export interface VisualSlot {
  effect?: string | null;
  off?: boolean;
  color?: string | null;
  scale?: number | null;
  speed?: number | null;
}

export interface TypeVisuals {
  played?: VisualSlot;
  destroyed?: VisualSlot;
  /** Any action without its own entry. */
  action?: VisualSlot;
  /** Effect id (such as cardforge.damage) -> visual. */
  actions?: Record<string, VisualSlot>;
}

/** A card's own settings, stored in its values under CARD_VISUALS_KEY. */
export interface CardVisuals {
  played?: VisualSlot;
  destroyed?: VisualSlot;
  /** The card's own ability id -> visual played once when that ability is used. */
  abilities?: Record<string, VisualSlot>;
  actions?: Record<string, VisualSlot>;
}

export const CARD_VISUALS_KEY = "$visuals";

/** A keyword a card (or card type) has: its id, or its id with parameter values. */
export type KeywordEntry = string | { id: string; values?: Record<string, unknown> };

export type PlayFace = "up" | "down" | "choice";
export type DrawMode = "automatic" | "manual";
export type CostStyle = "auto" | "repeat" | "number";

/** Normal: on your own turn with nothing waiting. Response: also in response. */
export type Speed = "normal" | "response";

export interface ResponseRules {
  enabled: boolean;
  resolve?: "oneAtATime" | "wholeChain";
  /** Skip players who have nothing they could respond with (default true). */
  autoPass?: boolean;
}

export interface PoolSettings {
  starting: number;
  max: number | null;
  /** Phase id at which the active player's pool empties; missing = never. */
  emptyAtPhase?: string;
}

export interface ElementData {
  description: string;
  color: string;
  iconAssetId: string | null;
  relations: Record<string, string>;
  pool?: PoolSettings;
  backingResourceId?: string;
}

export type ElementPayment =
  | { method: "pool"; autoTap?: boolean }
  | { method: "sacrifice"; fromZone: string; toZone: string; byField?: string | null }
  | { method: "attached"; consume?: boolean; toZone?: string | null }
  | { method: "countOnly"; zone: string }
  | { method: "custom"; description: string; effectId?: string | null; params?: Record<string, unknown> };

export interface ResourceData {
  description: string;
  color: string;
  iconAssetId: string | null;
  startingValue: number;
  minValue: number;
  maxValue: number | null;
  generation: { perTurn: number; phase: string; resetEachTurn: boolean };
}

export type KeywordKind = "passive" | "triggered" | "activated";
export interface KeywordData {
  description: string;
  reminderText: string;
  kind: KeywordKind;
  /** Values the keyword takes per card, such as the 2 in "Cheaper 2". */
  parameters?: KeywordParam[];
  behavior: Ability[] | null;
  /** Cards with this keyword are played this way, whatever their card type says. */
  playFace?: PlayFace | null;
  /** Cards with this keyword may have this many copies in a deck, whatever the deck rules say. */
  deckCopies?: DeckCopies | null;
  /** Statuses: keywords in the same group replace each other when an effect gives one. */
  statusGroup?: string;
}

export type KeywordParamKind = "number" | "text" | "choice" | "element" | "resource" | "cardType";
export interface KeywordParam {
  key: string;
  label: string;
  kind: KeywordParamKind;
  default?: unknown;
  options?: string[];
  min?: number;
  max?: number;
}

// Abilities: mirrors crates/cardforge-core/src/setup/ability.rs. Edited
// with the visual effect editor (ui/src/effects).

export type SourceWho = "this" | "mine" | "opponents" | "any" | "allies" | "team";
export interface SourceFilter {
  who?: SourceWho;
  cardTypeId?: string;
  elementId?: string;
  keywordId?: string;
  /** A tag in any of the card's tag fields, such as a subtype (case-insensitive). */
  tag?: string;
  memory?: MemoryTest;
}

export type Trigger =
  | { event: "played"; source?: SourceFilter }
  | { event: "entersZone"; zone?: string | null; source?: SourceFilter }
  | { event: "leavesZone"; zone?: string | null; source?: SourceFilter }
  | { event: "drawn"; source?: SourceFilter }
  | { event: "bought"; source?: SourceFilter }
  | { event: "destroyed"; source?: SourceFilter }
  | { event: "turnedFaceUp"; source?: SourceFilter }
  | { event: "flipped"; source?: SourceFilter; toBack?: boolean }
  | { event: "turnStarts"; whose?: Owner }
  | { event: "turnEnds"; whose?: Owner }
  | { event: "phaseStarts"; phase: string; whose?: Owner }
  | { event: "valueChanged"; field: string; source?: SourceFilter }
  | { event: "counterChanged"; name?: string; added?: boolean; source?: SourceFilter }
  /** A card deals damage with "deal damage" (to cards, players or either); "trigger" is the damaged card. */
  | { event: "dealsDamage"; source?: SourceFilter; to?: "any" | "cards" | "players" }
  /** A card is dealt damage; "trigger" is the card that dealt it. */
  | { event: "damaged"; source?: SourceFilter }
  /** A card attacks (one of its attack abilities goes on the stack); "trigger" is the card attacked. */
  | { event: "attacks"; source?: SourceFilter }
  /** A card is chosen to block; "trigger" is the attacking card. */
  | { event: "blocks"; source?: SourceFilter }
  /** A card's attack is blocked; "trigger" is the blocking card. */
  | { event: "blocked"; source?: SourceFilter }
  /** A card moves to another space of the board. */
  | { event: "movedOnBoard"; source?: SourceFilter }
  | { event: "resourceChanged"; resourceId: string; whose?: Owner }
  /** A match-wide state changes (to a value, or a number going up to `reaches`). */
  | { event: "stateChanged"; state: string; value?: string; reaches?: number }
  | { event: "activated"; oncePerTurn?: boolean; zone?: string | null; speed?: Speed; fromFaceDown?: boolean }
  | { event: "ongoing"; zone?: string | null };

export interface CardFilter {
  zone?: string;
  owner?: Owner;
  cardTypeId?: string;
  elementId?: string;
  keywordId?: string;
  cardId?: string;
  tag?: string;
  field?: { field: string; comparison: Comparison; value: number };
  excludeSelf?: boolean;
  tapped?: boolean;
  faceDown?: boolean;
  /** Only cards showing their back side (true) or their front (false). */
  flipped?: boolean;
  /** "Only if": each card must also meet this; "candidate" names the card, "this" the ability's card. */
  condition?: Condition;
  /** Only the top N cards of the zone. */
  top?: number;
  /** Leave out cards chosen for these earlier target groups. */
  exclude?: string[];
  /** Only cards matching what the ability's card remembers. */
  memory?: MemoryTest;
  /** Only cards standing here compared with another card (games with a board). */
  near?: NearTest;
  /** Only cards in this lane or column, counted from 1. */
  lane?: number;
}

/** Where a card stands compared with another; `of` defaults to "this", `spaces` (for "within") to 1. */
export interface NearTest {
  how: "sameLane" | "sameRow" | "opposite" | "nextTo" | "within";
  of?: string;
  spaces?: number;
}

export interface TargetSpec {
  key: string;
  kind?: "card" | "player";
  filter?: CardFilter;
  player?: Owner;
  count?: { min: number; max: number };
  chooser?: "controller" | "opponent" | "random" | "all";
  prompt?: string;
  /** The chosen card blocks an attack; when the rules turn blocking off, nothing can be chosen. */
  block?: boolean;
  /** The chooser sees the cards offered, even in a deck or another hidden zone. */
  see?: boolean;
}

export type Step =
  | { do: "effect"; effect: string; params?: Record<string, unknown>; target?: string }
  | { do: "if"; condition: Condition; then: Step[]; else?: Step[] }
  | { do: "forEach"; target: string; steps: Step[] }
  | { do: "coinFlip"; heads: Step[]; tails: Step[] }
  | {
      do: "may";
      key: string;
      prompt?: string;
      cost?: AbilityCost;
      steps: Step[];
      else?: Step[];
    }
  | { do: "chooseOne"; key: string; prompt?: string; chooser?: "controller" | "opponent" | "random"; options: StepOption[] }
  /** Numbers can be references such as {"$field": "level"}. The total is {"$result": key} in later steps. */
  | { do: "rollDice"; key: string; count?: unknown; sides?: unknown; plus?: unknown; keep?: "all" | "highest" | "lowest" }
  | { do: "randomTable"; key?: string; rows: TableRow[] }
  | { do: "repeat"; key?: string; times?: unknown; until?: Condition; checkFirst?: boolean; ask?: boolean; max?: number; steps: Step[] }
  | { do: "later"; when: LaterMoment; steps: Step[] }
  | { do: "remember"; key: string; what: RememberWhat }
  | { do: "setState"; state: string; change: StateChange }
  /** Cards move to a free space of the board; without `spaces` to any. */
  | { do: "moveOnBoard"; target?: string; spaces?: unknown; chooser?: "controller" | "opponent" | "random"; swap?: boolean; optional?: boolean }
  /** The steps inside can name the winner (`key`) and the other bidders (`key_others`); {"$result": key} is the winning bid. */
  | { do: "bid"; key: string; prompt?: string; resource: string; who?: Owner; secret?: boolean; min?: unknown; allPay?: boolean; tie?: "random" | "controller" | "nobody"; then: Step[]; else?: Step[] }
  /** The steps of an option can name who voted for it (`key`); {"$result": key} is its number of votes. */
  | { do: "vote"; key: string; prompt?: string; who?: Owner; secret?: boolean; tie?: "random" | "controller" | "nobody"; options: StepOption[] }
  /** Picks stay hidden until everyone has picked. See `SecretKind` for what the names stand for. */
  | { do: "secretPick"; key: string; prompt?: string; who?: Owner; pick: SecretKind; each?: Step[]; then?: Step[] };

/**
 * What players pick in secret. The steps of an option, and `each`, run once
 * for every pick, with "each" as the player (or the card they picked).
 */
export type SecretKind =
  | { kind: "option"; options: StepOption[] }
  | { kind: "number"; min: number; max: number; lowest?: boolean }
  /** From their hand, unless the filter names a zone. */
  | { kind: "card"; filter?: CardFilter; optional?: boolean };

/** A row of cards for sale that refills from a common deck. */
export interface MarketDef {
  id: string;
  name: string;
  /** Shared zones: where the cards for sale lie, and the common deck. */
  row: string;
  deck: string;
  size: number;
  refill: "atOnce" | "turnStarts";
  /** Refilling at the start of a turn replaces the whole row. */
  sweep?: boolean;
  resource: string;
  /** The cost printed on the card, one of its numbers, or one price for all. */
  price: { kind: "cost" } | { kind: "field"; field: string } | { kind: "fixed"; amount: number };
  /** The buyer's zone (missing: their discard pile). */
  to?: string;
  place?: Position;
  perTurn?: number;
  phases?: string[];
  cards: { cardId: string; count: number }[];
}

/** How a step changes a match-wide state. */
export type StateChange = { kind: "value"; value: string } | { kind: "next" } | { kind: "random" } | { kind: "number"; value: unknown } | { kind: "add"; amount: unknown };

/** Something about the whole match that stays until it changes: one of `values`, or (without them) a number. */
export interface MatchStateDef {
  id: string;
  name: string;
  description?: string;
  color?: string;
  values?: StateValue[];
  /** The position of the value it starts as, or the number. */
  start?: number;
  min?: number;
  max?: number;
  advance?: { every: "turn" | "round"; by?: number };
  abilities?: Ability[];
}
export interface StateValue {
  id: string;
  name: string;
  description?: string;
  color?: string;
  /** Work only while the state has this value. */
  abilities?: Ability[];
}

export interface TableRow {
  label: string;
  weight?: number;
  steps: Step[];
}

export interface LaterMoment {
  event: "turnStarts" | "turnEnds" | "phaseStarts";
  phase?: string;
  whose?: Owner;
  /** Moments to let go by first. */
  skip?: number;
  times?: number;
}

export type RememberWhat =
  | { kind: "targets"; of: string }
  | { kind: "element"; options?: string[]; chooser?: "controller" | "opponent" | "random" }
  | { kind: "cardType"; options?: string[]; chooser?: "controller" | "opponent" | "random" }
  | { kind: "number"; min: number; max: number; chooser?: "controller" | "opponent" | "random" }
  | { kind: "value"; value: unknown }
  | { kind: "nothing" };

/** A test against what the ability's card remembers. */
export interface MemoryTest {
  key: string;
  sameName?: boolean;
}

export interface AbilityCost {
  resources?: Record<string, number>;
  elements?: Record<string, number>;
  /** Tap the ability's card. */
  tap?: boolean;
  /** Pay X: the player picks X when using the ability. */
  x?: XCost | null;
}

export interface StepOption {
  label: string;
  steps: Step[];
}

export type Duration =
  | { type: "permanent" }
  | { type: "endOfTurn" }
  | { type: "endOfPhase" }
  | { type: "turns"; turns: number }
  | { type: "whileSourceInZone" };

export interface Ability {
  abilityVersion?: number;
  id: string;
  name?: string;
  trigger: Trigger;
  condition?: Condition;
  cost?: AbilityCost;
  targets?: TargetSpec[];
  steps: Step[];
  /** Tap this card once the ability has resolved. */
  tapAfter?: boolean;
  /** Marks the ability as an attack, so the rules' combat settings can allow or forbid it. */
  combat?: CombatRole;
  text?: string;
  /** How often it may be used or trigger. */
  limit?: { per?: "turn" | "game"; count?: number; byName?: boolean };
  /** Triggered abilities: the zone this card must be in to trigger on other cards, turns and phases (missing: any Play zone). */
  worksIn?: string;
  /** A copy of this shared ability, kept equal to it. */
  link?: string;
}

export type CombatRole = "attackCard" | "attackPlayer";

/** "ally" and "team" only name anyone in games with teams. */
export type Owner = "self" | "opponent" | "any" | "ally" | "team";
export type Comparison = "atLeast" | "atMost" | "exactly";
export type Condition =
  | { type: "all"; conditions: Condition[] }
  | { type: "any"; conditions: Condition[] }
  | { type: "not"; condition: Condition }
  | { type: "resourceCost"; resourceId: string; amount: number | null }
  | { type: "resourceAtLeast"; resourceId: string; amount: number }
  | {
      type: "cardCount";
      zone: string;
      owner: Owner;
      cardTypeId: string | null;
      elementId: string | null;
      /** Count only cards with this keyword. */
      keywordId?: string | null;
      comparison: Comparison;
      count: number;
    }
  | { type: "valueCompare"; subject?: string; field: string; comparison: Comparison; value: number }
  | { type: "hasKeyword"; subject?: string; keywordId: string }
  | { type: "hasTag"; subject?: string; tag: string }
  | { type: "hasElement"; subject?: string; elementId: string }
  | { type: "inZone"; subject?: string; zone: string }
  | { type: "turnOf"; owner: Owner }
  | { type: "phaseIs"; phase: string }
  | { type: "cardState"; subject?: string; state: "tapped" | "faceDown" | "flipped"; value?: boolean }
  | { type: "counters"; subject?: string; name: string; comparison: Comparison; count: number }
  | { type: "poolAtLeast"; elementId: string; amount: number }
  | { type: "elementRelation"; from?: string; to?: string; label: string; firstElementOnly?: boolean }
  /** A number made earlier in the same ability. */
  | { type: "result"; key: string; comparison: Comparison; value: number }
  /** The ability's card remembers something under this name (with a value: a number that compares with it). */
  | { type: "remembers"; key: string; comparison?: Comparison; value?: number }
  | { type: "matchesMemory"; subject?: string; key: string; sameName?: boolean }
  /** A match-wide state has this value, or its number compares with `amount`. */
  | { type: "matchState"; state: string; value?: string; comparison?: Comparison; amount?: number }
  /** How many cards match a filter; it can say where they stand on the board. */
  | { type: "matching"; filter: CardFilter; comparison?: Comparison; count: number }
  | { type: "placeOn"; filter: CardFilter }
  /** Summoning only: give up cards you control as materials (default zone: in play); they go to `to` (default: the discard zone). */
  | { type: "materials"; filter: CardFilter; count: number; to?: string }
  | { type: "custom"; description: string; effectId: string | null; params?: Record<string, unknown> };

export interface RequirementData {
  description: string;
  condition: Condition;
}

export interface RarityData {
  color: string;
  /** Uploaded icon; rarity symbols that use it draw its silhouette in the rarity color. */
  iconAssetId?: string | null;
}

/** A set of cards released together, with its own symbol and packs. */
export interface CardSetData {
  description?: string;
  /** Short code shown when the set has no symbol. */
  code?: string;
  color: string;
  /** The set symbol. */
  iconAssetId?: string | null;
}

export type ZoneRole = "deck" | "hand" | "play" | "discard" | "other";
export type Visibility = "public" | "owner" | "hidden";
export interface Zone {
  id: string;
  name: string;
  role: ZoneRole;
  visibility: Visibility;
  ordered: boolean;
  shared: boolean;
  maxCards: number | null;
}
export interface Phase {
  id: string;
  name: string;
  description: string;
  /** With responses on: the other players may respond before this phase ends. */
  responseWindow?: boolean;
  /** Skip this phase on the first player's first turn, or on every player's first turn. */
  skipFirstTurn?: "firstPlayer" | "everyPlayer";
  /** Everyone places cards face down at the same time in this phase. */
  secret?: SecretPhase;
}
export interface SecretPhase {
  /** Most cards each player places (0: any number). */
  cards?: number;
  /** A number field: cards are played in its order (default: players in turn). */
  order?: string;
  lowest?: boolean;
}
export type WinCondition =
  | { type: "resourceAtOrBelow"; resourceId: string; value: number }
  | { type: "resourceAtOrAbove"; resourceId: string; value: number }
  | { type: "emptyZoneDraw"; zone: string }
  | { type: "custom"; description: string }
  /** A player wins (or loses) as soon as the condition holds with them as "you". */
  | { type: "condition"; condition: Condition; result?: "win" | "lose"; description?: string }
  /** After this many turns (every player's turns count), the most of the resource wins; nobody on a tie. */
  | { type: "turnLimit"; turns: number; resourceId?: string | null };

/** Mulligans: shuffle the opening hand back and draw again. */
export interface MulliganRules {
  max: number;
  /** Each mulligan draws this many fewer cards. */
  fewerEachTime?: number;
  /** The first mulligan draws a full hand. */
  freeFirst?: boolean;
  /** bottom: every mulligan draws a full hand, and a player who keeps puts one card on the bottom per mulligan taken. */
  style?: "shuffle" | "bottom";
}
/** Cards moved from each player's deck to a zone before the first turn. */
export interface OpeningDeal {
  zone: string;
  count: number;
  faceDown?: boolean;
}
export interface SetupRules {
  startingHand: number;
  firstPlayer: "random" | "choose";
  firstTurnDraw: boolean;
  mulligan?: MulliganRules;
  /** Extra opening-hand cards for every player who does not go first. */
  laterPlayerCards?: number;
  /** Resource id -> extra starting amount for every player who does not go first. */
  laterPlayerResources?: Record<string, number>;
  openingDeals?: OpeningDeal[];
}
/** The game's own words for card states; empty or missing: the default word. */
export interface GameTerms {
  tapped?: string;
  untapped?: string;
  faceDown?: string;
  faceUp?: string;
  /** What the game calls a set of cards. */
  cardSet?: string;
  /** What the game calls points of no element ("Colorless"). */
  colorless?: string;
}

export interface GameRules {
  players: number;
  zones: Zone[];
  phases: Phase[];
  setup: SetupRules;
  /** `drawPhase`: phase id of the turn's draw; missing or empty means the first phase. */
  /** `drawMode` manual: the active player draws up to `drawPerTurn` themselves in the draw phase; `drawRequired` (default true) draws what is left when the phase ends. */
  turn: { drawPerTurn: number; maxHandSize: number | null; drawPhase?: string; untapEachTurn?: boolean; responses?: ResponseRules; drawMode?: DrawMode; drawRequired?: boolean; orderTriggers?: boolean; decisionSeconds?: number };
  winConditions: WinCondition[];
  deck: DeckRules;
  /** Checked by the engine after every action. */
  stateChecks?: StateCheck[];
  /** Default way element costs are paid; missing means element pools. */
  elementPayment?: ElementPayment;
  /** Each player's colorless pool (points of no element, which pay only "any element"); missing means it starts empty and never empties. */
  colorlessPool?: PoolSettings;
  /** How the game table shows zones, the card back and the table's look. */
  table?: TableLayout;
  /** Face-down cards: allowed at all (default true), and whether players may reveal their own (default true). */
  faceDown?: { enabled: boolean; reveal: boolean };
  /** The game's own words for tapped and face down. */
  terms?: GameTerms;
  /** Card packs: players of the published game open packs to unlock cards. Missing: off. */
  packs?: PackRules;
  /** More currencies, looks to unlock, achievements and quests. Missing: none. */
  progression?: ProgressionRules;
  campaigns?: CampaignRules;
  /** Events, login gifts and reward tracks. Missing: none. */
  live?: LiveRules;
  /** Which attacks are allowed and whether defenders may block. Missing: everything allowed. */
  combat?: CombatRules;
  /** Lanes or a grid that cards in play stand on. */
  board?: BoardRules;
  /** Players grouped into teams. */
  teams?: TeamRules;
  /** Resource id -> whether it is used in matches. Missing: on, with the resource's own settings. */
  resourceModes?: Record<string, ResourceMode>;
  /** The screens players see around the match in Homebrew Player. Missing: the plain built-in screens. */
  frontEnd?: FrontEnd;
  /** What element interaction labels do to damage (weakness, resistance). */
  elementDamage?: ElementDamage[];
  /** Sound effects for events, and menu and battle music. Missing: silent. */
  sound?: SoundRules;
  /** Settings for tags the cards use (color, note), matched by name ignoring case. Missing: no tag has any. */
  tags?: TagInfo[];
  /** Tokens cease to exist when they leave play. */
  tokensVanish?: boolean;
  /** Other ways to play the game, each with its own version of some rules. */
  formats?: GameFormat[];
  /** What players call the rules above beside the formats. Missing: "Standard". */
  mainFormat?: string;
  /** Abilities kept once and used by many cards. */
  sharedAbilities?: Ability[];
  /** Match-wide states, such as the weather or a threat level. */
  states?: MatchStateDef[];
  /** Rows of cards for sale that refill from a common deck. */
  markets?: MarketDef[];
  /** The game's named colors and fonts. Missing: none. */
  style?: StylePalette;
  /** What the creator changed in the rulebook. Missing: nothing. */
  rulebook?: Rulebook;
}

/** The game's rulebook. What is missing here is written from the rules. */
export interface Rulebook {
  title?: string;
  intro?: string;
  sections?: RulebookSection[];
  look?: RulebookLook;
}
export interface RulebookSection {
  id: string;
  /** The section the app writes; missing: the creator's own section. */
  part?: string;
  title?: string;
  text?: string;
  /** A mark of the written text `text` started from. */
  basis?: string;
  hidden?: boolean;
}
export interface RulebookLook {
  paper?: "letter" | "a4" | "halfLetter" | "a5";
  columns?: number;
  accent?: string;
  namedFont?: string;
  namedHeadingFont?: string;
  coverAssetId?: string;
  sampleCardId?: string;
}

/**
 * Colors and fonts named once. A color setting of a template, the table or
 * the front end follows one when it reads `#rrggbb@id`, and a font when
 * `namedFont` holds its id.
 */
export interface StylePalette {
  colors?: { id: string; name: string; color: string }[];
  fonts?: NamedFont[];
}
export interface NamedFont {
  id: string;
  name: string;
  assetId?: string;
  family: "sans" | "serif" | "mono";
}

/** A way to play the game with some rules of its own. A part left out follows the game's rules, also when those change. */
export interface GameFormat {
  /** Key that decks and matches name it by; it stays when renamed. */
  id: string;
  name: string;
  description?: string;
  deck?: GameRules["deck"];
  setup?: GameRules["setup"];
  turn?: GameRules["turn"];
  winConditions?: GameRules["winConditions"];
}

/** Settings for one card tag ("Treasure", "Fish"). Every field but the name is optional. */
export interface TagInfo {
  name: string;
  /** `#rrggbb`: what a template's "Tag color" uses for cards with this tag. Missing: no color. */
  color?: string;
  /** What the tag means, for the creator. */
  description?: string;
}

// ------------------------------------------------------------ sound

/** Something that can play a sound: engine events in a match, and front end moments. */
export type SoundEvent = "matchStart" | "turnStart" | "draw" | "play" | "ability" | "attack" | "block" | "damage" | "destroyed" | "discard" | "shuffle" | "token" | "win" | "lose" | "packOpen" | "button";

/** A sound asset and how loud it plays, 0 to 100 (missing: 100). */
export interface SoundCue {
  assetId: string;
  volume?: number;
}

export interface SoundRules {
  events?: Partial<Record<SoundEvent, SoundCue>>;
  menuMusic?: SoundCue;
  battleMusic?: SoundCue;
}

// ------------------------------------------------------------ front end

export interface ButtonStyle {
  color?: string;
  textColor?: string;
  borderColor?: string;
  hoverColor?: string;
  /** Percent of the screen's height. */
  radius?: number;
  /** Percent of the screen's height. */
  textSize?: number;
  imageAssetId?: string;
  hoverAssetId?: string;
  pressedAssetId?: string;
  /** Movement while pointed at and when pressed. On a block, missing: the theme's. */
  hoverMotion?: HoverMotion;
  pressMotion?: PressMotion;
}

export interface FrontTheme {
  backgroundColor?: string;
  backgroundAssetId?: string;
  backgroundFit?: BackgroundFit;
  textColor?: string;
  accentColor?: string;
  panelColor?: string;
  panelBorderColor?: string;
  fontFamily?: string;
  fontAssetId?: string;
  /** A font of the game's style, used instead. */
  namedFont?: string;
  headingFontAssetId?: string;
  namedHeadingFont?: string;
  logoAssetId?: string;
  button?: ButtonStyle;
  /** Movement behind every screen that has none of its own. */
  backdrop?: Backdrop;
}

export type PlayMode = "choose" | "hotseat" | "computer";

export type FrontAction =
  | { type: "screen"; screenId: string }
  | { type: "back" }
  | { type: "play"; mode?: PlayMode; opponent?: string }
  | { type: "decks" }
  | { type: "packs"; /** Only these packs; missing: all of them. */ packs?: string[] }
  | { type: "limited" }
  | { type: "puzzles" }
  | { type: "tutorial" }
  | { type: "replays" }
  | { type: "collection" }
  | { type: "profile" }
  | { type: "stats" }
  | { type: "goals" }
  | { type: "looks" }
  | { type: "tournaments" }
  | { type: "campaign"; campaign?: string }
  | { type: "run"; run?: string }
  | { type: "shop"; shop: string }
  | { type: "events" }
  | { type: "gifts" }
  | { type: "tracks" }
  | { type: "unlocks" }
  | { type: "whatsNew" }
  | { type: "settings" }
  | { type: "credits" }
  | { type: "quit" };

export interface MenuItem {
  label: string;
  action: FrontAction;
}

export type BlockKind =
  | { kind: "image"; assetId: string; fit?: BackgroundFit; sheet?: SpriteSheet; scatter?: Scatter }
  | { kind: "scenery"; scene: SceneryKind; color?: string; color2?: string; amount?: number; speed?: number }
  | { kind: "text"; text: string; size?: number; color?: string; bold?: boolean; align?: "center" | "left" | "right"; heading?: boolean }
  | { kind: "shape"; shape?: "rectangle" | "ellipse"; fill?: string; border?: string; radius?: number }
  | { kind: "button"; label: string; action: FrontAction; style?: ButtonStyle }
  | { kind: "menu"; items: MenuItem[]; direction?: "vertical" | "horizontal"; gap?: number; style?: ButtonStyle }
  | { kind: "title"; color?: string }
  | { kind: "cards"; cardIds: string[]; fan?: boolean }
  | { kind: "profile"; color?: string }
  | { kind: "collection" }
  /** What a campaign's stop shows here. */
  | { kind: "campaign"; part: CampaignPart; color?: string; size?: number; label?: string; style?: ButtonStyle }
  /** A part of the daily gifts page. `label`: the button's words, or a day's heading with `#` for its number. */
  | { kind: "gifts"; part: GiftPart; color?: string; size?: number; label?: string; style?: ButtonStyle; days?: GiftDays };

export type Block = BlockKind & {
  id: string;
  name?: string;
  box: TableBox;
  rotation?: number;
  opacity?: number;
  hidden?: boolean;
  motion?: BlockMotion;
};

export interface Screen {
  id: string;
  name: string;
  backgroundColor?: string;
  backgroundAssetId?: string;
  backgroundFit?: BackgroundFit;
  /** A picture Homebrew brings (`hub/scenes`); an image of the game goes first. */
  scene?: string;
  showMenu?: boolean;
  blocks?: Block[];
  /** Movement behind the blocks. Missing: the theme's. */
  backdrop?: Backdrop;
  /** How this screen opens. Missing: the front end's way. */
  transition?: Transition;
}

export interface MenuBar {
  items: MenuItem[];
  position?: "top" | "bottom" | "left";
  /** Also on the built-in screens (decks, collection, profile, settings). */
  onBuiltIn?: boolean;
  color?: string;
}

export interface CollectionOptions {
  locked?: "greyed" | "silhouette" | "hidden";
  showCounts?: boolean;
  showCompletion?: boolean;
  /** Pixels, 80 to 400. */
  cardSize?: number;
  /** Binders to flip through, one for each set. Missing: only the grid. */
  binder?: Partial<BinderOptions>;
}

export interface BinderOptions {
  /** Pockets on a page, 1 to 5 each way. */
  columns: number;
  rows: number;
  order?: "name" | "rarity" | "cardType" | "element";
  /** Every version of a card has a pocket of its own. */
  versions: boolean;
  /** Empty pockets name the missing card. */
  names: boolean;
  /** Missing: each set's own color. */
  coverColor?: string;
  coverAssetId?: string;
  pageColor?: string;
}

export interface ProfileOptions {
  enabled?: boolean;
  avatarAssetIds?: string[];
  /** The outlines this player has. Worked out by `frontFor`, never saved. */
  outlineIds?: string[];
  cardAvatars?: boolean;
  titles?: string[];
  favoriteCard?: boolean;
}

export interface SettingsOptions {
  animations?: boolean;
  hoverZoom?: boolean;
  tableLook?: boolean;
}

export interface TableLook {
  id: string;
  name: string;
  table: TableLayout;
}

export interface FrontEnd {
  enabled?: boolean;
  theme?: FrontTheme;
  screens?: Screen[];
  startScreen?: string;
  menu?: MenuBar;
  collection?: CollectionOptions;
  profile?: ProfileOptions;
  settings?: SettingsOptions;
  tableLooks?: TableLook[];
  /** How screens change. Missing: at once. */
  transition?: Transition;
  /** The ready-drawn screens ("Realms"). */
  hub?: Hub;
  /** The banners that take turns on its Home screen. */
  popups?: Popups;
  /** The creator's own daily gifts page. Missing: Homebrew draws it. */
  gifts?: Screen;
  /** What shows while the game connects to its creator's web address. */
  loading?: LoadingLook;
}

/** The loading screen. What is not set follows the theme. */
export interface LoadingLook {
  /** Instead of "Connecting to server…". */
  text?: string;
  backgroundColor?: string;
  backgroundAssetId?: string;
  backgroundFit?: BackgroundFit;
  scene?: string;
  logoAssetId?: string;
  textColor?: string;
  accentColor?: string;
  sign?: "bar" | "ring" | "dots" | "none";
  place?: "center" | "bottom";
  tips?: string[];
  backdrop?: Backdrop;
}

/** The player's profile in one game (Homebrew Player; a test profile in the preview). */
export interface PlayerProfile {
  name: string;
  avatarAssetId?: string;
  avatarCardId?: string;
  /** The outline look around the avatar. */
  outlineId?: string;
  title?: string;
  favoriteCardId?: string;
}

export interface ElementDamage {
  label: string;
  change: "multiply" | "add" | "subtract" | "prevent";
  /** Percent for multiply (200 doubles), amount for add and subtract. */
  amount: number;
}

/** For abilities marked as attacks (attackCards, attackPlayers) and targets marked as blockers (blocking). Each defaults to true. */
export interface CombatRules {
  attackCards: boolean;
  attackPlayers: boolean;
  blocking: boolean;
  /** "Can't be targeted" also stops a card from being attacked or blocking (default off: attacking and blocking are not targeting). */
  untargetableStopsAttacks?: boolean;
  /** Players pick attackers and blockers and the engine deals the damage. Attack abilities can't be used then. */
  system?: CombatSystem;
}

/** The board: lanes both sides share, or one grid. */
export interface BoardRules {
  layout: "lanes" | "grid";
  /** The Play zone whose cards stand on the spaces. */
  zone: string;
  columns: number;
  /** Spaces each player has in a lane, or the rows of a grid. */
  rows: number;
  names?: string[];
  cardTypes?: string[];
  placement?: { kind: "anywhere" } | { kind: "ownRows"; rows: number } | { kind: "nextToOwn" };
  diagonals?: boolean;
}

export interface CombatSystem {
  phase?: string;
  cardTypes?: string[];
  attack: string;
  defense?: string;
  health: string;
  resource: string;
  taps: boolean;
  atOnce?: boolean;
  fightBack: boolean;
  /** 0 or missing: any number. */
  maxBlockers?: number;
  excess?: boolean;
  once?: boolean;
  reach?: { kind: "anywhere" } | { kind: "lane" } | { kind: "within"; spaces: number };
}

/** on: the resource's own settings; off: not in matches (hidden, costs in it are free); demo: the demo content's settings for it. */
export type ResourceMode = "on" | "off" | "demo";

/** "unlock": one pull unlocks a card for good; "copies": each pull is one copy. */
export type CollectionMode = "unlock" | "copies";

export interface PackRules {
  enabled: boolean;
  collection?: CollectionMode;
  /** Card ids a player must pull from a pack; every other card is unlocked by default. */
  lockedCards?: string[];
  packs?: CardPack[];
  /** Players earn packs by playing instead of opening them freely. */
  earning?: PackEarning;
  /** Sealed and draft events made from the packs. */
  limited?: LimitedRules;
  /** Foil kinds cards can come out as (chances are per pack). */
  foils?: FoilKind[];
  /** The shop: a currency players earn and spend on packs and premade decks. */
  shop?: ShopRules;
  /** Crafting: spare copies become a material that makes other cards. */
  crafting?: CraftRules;
}

export interface Currency {
  name: string;
  /** A short symbol (an emoji or up to 4 letters). */
  icon?: string;
  /** A picture, shown instead of the symbol where there is room. */
  iconAssetId?: string | null;
  starting: number;
  perWin: number;
  perLoss: number;
  /** For every finished match, on top of the win or loss amount. */
  perMatch: number;
  minTurns: number;
}

/** Days something is there for, as `2026-12-31`, both ends included; missing: open. */
export interface Dates {
  from?: string;
  until?: string;
  /** The same days every year; needs both. */
  yearly?: boolean;
}

export interface ShopDeck {
  deckId: string;
  price: number;
  /** What it is paid in: one of the game's other currencies; missing: the shop's. */
  currency?: string;
  /** On sale only on these days. */
  dates?: Dates;
}

export interface ShopRules {
  enabled: boolean;
  currency: Currency;
  /** Premade decks for sale; hidden from players until bought. */
  decks?: ShopDeck[];
}

export type FoilArea = "art" | "full" | "frame";
export type FoilPattern = "rainbow" | "sparkle" | "lines" | "holo";
export interface FoilLook {
  pattern: FoilPattern;
  /** 1 to 6 colors. */
  colors: string[];
  /** 0 to 1. */
  intensity: number;
  /** Degrees. */
  angle: number;
  /** Seconds per sweep; 0: still. */
  speed: number;
  textureAssetId?: string | null;
}
/** A kind of foil a pulled card can be. Foil belongs to the copy a player owns. */
export interface FoilKind {
  id: string;
  name: string;
  area: FoilArea;
  weight: number;
  look: FoilLook;
}

/** Sealed and draft (`rules.packs.limited`). Work whether or not packs unlock cards. */
export interface LimitedRules {
  sealed?: { enabled: boolean; packs?: PackCount[] };
  /** `seats`: drafters at the table, the player included (2 to 8). `rounds`: a pack id per round. */
  draft?: { enabled: boolean; seats: number; rounds?: string[] };
  deck?: LimitedDeckRules;
}

export interface PackCount {
  packId: string;
  count: number;
}

export interface LimitedDeckRules {
  /** Missing: the game's deck size. */
  minCards?: number;
  maxCards?: number;
  /** Cards any event deck may add freely (basic lands, for example). */
  freeCards?: string[];
  /** Keep the game's copy limits too (off: a deck may use every copy it has). */
  keepCopyLimits?: boolean;
}

export type LimitedMode = "sealed" | "draft";

/** A sealed or draft event as the player sees it. */
export interface LimitedView {
  mode: LimitedMode;
  pool: string[];
  draft?: {
    round: number;
    rounds: number;
    pick: number;
    packId: string | null;
    pack: string[];
    passLeft: boolean;
    done: boolean;
  };
  ready: boolean;
  deck: DeckEntry[];
  leaderId: string | null;
  freeCards: string[];
  rivals: { index: number; name: string; cards: number; elements: string[] }[];
  report: DeckReport;
  startedAt: string;
}

/** The studio's test event: kept by the screen, sent back with each command. */
export interface LimitedTest {
  event: unknown;
  view: LimitedView;
}

/** Pack points: earned by playing, spent on packs (1 per pack unless the pack says otherwise). */
export interface PackEarning {
  enabled: boolean;
  /** Points a new player gets. */
  startingPacks: number;
  /** For a match Player 1 wins. */
  perWin: number;
  /** For a finished match Player 1 does not win. */
  perLoss: number;
  /** For every finished match, on top of the win or loss amount. */
  perMatch?: number;
  /** A match must reach this turn to earn anything. */
  minTurns: number;
  /** What players see the points called; empty: "Pack points". */
  name?: string;
  /** A short symbol (an emoji or up to 4 letters). */
  icon?: string;
}

export interface CardPack {
  id: string;
  name: string;
  description?: string;
  cardsPerPack: number;
  /** Card ids the pack can hold. */
  cards: string[];
  /** Rarity id -> relative weight; missing rarities weigh 10. */
  rarityWeights?: Record<string, number>;
  noDuplicates?: boolean;
  /** Draw from every card of this set instead of `cards`. */
  setId?: string | null;
  /** Draw from every card that fits, instead of `cards`. Never together with `setId`. */
  filter?: PackFilter;
  look: PackLook;
  /** Percent chance (0 to 100) that each pulled card is a foil. */
  foilChance?: number;
  /** Foil kind ids this pack gives; empty or missing: every kind. */
  foilKinds?: string[];
  /** Pack points one pack costs; missing: 1; null: not for points (shop only). */
  pointCost?: number | null;
  /** Price in the shop's currency; missing: not sold there. */
  price?: number | null;
  /** What `price` is paid in: one of the game's other currencies; missing: the shop's. */
  priceCurrency?: string;
  /** Rarities the pack promises, in each pack or within a number of packs. */
  guarantees?: PullGuarantee[];
  /** Found only in campaigns: never in the pack shop. */
  campaignOnly?: boolean;
  /** Players can get it only on these days. */
  dates?: Dates;
}

/** Which cards a pack holds. Every list that is not empty needs a match (any one of its entries); an empty filter fits every card. */
export interface PackFilter {
  elementIds?: string[];
  /** All of a card's elements must be in `elementIds`, not just one. */
  onlyElements?: boolean;
  /** Tags by name, ignoring case. */
  tags?: string[];
  cardTypeIds?: string[];
  rarityIds?: string[];
  keywordIds?: string[];
  setIds?: string[];
  /** Total cost; cards of a type without a cost never fit once either is set. */
  minCost?: number;
  maxCost?: number;
  /** Cards left out by hand although they fit. */
  exclude?: string[];
}

export interface PackLook {
  color: string;
  color2: string;
  textColor: string;
  imageAssetId?: string | null;
  /** "whole": the picture is the whole pack, with nothing drawn over it. */
  imageFit: "cover" | "window" | "whole";
  tagline?: string;
  foil: boolean;
  /** Sparks, a burst of light and rarity glows while opening. Missing: on. */
  effects?: boolean;
  /** Rarities that come out with a big reveal. */
  specialRarities?: string[];
}

export type TableArea = "auto" | "main" | "side" | "edge";
export type ZoneDisplay = "auto" | "pile" | "row" | "fan" | "hand";
/** How a card drawn from a zone travels to the hand. */
export type DrawMotion = "slide" | "flip" | "fade" | "none";
export type AmountStyle = "number" | "bar" | "pips" | "hidden";
/** How a resource or element pool amount is drawn on the battle screen. */
export interface AmountLook {
  style?: AmountStyle;
  color?: string;
  iconAssetId?: string;
  hideName?: boolean;
  /** Bar and pips: a full bar. Missing: the resource's maximum, else its starting amount. */
  max?: number;
}
/** Enlarge a card when the pointer rests on it. */
export interface HoverZoom {
  /** Seconds. */
  delay: number;
  /** Percent of the window's height. */
  size: number;
  allZones?: boolean;
}
export type BackgroundFit = "cover" | "contain" | "tile";
/** Percent of the 16:9 table, from the top left; for the viewer's side. */
export interface TableBox {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface ZoneFrame {
  fill?: string;
  border?: string;
  /** Pixels. */
  radius?: number;
  opacity?: number;
  hideLabel?: boolean;
  hideFrame?: boolean;
  /** An image drawn as the zone's frame. */
  imageAssetId?: string;
  /** Nine-slice: percent of each image edge kept as the border (1 to 50). Missing: stretched. */
  imageSlice?: number;
}
export interface ZoneLayout {
  area?: TableArea;
  display?: ZoneDisplay;
  /** Free layout: the zone's box for the viewer's side (shared zones: the one box). */
  box?: TableBox;
  /** Free layout with `opponent: "own"`: the box on the other side. */
  opponentBox?: TableBox;
  /** Card height in percent of the table's height. */
  cardSize?: number;
  label?: string;
  frame?: ZoneFrame;
  /** Hand display: degrees from the first card to the last. Missing: 30. */
  spread?: number;
  /** Cards drawn from this zone into a hand. Missing: slide. */
  drawMotion?: DrawMotion;
  drawEffect?: VisualSlot;
}
export type LayerKind =
  | { kind: "image"; assetId: string; fit?: BackgroundFit }
  | { kind: "text"; text: string; size?: number; color?: string; bold?: boolean }
  | { kind: "shape"; shape?: "rectangle" | "ellipse"; fill?: string; border?: string; radius?: number };
export type TableLayer = LayerKind & {
  id: string;
  name?: string;
  box: TableBox;
  rotation?: number;
  opacity?: number;
  /** "eachPlayer": drawn for the viewer's side and turned for the other side. */
  side?: "table" | "eachPlayer";
  hidden?: boolean;
};
/** Every field optional: unset uses the app's own table look. Colors are #rrggbb. */
export interface TableTheme {
  backgroundColor?: string;
  backgroundAssetId?: string;
  /** A picture Homebrew brings, when there is no image. */
  backgroundScene?: string;
  backgroundFit?: BackgroundFit;
  matColor?: string;
  matAssetId?: string;
  zoneColor?: string;
  zoneBorderColor?: string;
  textColor?: string;
  accentColor?: string;
  fontFamily?: string;
  /** A font file from the project's assets, used before `fontFamily`. */
  fontAssetId?: string;
  /** A font of the game's style, used instead. */
  namedFont?: string;
  /** The turn bar behind its text. */
  barColor?: string;
  /** Buttons on the table (Next phase, End turn, Pass). */
  buttonColor?: string;
  buttonTextColor?: string;
  buttonAssetId?: string;
  /** Behind each player's name and resources. */
  infoColor?: string;
  /** Behind the cards in a hand. */
  handColor?: string;
  handAssetId?: string;
}
/** The parts of the Realms table that are not zones. */
export type RealmsPart = "you" | "opponent" | "actions" | "menu" | "log" | "banner";
/** What the creator moved or added on the Realms table. What is missing keeps its usual place. */
export interface RealmsDesign {
  zones?: Record<string, { box?: TableBox; opponentBox?: TableBox }>;
  parts?: Partial<Record<RealmsPart, TableBox>>;
  layers?: TableLayer[];
}
export interface TableLayout {
  cardBackAssetId?: string;
  /** Zone key -> where and how it is shown. */
  zones?: Record<string, ZoneLayout>;
  theme?: TableTheme;
  /** "free": zones sit in the boxes placed in the table designer. */
  /** "realms": the whole match on one screen, drawn by Homebrew. */
  mode?: "auto" | "free" | "realms";
  realms?: RealmsDesign;
  opponent?: "mirror" | "own";
  layers?: TableLayer[];
  playerInfo?: TableBox;
  panel?: "right" | "left";
  hoverZoom?: HoverZoom;
  showElements?: boolean;
  /** Resource or element id -> how its amount looks in battle. */
  amounts?: Record<string, AmountLook>;
  /** Battle screen: choices, "may respond" prompts and the match result in a box in the middle of the table. */
  centerPopups?: boolean;
  /** In the published game, players may ask the computer for a suggested move. */
  coach?: boolean;
  /** The published game keeps players' last matches to watch again. */
  replays?: boolean;
}

export interface StateCheck {
  description: string;
  field: string;
  atOrBelow: number;
  moveTo: string;
}

export interface Problem {
  source: string;
  message: string;
}

export interface SetupSnapshot {
  cardTypes: SetupItem<CardTypeData>[];
  elements: SetupItem<ElementData>[];
  resources: SetupItem<ResourceData>[];
  keywords: SetupItem<KeywordData>[];
  requirements: SetupItem<RequirementData>[];
  rarities: SetupItem<RarityData>[];
  templates: SetupItem<TemplateData>[];
  visualEffects: SetupItem<VisualEffectData>[];
  /** Computer opponents made in the AI Opponents section. */
  aiOpponents: SetupItem<AiOpponentData>[];
  /** Sets of cards released together. */
  cardSets: SetupItem<CardSetData>[];
  /** Boards set up by hand, to start matches from. */
  scenarios: SetupItem<ScenarioData>[];
  templateInfo: TemplateInfo[];
  templateVersions: TemplateVersion[];
  rules: GameRules;
  rulesConfigured: boolean;
  cardCount: number;
  trashCount: number;
  problems: Problem[];
  /** Imported icons, so card text can name one by file name: `~fire.png~`. */
  icons: IconName[];
  /** Artists of the pictures that have one written down, by asset id. */
  artists?: Record<string, string>;
  /** The demo content's resources, for the "demo settings" resource mode. */
  demoResources?: { id: string; name: string; data: ResourceData }[];
}

/** An imported icon's asset id and file name. */
export interface IconName {
  id: string;
  fileName: string;
}

export interface Usage {
  sourceKind: string;
  sourceId: string;
  sourceName: string;
  detail: string;
  blocking: boolean;
}

export interface DeleteReport {
  deleted: string;
  cleaned: string[];
}

export interface RulesetImportReport {
  added: string[];
  replaced: string[];
  keptExisting: string[];
  rules: string;
  cardsAdded: number;
  cardsSkipped: string[];
  warnings: string[];
}

/** Whether this version of Homebrew has newer demo content for the project. */
export interface DemoUpdateCheck {
  available: boolean;
  installedVersion?: string;
  appVersion: string;
  changes: number;
}

/** What "Keep demo content" made the project's own. */
export interface DemoPromoteReport {
  items: number;
  cards: number;
  decks: number;
  rules: boolean;
}

export interface DemoRemovalReport {
  removed: string[];
  kept: string[];
  rulesRemoved: boolean;
}

export interface RulesetPreview {
  name: string;
  exportedWith: string;
  itemCount: number;
  hasRules: boolean;
}

export interface RulesetImportOptions {
  replaceExisting: boolean;
  includeRules: boolean;
  replaceRules: boolean;
}

export interface ParkedValue {
  label: string;
  value: unknown;
  fromTypeId: string;
  fromTypeName: string;
  parkedAt: string;
}

export interface Card {
  id: string;
  cardTypeId: string;
  name: string;
  isDemo: boolean;
  values: Record<string, unknown>;
  parked: Record<string, ParkedValue>;
  deletedAt: string | null;
  createdAt: string;
  updatedAt: string;
  /** The card's own template choice; null = its card type's default. */
  templateId: string | null;
  /** Published template version the card is drawn with; null = latest. */
  templateVersion: number | null;
  layout: Record<string, LayoutOverride>;
}

export interface CardInput {
  id: string | null;
  cardTypeId: string;
  name: string;
  values: Record<string, unknown>;
  parked?: Record<string, ParkedValue> | null;
  /** Absent keeps the current choice; null uses the type default. */
  templateId?: string | null;
  layout?: Record<string, LayoutOverride> | null;
}

export type FilterOp = "equals" | "contains" | "atLeast" | "atMost" | "isEmpty" | "notEmpty";
export interface FieldFilter {
  field: string;
  op: FilterOp;
  value?: unknown;
}

export interface CardQuery {
  search?: string;
  cardTypeIds?: string[];
  elementIds?: string[];
  rarityIds?: string[];
  /** Cards in any of these sets. */
  setIds?: string[];
  keywordIds?: string[];
  fieldFilters?: FieldFilter[];
  ids?: string[];
  sort?: { by: string; descending: boolean };
  trashed?: boolean;
  /** Only generated cards still waiting for a hand-made ability. */
  needsAbility?: boolean;
  /** Only cards of this generated batch. */
  generatedBatch?: string | null;
  /** Only cards with a private note or a to-do. */
  hasNotes?: boolean;
  /** Only cards with a to-do that is not done. */
  openTodos?: boolean;
  /** Only cards in this column of the status board; "" for cards in none. */
  status?: string;
  offset?: number;
  limit?: number;
}

export interface CardPage {
  cards: Card[];
  total: number;
}

export type BulkOp = "set" | "clear" | "add" | "remove";
export interface BulkEdit {
  field: string;
  op: BulkOp;
  value?: unknown;
}
export interface BulkReport {
  updated: number;
  skipped: string[];
}

export type ConflictPolicy = "skip" | "replace" | "copy";
export interface CardImportOptions {
  onConflict: ConflictPolicy;
  commit: boolean;
}
export interface CardImportReport {
  format: "json" | "csv" | "sheet";
  total: number;
  added: number;
  replaced: number;
  skipped: string[];
  problems: { row: number; name: string; message: string }[];
  warnings: string[];
  committed: boolean;
}
export type CardFileFormat = "json" | "csv";

// ----------------------------------------------------------------- templates
// Mirrors the template types in crates/cardforge-core/src/setup/model.rs.

export type Paint =
  | { type: "fixed"; color: string }
  | { type: "element"; fallback: string; field?: string | null }
  | { type: "rarity"; fallback: string }
  | { type: "cardType"; fallback: string }
  | { type: "elements"; fallback: string; field?: string | null }
  | { type: "tags"; fallback: string };

/** Most colors a fill can blend or split. */
export const MAX_PAINT_COLORS = 5;

export type ComponentKind = "text" | "shape" | "image" | "elementIcons" | "keywords" | "cost" | "setSymbol" | "symbols";
export type Align = "start" | "center" | "end";

export interface FontStyle {
  assetId: string | null;
  family: "sans" | "serif" | "mono";
  /** A font of the game's style, used instead of the two above. */
  namedFont?: string;
  size: number;
  weight: number;
  italic: boolean;
  lineHeight: number;
  align: Align;
  valign: Align;
  color: Paint | null;
  autoShrink: boolean;
  minSize: number;
  uppercase: boolean;
  letterSpacing: number;
  /** Degrees of a circle the lines follow: up in the middle, or down when negative. */
  curve?: number;
  outline: Paint | null;
  outlineWidth: number;
  shadow: Shadow | null;
}

export const SHAPES = ["rect", "ellipse", "triangle", "diamond", "hexagon", "octagon", "star", "shield", "heart", "banner", "custom"] as const;
export type ShapeKind = (typeof SHAPES)[number];

export interface Gradient {
  /** Colors after the fill, up to 4 (5 colors in all). */
  stops: Paint[];
  /** Older templates: one second color, read as the first stop. */
  to?: Paint | null;
  angle: number;
  /** Even bands instead of a blend. */
  sharp: boolean;
}

export interface Shadow {
  color: Paint;
  blur: number;
  x: number;
  y: number;
  opacity: number;
}

export interface Crop {
  x: number;
  y: number;
  zoom: number;
}

export interface ShowRule {
  field: string;
  op: FilterOp;
  value?: unknown;
}

export interface Component {
  id: string;
  name: string;
  kind: ComponentKind;
  x: number;
  y: number;
  w: number;
  h: number;
  rotation: number;
  opacity: number;
  hidden: boolean;
  locked: boolean;
  group: string | null;
  showWhen: ShowRule[];
  fill: Paint | null;
  gradient: Gradient | null;
  shadow: Shadow | null;
  stroke: Paint | null;
  strokeWidth: number;
  radius: number;
  shape: ShapeKind;
  shapeAssetId: string | null;
  text: string;
  font: FontStyle;
  padding: number;
  imageField: string | null;
  imageAssetId: string | null;
  fit: "cover" | "contain" | "stretch";
  crop: Crop;
  field: string | null;
  /** Cost: repeat the symbol per point, or one symbol with the number; missing = auto. */
  costStyle?: CostStyle;
  /** Shapes: draw the card's rarity icon (its silhouette in the fill) when the rarity has one; the shape is the fallback. */
  rarityIcon?: boolean;
  /** Symbols: how the number is repeated; missing = defaults. */
  symbols?: SymbolStyle;
  /** Text and keywords: the box takes the height of its text, and others make room. */
  grow?: Grow;
  /** Image: pixels over which the picture fades out at its edges. */
  softEdge?: number;
  /** How it mixes with what is drawn below it (CSS names). */
  blend?: BlendMode;
}

export type BlendMode = "multiply" | "screen" | "overlay" | "darken" | "lighten" | "hard-light" | "soft-light" | "color-dodge" | "color-burn" | "color" | "luminosity";

/** How a text box follows the height of its text. */
export interface Grow {
  direction: "down" | "up";
  /** The box is never lower or higher than this. */
  min: number;
  max: number;
  others?: { id: string; how: GrowHow }[];
}
/** Move out of the way; give up the room; or follow with the far edge (a panel behind the text). */
export type GrowHow = "move" | "shrink" | "stretch";

/** How a number is drawn as repeated symbols. */
export interface SymbolStyle {
  /** Most symbols drawn; a larger number shows one symbol and the number. */
  max: number;
  /** Also draw the symbols the number does not reach, in this color. */
  empty?: Paint;
  /** Space between symbols, as a part of their size. */
  gap: number;
}
export const DEFAULT_SYMBOLS: SymbolStyle = { max: 10, gap: 0.15 };
export const MAX_SYMBOLS = 30;

export interface TemplateData {
  description: string;
  width: number;
  height: number;
  cornerRadius: number;
  background: Paint | null;
  components: Component[];
  /** Text drawn between a card's tags (subtypes); missing = DEFAULT_TAG_SEPARATOR. */
  tagSeparator?: string;
}

/** What goes between tags on a card face when the template doesn't say. */
export const DEFAULT_TAG_SEPARATOR = " * ";

export interface LayoutOverride {
  hidden?: boolean | null;
  fontSize?: number | null;
  crop?: Crop | null;
  text?: string | null;
}

export interface TemplateVersion {
  templateId: string;
  version: number;
  data: TemplateData;
  note: string;
  createdAt: string;
}

export interface TemplateInfo {
  id: string;
  latestVersion: number;
  hasDraftChanges: boolean;
  cardCount: number;
  outdatedCount: number;
}

export interface VersionSummary {
  version: number;
  note: string;
  createdAt: string;
  cardCount: number;
}

export interface CardUpdate {
  cardId: string;
  name: string;
  fromVersion: number;
  unusedAdjustments: string[];
}

export interface UpdatePreview {
  templateId: string;
  version: number;
  cards: CardUpdate[];
  upToDate: number;
}

// ---------------------------------------------------------------- test bench
// Mirrors crates/cardforge-core/src/engine/{view,types,bench}.rs.

export type Viewer = { type: "player"; player: number } | { type: "developer" } | { type: "spectator" };
export type MatchStatus = { type: "playing" } | { type: "finished"; winners: number[]; reason: string };
export type MatchOutcome = { type: "won"; reason: string } | { type: "lost"; reason: string };

export interface MatchAmount {
  id: string;
  name: string;
  value: number;
}
/** Who plays together, and what a team shares. */
export interface TeamRules {
  /** The team of each player in seat order: 0 for the first team. */
  seats: number[];
  names?: string[];
  /** "together": a whole team has its turn at once. */
  turns?: "alternate" | "together";
  /** Resources the whole team has one amount of. */
  shared?: string[];
  seeHands?: boolean;
}

export interface MatchPlayerView {
  index: number;
  /** Its team, an index into the view's `teams`. */
  team?: number;
  resources: MatchAmount[];
  pools: MatchAmount[];
  outcome: MatchOutcome | null;
  /** The seat's name from the match setup. */
  name?: string;
  /** How the seat's deck looks. */
  style?: DeckStyle;
}
/** What the viewing player may do right now (only in a player's own view). */
export interface MatchActions {
  play: {
    instance: number;
    zones: string[];
    face?: PlayFace;
    x?: XRange;
    /** It can only be played on top of one of these cards. */
    onto?: number[];
    /** It can only be paid by picking some of these cards (given up to pay). */
    payWith?: number[];
    /** It gives up materials; the player may pick them. */
    materials?: boolean;
    /** The spaces it can go to when played to the board's zone. */
    spaces?: BoardSpace[];
  }[];
  activate: { instance: number; ability: string; x?: XRange }[];
  pass: boolean;
  nextPhase: boolean;
  endTurn: boolean;
  choose: boolean;
  concede: boolean;
  /** Manual draw: may draw a card from their deck now. */
  draw?: boolean;
  /** Face-down cards they may turn face up now. */
  reveal?: number[];
  /** Cards for sale they can buy now. */
  buy?: number[];
}
/** The combat system: what the viewer (for a developer, the player who has to act) can do in it. */
export interface CombatMoves {
  player: number;
  attack: { instance: number; targets: FightTarget[] }[];
  block: { instance: number; attackers: number[] }[];
  /** The attack waits for this player to go on. */
  fightOn: boolean;
}
/** A space of the board; `side` is the player whose part of a lane it is. */
export interface BoardSpace {
  column: number;
  row: number;
  side?: number | null;
}
export type FightTarget = { type: "card"; instance: number } | { type: "player"; player: number };
export type FightStep = "attackers" | "attacked" | "blockers" | "defended" | "split" | "first" | "damage";
export interface FightView {
  /** The attacking player. */
  player: number;
  step: FightStep;
  waitsFor?: number;
  attacks: { attacker: number; target: FightTarget; blockers: number[]; blocked: boolean; power: number; split: number[] }[];
}
export interface MatchKeywordView {
  id: string;
  name: string;
  values: Record<string, unknown>;
}
/** The X values a player can pick (and pay for) now. */
export interface XRange {
  min: number;
  max: number;
}
export interface ActivatedView {
  id: string;
  name: string;
  oncePerTurn: boolean;
  usedThisTurn: boolean;
  speed: Speed;
  fromFaceDown: boolean;
  /** "Pay X": the player picks X when using it. */
  xCost?: XCost;
  /** It can't be used where the card is, only in this zone ("play": any zone cards are played to). */
  onlyIn?: string;
}
/** How one changed value on a card was reached (`engine::explain`). */
export interface ValueExplain {
  /** Field key, or `$cost` for the card's whole cost. */
  field: string;
  label: string;
  printed: unknown;
  now: unknown;
  parts: ExplainPart[];
}
export interface ExplainPart {
  kind: "damage" | "change" | "set" | "add" | "x";
  amount?: number;
  value?: unknown;
  /** Names of the cards that did it, when the viewer may know them. */
  from?: string[];
  /** The card itself did it. */
  own?: boolean;
  lasts?: "phase" | "turn" | "turns" | "whileThere";
}
export interface MatchCardView {
  instance: number;
  cardId: string;
  /** The foil or version this copy is. */
  print?: string;
  name: string;
  cardTypeId: string;
  owner: number;
  controller: number;
  values: Record<string, unknown>;
  changed: string[];
  /** How each changed number was reached; missing when nothing changed. */
  explain?: ValueExplain[];
  keywords: MatchKeywordView[];
  counters: Record<string, number>;
  attachedTo: number | null;
  token: boolean;
  activated: ActivatedView[];
  tapped: boolean;
  faceDown: boolean;
  /** Face down and not the viewer's: cardId, name and cardTypeId are empty. */
  hidden: boolean;
  /** The card is its owner's leader (games with a leader rule). */
  leader?: boolean;
  /** Showing its back side; cardId is then `<card id>#back`. */
  flipped?: boolean;
  /** The card has an other side it can flip to or from. */
  canFlip?: boolean;
  /** How it would be played (card type and keywords); missing for hidden cards. */
  playFace?: PlayFace;
  /** The card's X, once it was played with one. */
  x?: number;
  /** The card is for sale in a market. */
  price?: { market: string; resource: string; amount: number };
  /** A market's card that nobody owns yet; owner and controller mean nothing. */
  common?: boolean;
  /** What the card remembers, in words. */
  memory?: { key: string; text: string }[];
  /** The space of the board it stands on. */
  place?: BoardSpace;
}
export interface MatchZoneView {
  zone: string;
  name: string;
  role: ZoneRole;
  owner: number | null;
  visibility: Visibility;
  count: number;
  cards: MatchCardView[] | null;
}
export type OptionView =
  | { type: "card"; instance: number; cardId: string | null; name: string | null; zone?: { zone: string; owner: number | null } }
  | { type: "player"; player: number }
  | { type: "label"; index: number; label: string };
export interface MatchChoiceView {
  player: number;
  prompt: string;
  min: number;
  max: number;
  options: OptionView[];
  /** Picking a space of the board: the space of each option. */
  spaces?: (BoardSpace | null)[];
  /** The card whose ability asks, when the viewer may see it. */
  source?: number;
}
export interface MatchStackView {
  id: number;
  controller: number;
  source: number | null;
  cardId: string | null;
  ability: string;
  text: string;
  /** `block`: the cards blocking this attack, not what it is aimed at. */
  targets: { key: string; values: OptionView[]; block?: boolean }[];
  respondsTo: number | null;
  answered: boolean;
}
export interface MatchLogLine {
  seq: number;
  turn: number;
  text: string;
  /** The engine event behind the line (redacted for the viewer). */
  event?: MatchEvent;
}
export interface ZoneRefView {
  zone: string;
  owner: number | null;
}
/** The engine events the table reacts to; other events have other types. */
export type MatchEvent =
  | { type: "cardPlayed"; instance: number | null; cardId: string | null; player: number; to: ZoneRefView; faceDown?: boolean }
  | { type: "cardMoved"; instance: number | null; cardId: string | null; from: ZoneRefView; to: ZoneRefView; cause: string; faceDown?: boolean }
  | { type: "effectApplied"; source: number | null; cardId: string | null; controller: number; ability: string; effect: string; targets: ({ type: "card"; instance: number } | { type: "player"; player: number })[] }
  | { type: "abilityResolved"; source: number | null; cardId: string | null; controller: number; ability: string }
  | { type: string; [k: string]: unknown };
export interface MatchView {
  viewer: Viewer;
  turn: number;
  activePlayer: number;
  firstPlayer: number;
  phase: { id: string; name: string; index: number };
  status: MatchStatus;
  developerMode: boolean;
  players: MatchPlayerView[];
  /** The teams, in games that have them. */
  teams?: { name: string; players: number[] }[];
  /** A whole team has its turn together. */
  teamTurns?: boolean;
  /** In a turn a whole team has together: teammates who could act now instead. */
  handOver?: number[];
  /** A secret phase going on: who still places cards, how many each placed, and the placed cards the viewer knows. */
  secret?: { picking: number[]; placed: number[]; cards: number[]; most: number; shown: boolean };
  zones: MatchZoneView[];
  stack: MatchStackView[];
  choice: MatchChoiceView | null;
  /** Whether this game lets players respond. */
  responses: boolean;
  /** With responses on: who may respond now, and who has passed in a row. */
  priority: { player: number; passed: number[] } | null;
  log: MatchLogLine[];
  /** Accepted commands so far; sent back with each command. */
  version: number;
  /** Cards outside a hand the rules let their controller try to play (a leader in its starting zone). */
  playableOutsideHand?: number[];
  actions?: MatchActions;
  /** How cards are drawn; `left`: what the active player may still draw themselves now. */
  draw?: { mode: DrawMode; limit: number; left: number };
  /** Whether players may turn their own face-down cards face up. */
  reveal?: boolean;
  /** The game's own words for card states, when it sets any. */
  terms?: GameTerms;
  /** Before the first turn: the player deciding whether to mulligan. */
  mulligan?: number;
  /** Steps waiting for a later moment. */
  later?: { id: number; controller: number; source: number | null; cardId: string | null; ability: string; when: string }[];
  /** The lanes or grid cards stand on (each card's `place`). */
  board?: { layout: "lanes" | "grid"; zone: string; columns: number; rows: number; names: string[] };
  /** Only in games with the combat system. */
  combat?: CombatMoves;
  /** The attack going on. */
  fight?: FightView;
  /** Match-wide states as they are now. `number`: the position of the value, or the number. */
  states?: { id: string; name: string; value?: string; number: number; text: string; description: string; color?: string }[];
  /** Bosses in this match: what is left counts from `full`; `phase` phases have begun. */
  bosses?: BossView[];
}
export interface BossView {
  player: number;
  resource: string;
  full: number;
  phases: { name: string; at: number }[];
  phase: number;
}
export interface BenchView {
  view: MatchView;
  seed: number;
  decks: string[][];
  commands: number;
  /** The format the match is played in; missing: the main one. */
  format?: string;
  /** The match's own table background (its campaign's or event's). */
  background?: Backing;
  error?: string;
  /** Who must act now: the chooser, then the responder, else the active player. */
  toAct: number;
  /** Seats the computer plays. */
  ai?: AiSeat[];
  /** The computer must act now; the screen asks it to with `aiStep`. */
  aiToAct?: boolean;
  /** The computer's last move, in words. */
  aiNote?: string;
  /** Developer test matches only: other moves the computer weighed for its last move, such as "end turn (-0.8)". */
  aiWeighed?: string[];
  /** How long to wait before the computer's next move (a person-like pace). */
  aiPauseMs?: number;
  /** What creator-made opponents said (talk lines), oldest first. */
  aiTalk?: TalkLine[];
  /** Developer test matches only: why the computer lost, once it has. */
  aiReport?: LossReport;
  /** Playtest notes on this match, in step order. */
  notes?: MatchNote[];
  /** The puzzle being played, when the match is one. */
  puzzle?: PuzzleView;
  /** The tutorial being played, when the match is one. */
  tutorial?: TutorialView;
  /** A developer match on this tutorial's board: its moves can become steps. */
  recordsTutorial?: string;
  /** Developer view only: what the player who must act can do now. */
  hints?: MatchActions;
  /** Test bench only: the history for undo, redo and looking back. */
  tools?: BenchTools;
}
/** A playtest note, pinned to a step of a match. */
export interface MatchNote {
  id: number;
  /** Commands played when it was written. */
  step: number;
  turn: number;
  text: string;
}
/** Why a computer player lost a developer test match. */
export interface LossReport {
  player: number;
  name: string;
  /** The main reason, in one sentence. */
  verdict: string;
  /** How the match ended for it. */
  how: string;
  /** It was set to avoid winning or not to defend. */
  onPurpose: boolean;
  /** What else the report found, most telling first. */
  points: string[];
  /** Its standing at the end of each round, in roughly cards of advantage (above 0: ahead). */
  standing: number[];
}
/** A line a creator-made opponent said at the table, after log line `seq`. */
export interface TalkLine {
  player: number;
  name: string;
  text: string;
  turn: number;
  seq: number;
}
/** How well the computer plays. Older saves may say "medium" or "hard": both are Normal now. */
export type AiLevel = "easy" | "normal";
/** A creator-made computer opponent's settings (`setup::opponents::AiOpponentData`). */
export type AiOpponentData = import("../opponents/model").OpponentData;
/** A board to start matches from (`setup::scenario::ScenarioData`). */
export type ScenarioData = import("../scenarios/model").ScenarioData;
export interface AiSeat {
  player: number;
  level: AiLevel;
  /** The creator-made opponent's name, when one plays the seat. */
  name?: string;
  /** What the computer read from the game's rules before the match. */
  study: string[];
  /** A creator-made opponent's staged goals now: on track, behind, met. */
  stages?: string[];
}
/** One accepted command of a test match. */
export interface HistoryStep {
  player: number;
  /** The command's type, such as "playCard". */
  kind: string;
  /** Log length after this command (its lines follow the previous step's). */
  logEnd: number;
}
export interface BenchTools {
  /** Log length before the first command. */
  startLog: number;
  history: HistoryStep[];
  /** Undone commands Redo can play again. */
  redo: number;
  /** Looking back: the step shown; the match itself is still at the end. */
  step?: number;
}
export interface ReplaySummary {
  file: string;
  name: string;
  savedAt: string;
  commands: number;
  seed: number;
  /** How many playtest notes it carries. */
  notes?: number;
}
export interface BenchSetup {
  decks: string[][];
  seed?: number | null;
  firstPlayer?: number | null;
  /** Developer test match (default). False: hotseat with the rules and hidden information enforced. */
  developer?: boolean;
  /** Who sits in each seat. */
  seats?: { name?: string; key?: string; ai?: AiLevel; style?: DeckStyle; prints?: Prints; secondaryPrints?: Prints }[];
  /** A creator-made computer opponent for each seat, by id (null: as the seat says). */
  opponents?: (string | null)[];
  /** Ask at every response window even if the rules auto-pass. */
  alwaysAsk?: boolean;
  /** Each player's leader card id (games with a leader rule). */
  leaders?: (string | null)[];
  /** Each player's secondary deck (games with a secondary deck rule): card ids, one per copy. */
  secondary?: string[][];
  /** Start from this scenario's board (its id) instead of a fresh deal. */
  scenario?: string | null;
  /** The format to play (`GameRules.formats`); missing: the main one. */
  format?: string | null;
  /** The match's own table background. */
  background?: Backing;
}
export type Position = "top" | "bottom" | "random";
export type MatchCommand =
  | { type: "nextPhase" }
  | { type: "endTurn" }
  | { type: "handOver"; player: number }
  | { type: "takeBack"; instance: number }
  | { type: "pass" }
  | { type: "drawCard" }
  | { type: "reveal"; instance: number }
  | { type: "buy"; instance: number }
  | { type: "playCard"; instance: number; zone?: string | null; onto?: number | null; payment?: number[]; poolPayment?: Record<string, number>; faceDown?: boolean; materials?: number[]; x?: number | null; space?: BoardSpace }
  | { type: "attack"; instance: number; target: FightTarget | null }
  | { type: "block"; instance: number; attacker: number | null }
  | { type: "splitDamage"; attacker: number; amounts: number[] }
  | { type: "fightOn" }
  | { type: "activate"; instance: number; ability: string; payment?: number[]; poolPayment?: Record<string, number>; x?: number | null }
  | { type: "choose"; options: number[] }
  | { type: "timeOut" }
  | { type: "discard"; instance: number }
  | { type: "concede" }
  | { type: "draw"; player: number; count: number }
  | { type: "moveCard"; instance: number; zone: string; owner: number | null; position?: Position }
  | { type: "shuffle"; zone: string; owner: number | null }
  | { type: "adjustResource"; player: number; resource: string; amount: number }
  | { type: "adjustPool"; player: number; element: string; amount: number }
  | { type: "setValue"; instance: number; field: string; value: unknown }
  | { type: "setState"; state: string; value: number }
  | { type: "setCardState"; instance: number; state: "tapped" | "faceDown" | "flipped"; value: boolean };

// ---- Addons (.cfaddon packages) ----

export type AddonType = "game" | "pack";
export type AddonStatus = "valid" | "incompatible" | "invalid";
export type NameChoice = "useExisting" | "rename" | "replace";
export type RulesChoice = "keep" | "replace";

export interface AddonManifest {
  manifestVersion: number;
  id: string;
  name: string;
  version: string;
  type: AddonType;
  author: string;
  description: string;
  license: string;
  tags: string[];
  cover?: string;
  compatibility: { minAppVersion: string; contentFormat: number; scriptingApi?: string };
  dependencies: { id: string; version: string; optional: boolean }[];
  conflicts: { id: string; reason: string }[];
  contents: Record<string, number>;
}

export interface BundledEffect {
  folder: string;
  id: string | null;
  name: string | null;
  version: string | null;
  permissions: string[];
  errors: string[];
  incompatible: string | null;
}

export interface AddonReport {
  path: string;
  status: AddonStatus;
  manifest?: AddonManifest;
  errors: string[];
  incompatible: string[];
  warnings: string[];
  counts: Record<string, number>;
  hasRules: boolean;
  effects: BundledEffect[];
  scripts: string;
}

export interface AddonConflict {
  itemKey: string;
  kind: string;
  name: string;
  message: string;
  choices: NameChoice[];
  default: NameChoice;
  /** The project's item is untouched demo content; replacing it needs no confirmation. */
  demo?: boolean;
}

export interface ChainStep {
  path: string;
  id: string;
  name: string;
  version: string;
  neededBy: string;
}

export interface InstallPlan {
  report: AddonReport;
  conflicts: AddonConflict[];
  rulesConflict: boolean;
  /** The project's rules are untouched demo rules. */
  rulesDemo?: boolean;
  blockers: string[];
  /** Dependencies installed first from the addon library, in order. */
  chain: ChainStep[];
}

export interface LibraryEntry {
  path: string;
  fileName: string;
  status: AddonStatus;
  manifest?: AddonManifest;
  problems: string[];
}

export interface AddonLibrary {
  directory: string;
  entries: LibraryEntry[];
}

export interface InstallOptions {
  includeCards: boolean;
  rules: RulesChoice;
  names: Record<string, NameChoice>;
  confirmed: boolean;
}

export interface InstallReport {
  addonId: string;
  name: string;
  version: string;
  preview: boolean;
  added: string[];
  replaced: string[];
  usedExisting: string[];
  renamed: string[];
  assetsAdded: number;
  assetsReused: number;
  effectsAdded: string[];
  effectsKept: string[];
  cardsAdded: number;
  /** Untouched demo cards that took the addon's version. */
  cardsReplaced?: number;
  cardsSkipped: string[];
  rules: string;
  warnings: string[];
  backup?: string;
  dependenciesInstalled: InstallReport[];
}

export interface InstalledAddon {
  id: string;
  name: string;
  version: string;
  type: AddonType;
  author: string;
  description: string;
  installedAt: string;
  items: number;
  edited: number;
}

export type UpdateChoice = "keepMine" | "takeTheirs" | "keepBoth" | "remove" | "keep" | "addBack" | "skip";
export type UpdateRowStatus = "updated" | "keptMine" | "conflict" | "added" | "removed" | "missing";

export interface ItemCopy {
  name: string;
  data: unknown;
}

export interface UpdateRow {
  key: string;
  kind: string;
  name: string;
  status: UpdateRowStatus;
  message: string;
  choices: UpdateChoice[];
  default?: UpdateChoice;
  mine?: ItemCopy;
  theirs?: ItemCopy;
}

export interface UpdateOptions {
  choices: Record<string, UpdateChoice>;
  includeNewCards?: boolean | null;
  confirmed: boolean;
}

export interface UpdatePlan {
  report: AddonReport;
  fromVersion: string;
  toVersion: string;
  downgrade: boolean;
  rows: UpdateRow[];
  unchanged: number;
  blockers: string[];
}

export interface UpdateReport {
  addonId: string;
  name: string;
  fromVersion: string;
  toVersion: string;
  preview: boolean;
  updated: string[];
  kept: string[];
  added: string[];
  removed: string[];
  detached: string[];
  skipped: string[];
  templatesPublished: string[];
  effectsUpdated: string[];
  effectsAdded: string[];
  assetsAdded: number;
  cardsUpdated: number;
  cardsAdded: number;
  rules: string;
  warnings: string[];
  backup?: string;
}

export interface RemovalReport {
  addonId: string;
  name: string;
  preview: boolean;
  removed: string[];
  kept: string[];
  rulesRemoved: boolean;
  effectsRemoved: string[];
  assetsRemoved: number;
  backup?: string;
}

export interface AddonProjectView {
  project: ProjectView;
  install: InstallReport;
}

// ---------------------------------------------------------------- decks

export interface DeckCardFilter {
  cardTypeId?: string | null;
  elementId?: string | null;
  keywordId?: string | null;
  rarityId?: string | null;
  tag?: string | null;
}

/** A custom deck-building rule: how many matching cards a deck may or must have. */
export interface DeckRule {
  name: string;
  filter: DeckCardFilter;
  min?: number | null;
  max?: number | null;
  /** "Or": a card also counts when it matches any of these. */
  orFilters?: DeckCardFilter[];
  /** Every card in the deck must match (min and max are then not needed). */
  everyCard?: boolean;
}

export interface DeckRules {
  minSize: number;
  maxSize: number | null;
  maxCopies: number | null;
  maxCopiesByRarity: Record<string, number>;
  /** Elements decks may use; missing or empty allows every element. */
  allowedElements?: string[];
  maxElements?: number | null;
  custom?: DeckRule[];
  /** Each deck picks one leader card; missing means decks have none. */
  leader?: LeaderRule;
  /** Players may also bring a secondary deck with its own rules; missing means none. */
  secondary?: SecondaryDeckRule;
}

/** A second deck each player may bring (an extra deck, a side pile...), with its own rules. */
export interface SecondaryDeckRule {
  /** What the game calls the main deck ("Primary", "Main deck"). */
  primaryLabel: string;
  /** What the game calls the second deck ("Secondary", "Extra deck"). */
  label: string;
  /** Zone the secondary deck starts the match in. */
  zone: string;
  /** Shuffled at the start of the match. */
  shuffle: boolean;
  /** Players must bring one to start a match. */
  required: boolean;
  /** Cards can be played straight from its zone, as from the hand. */
  playable?: boolean;
  /** Only cards of these types may be in it; empty or missing: any. */
  cardTypeIds?: string[];
  /** Cards of those types may only be in the secondary deck. */
  onlyThere?: boolean;
  minSize: number;
  maxSize: number | null;
  /** Copies of a card; null: the game's usual copy limits. */
  maxCopies?: number | null;
  /** Counted rules for secondary decks only. */
  custom?: DeckRule[];
  /** Cards that started in it go back to it instead of to a discard zone. */
  returnToIt?: boolean;
  /** How they go back: shuffled in (default) or on the bottom. */
  returnPlace?: "shuffle" | "bottom";
}

export type DeckKind = "primary" | "secondary";

/** Which cards may lead a deck. Every list that is set must be met. */
export interface LeaderEligibility {
  /** One of these card types. */
  cardTypeIds?: string[];
  /** One of these rarities. */
  rarityIds?: string[];
  /** Every one of these tags (tag fields, or words of a one-line text field). */
  tags?: string[];
}

export interface LeaderRule {
  /** What the game calls a leader ("Leader", "Commander", "Hero"…). */
  label: string;
  eligible?: LeaderEligibility;
  /** The leader counts toward the deck size. */
  countsTowardSize?: boolean;
  /** Zone the leader starts a match in; missing or empty: the hand. */
  startZone?: string;
  /** The leader can be played from its starting zone. */
  playableFromStart?: boolean;
  /** The leader never leaves its starting zone (needs a zone other than the hand). */
  stays?: boolean;
  /** Every card must match the leader's elements (cards with no element are always allowed). */
  matchElements?: boolean;
  /** Only check cards whose element cost names an element. */
  onlyElementCosts?: boolean;
  /** Elements always allowed, whatever the leader's elements. */
  alwaysAllowedElements?: string[];
  /** Leader cards may set their player's stats (see LeaderStats). */
  leaderStats?: boolean;
}

/** A leader's numbers for one resource; unset parts use the resource's own. */
export interface LeaderResourceStats {
  starting?: number;
  perTurn?: number;
  max?: number;
}

/** What a leader card sets for its player, stored in its values under CARD_LEADER_KEY. */
export interface LeaderStats {
  /** Resource id -> this leader's numbers. */
  resources?: Record<string, LeaderResourceStats>;
  startingHand?: number;
  drawPerTurn?: number;
  /** Shuffled into the deck when the match begins (not part of the saved deck). */
  startingCards?: { cardId: string; count: number }[];
  /** Deck limits only for decks this card leads. */
  deckRules?: DeckRule[];
  /** Main deck size for decks this card leads (replaces the game's). */
  deckMinSize?: number;
  deckMaxSize?: number;
  /** Secondary deck (games with one): size, card types allowed (replaces the rule's list) and extra rules. */
  secondaryMinSize?: number;
  secondaryMaxSize?: number;
  secondaryCardTypeIds?: string[];
  secondaryDeckRules?: DeckRule[];
}

export const CARD_LEADER_KEY = "$leader";

/** A card's back side (double-sided cards), stored in its values under CARD_BACK_KEY. */
export interface CardBackSide {
  /** false keeps the back's work stored while the card is single-sided; missing = on. */
  enabled?: boolean;
  /** info: more information (display only). face: its other side, played when flipped. */
  mode?: "info" | "face";
  /** Card type of an other side; missing = the front's. */
  cardTypeId?: string | null;
  /** Name on the back; empty uses the front's. */
  name?: string;
  /** Own template; missing = the card type's default back template, then the type's template. */
  templateId?: string | null;
  templateVersion?: number | null;
  layout?: Record<string, LayoutOverride>;
  values?: Record<string, unknown>;
  /** What small cards show where the back side faces the viewer. */
  smallView?: "backSide" | "cardBack";
  /** A flipped card stays flipped when it changes zone (other side only). */
  staysFlipped?: boolean;
}

export const CARD_BACK_KEY = "$back";

/** An alternate version of a card (full art, promo), stored in its values under CARD_VERSIONS_KEY. Looks only: rules always read the main card. */
export interface CardVersion {
  /** Stays the same for good: decks and collections name the version by it. */
  id: string;
  name: string;
  /** Own template; missing = the main card's. */
  templateId?: string | null;
  templateVersion?: number | null;
  /** Own layout adjustments; empty without an own template = the main card's. */
  layout?: Record<string, LayoutOverride>;
  /** Picture, text and rarity fields that differ from the main card. */
  values?: Record<string, unknown>;
  /** Percent of the copies pulled from packs that are this version. */
  packChance?: number;
}
export const CARD_VERSIONS_KEY = "$versions";

/** A picture on top of the one in a card's image field, for living cards. */
export interface LivingLayer {
  assetId: string;
  /** Percent of the most it can move, -100 to 100; below zero it moves away from the pointer. */
  move: number;
}
export interface LivingArt {
  /** How far the field's own picture, the layer at the back, moves. */
  move: number;
  /** From back to front. */
  layers: LivingLayer[];
}
/** Depth layers by image field, stored in a card's values (or those of its back side or a version) under CARD_LIVING_KEY. Looks only. */
export type Living = Record<string, LivingArt>;
export const CARD_LIVING_KEY = "$living";

/** `true` in a card's values keeps that one card out of decks and the collection. */
export const CARD_KEPT_OUT_KEY = "$keptOut";

/** Rules text written from the card's abilities, stored in its values (or its back side's) under CARD_AUTO_TEXT_KEY. */
export interface AutoText {
  /** The long text field that is filled. */
  field: string;
  /** List the card's keywords above its abilities. */
  keywords?: boolean;
}
export const CARD_AUTO_TEXT_KEY = "$autoText";
/**
 * How many copies of a card are which print. A print names a foil kind
 * (`holo`), a version (`v:full`) or both (`v:full+holo`); copies not counted
 * are plain.
 */
export type PrintCounts = Record<string, number>;
/** Print counts by card id. */
export type Prints = Record<string, PrintCounts>;
/** Suffix of a back side's id as a card of its own (a flipped card in a match). */
export const BACK_ID_SUFFIX = "#back";

export interface DeckEntry {
  cardId: string;
  count: number;
}

export interface Deck {
  id: string;
  name: string;
  description: string;
  isDemo: boolean;
  cards: DeckEntry[];
  /** The deck's leader card, for games with a leader rule. */
  leaderId?: string | null;
  /** Primary (missing) or secondary. */
  kind?: DeckKind;
  /** Primary decks: the secondary deck built together with this one. */
  secondaryId?: string | null;
  /** Which copies are foils or other versions (the leader's too). */
  prints?: Prints;
  /** The format the deck is built for (`GameRules.formats`); missing: the main one. */
  formatId?: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface DeckInput {
  id?: string | null;
  name: string;
  description: string;
  cards: DeckEntry[];
  leaderId?: string | null;
  kind?: DeckKind;
  /** Primary decks: the paired secondary deck. */
  secondaryId?: string | null;
  /** Which copies are foils or other versions. */
  prints?: Prints;
  /** The format the deck is built for; missing: the main one. */
  formatId?: string | null;
}

export type DeckProblemKind = "format" | "tooFew" | "tooMany" | "copies" | "missingCard" | "element" | "elementCount" | "rule" | "leader" | "leaderElement" | "locked" | "section" | "pool";

export interface LeaderReport {
  label: string;
  cardId: string | null;
  /** The leader's elements (element fields and element cost). */
  elements: string[];
  /** With "match the leader's elements" on: the elements cards may use. */
  allowedElements: string[];
  countsTowardSize: boolean;
}

export interface DeckProblem {
  kind: DeckProblemKind;
  message: string;
  cardIds?: string[];
}

export interface DeckRuleCount {
  name: string;
  count: number;
  min: number | null;
  max: number | null;
}

export interface DeckReport {
  valid: boolean;
  size: number;
  minSize: number;
  maxSize: number | null;
  elements: string[];
  rules: DeckRuleCount[];
  problems: DeckProblem[];
  /** Present when the game has a leader rule. */
  leader?: LeaderReport;
}

export interface DeckImport {
  deck: Deck;
  matchedByName: string[];
  unmatched: string[];
  /** The file was made for another game or project (its name): cards were matched by name. */
  otherSource?: string;
}

// ---- Addon export ----

export interface ExportDetails {
  id: string;
  name: string;
  version: string;
  type: AddonType;
  author: string;
  description: string;
  license: string;
  tags: string[];
}

export interface ItemRef {
  kind: SetupKind;
  id: string;
}

export interface ExportRequest {
  details: ExportDetails;
  items: ItemRef[];
  includeRules: boolean;
  cards: string[];
  copyDependencies: boolean;
}

export interface PlannedItem {
  kind: SetupKind;
  id: string;
  name: string;
  key: string;
  chosen: boolean;
  neededBy: string[];
  dependency?: string;
}

export interface ExportPlan {
  items: PlannedItem[];
  cards: { id: string; name: string; key: string; neededBy?: string[] }[];
  assets: { id: string; path: string; neededBy: string[] }[];
  effects: { id: string; name: string | null; version: string | null; bundled: boolean; usedBy: string[] }[];
  dependencies: { id: string; version: string; optional: boolean }[];
  rules: boolean;
  requiresZones: string[];
  requiresPhases: string[];
  previousVersion: string | null;
  suggestedVersion: string;
  errors: string[];
  warnings: string[];
}

export interface ExportDefaults {
  request: ExportRequest;
  exportedBefore: boolean;
  previousVersion: string | null;
  lastExportedAt: string | null;
}

export interface ExportResult {
  path: string;
  plan: ExportPlan;
  report: AddonReport;
}

// ------------------------------------------------------------------ publish

export type DeckMode = "premade" | "builder";

export interface PublishRequest {
  gameId: string;
  name: string;
  version: string;
  description: string;
  decks: string[];
  deckMode: DeckMode;
  coverAssetId: string | null;
  /** What the creator says about this version on the "What's new" page. */
  notes?: string;
  /** Players are not shown which cards an update changed. */
  hideChanges?: boolean;
  /** A version for testers, with a Report button. */
  tester?: boolean;
}

export interface PublishDefaults {
  request: PublishRequest;
  gameId: string;
  gameIdEditable: boolean;
  previousVersion: string | null;
  lastPublishedAt: string | null;
  lastPackageHash: string | null;
}

export interface PublisherKeyInfo {
  name: string;
  publicKey: string;
  fingerprint: string;
  createdAt: string;
  backedUpAt: string | null;
}

export interface PublishScreen {
  defaults: PublishDefaults;
  key: PublisherKeyInfo | null;
}

export interface PublishCheck {
  errors: string[];
  warnings: string[];
  cards: number;
  decks: number;
  assets: number;
  effects: number;
  gameId: string;
  hasKey: boolean;
}

/** Whether Homebrew Player came with this copy of Homebrew, to pack standalone games. */
export interface StandaloneInfo {
  available: boolean;
  /** "windows", "linux" or "macos": where a packed game runs. */
  platform: string | null;
  playerPath: string | null;
}

export interface StandaloneResult {
  path: string;
  /** The program's name in the zip, such as "Five Realms.exe". */
  program: string;
  gameId: string;
  version: string;
  platform: string;
  size: number;
}

export interface PublishResult {
  path: string;
  gameId: string;
  version: string;
  packageHash: string;
  publisher: PublisherKeyInfo;
  check: PublishCheck;
}

// ------------------------------------------------ opening card packs
// Homebrew Player opens packs for real; the studio's pack test opens them
// into a pretend collection. Both answer with these.

export interface CardOwnership {
  cardId: string;
  /** Copies pulled from packs (foils included). */
  pulled: number;
  /** Of those, foils and other versions by print. */
  foils?: Record<string, number>;
  /** Copies the player may use; null: as many as the deck rules allow. */
  allowed: number | null;
}

export interface PackStatus {
  enabled: boolean;
  /** Players can lack cards, from packs or from campaigns. */
  someLocked?: boolean;
  packsOpened: number;
  cards: CardOwnership[];
  /** Pack points the player has; null when packs are opened freely. */
  packsToOpen?: number | null;
  earning?: PackEarning;
  /** Money in the shop's currency; missing without a shop. */
  currency?: number | null;
  /** Shop decks bought, by deck id. */
  boughtDecks?: string[];
  /** The decks the shop sells. */
  shopDecks?: ShopDeckView[];
  /** Promises over several packs, and how close each is. */
  guarantees?: GuaranteeStatus[];
  /** Games with crafting: the player's material and each card's amounts. */
  crafting?: CraftStatus;
  /** The game's other currencies. */
  money?: Money[];
  /** Pack id -> packs from rewards, to open at no cost. */
  granted?: Record<string, number>;
}

export interface ShopDeckView {
  deckId: string;
  name: string;
  description: string;
  price: number;
  currency?: string;
  cardCount: number;
  coverCardId: string | null;
  cardIds: string[];
  bought: boolean;
  dates?: Dates;
}

export type PackPayment = "points" | "currency" | "granted";

export interface DeckPurchase {
  deckId: string;
  cards: PulledCard[];
  status: PackStatus;
}

export interface PulledCard {
  cardId: string;
  new: boolean;
  pulled: number;
  /** The foil kind this copy came out as. */
  foil?: string | null;
  /** The version of the card this copy is. */
  version?: string | null;
}
export interface PackOpening {
  packId: string;
  cards: PulledCard[];
  /** The same cards, pack by pack. */
  packs: PulledCard[][];
  status: PackStatus;
}

/** The pack test's pretend collection (kept by the screen, never saved in the project). */
export interface TestCollection {
  /** Copies pulled, by card id. */
  cards: Record<string, number>;
  /** Foil copies, by card id then foil kind id. */
  foils?: Record<string, Record<string, number>>;
  packsOpened: number;
  /** Pack id -> guarantee id -> packs since it last came true. */
  guarantees?: Record<string, Record<string, number>>;
  /** The crafting material. */
  dust?: number;
}

// ------------------------------------------------------------ card generator

export interface GenWeighted {
  id: string;
  weight: number;
  /** Rarities: extra power as a fraction (0.1 = 10%). */
  bonus?: number;
}
export interface GenRange {
  min: number;
  max: number;
}
export interface GenKeywordRule {
  keywordId: string;
  weight: number;
  points: number;
  pointsPerValue: number;
  value: GenRange;
  cardTypeIds: string[];
  elementIds: string[];
}
export interface GenCostRule {
  min: number;
  max: number;
  shape: "flat" | "low" | "middle" | "high" | "custom" | string;
  weights: Record<string, number>;
  ownElementShare: number;
  resourceId: string | null;
}
export type GenStatRole = "strength" | "drawback" | "fixed";
export interface GenStatRule {
  field: string;
  min: number;
  max: number;
  role: GenStatRole;
  points: number;
  fixed: number;
}
export interface GenStatLean {
  elementId: string;
  field: string;
  weight: number;
}
export interface GenPowerRule {
  slider: number;
  applyTo: "stats" | "cost" | "both" | string;
  base: number;
  perCost: number;
  calibrate: boolean;
  variety: "low" | "medium" | "high" | string;
  hybridBonus: number;
}
export type GenPattern = "damage" | "heal" | "draw" | "discard" | "buff" | "gain" | "destroy" | "sacrificeDraw" | "sacrificeCost" | "deathDamage" | "custom";
export interface GenAbilityRule {
  pattern: GenPattern | string;
  weight: number;
  amount: GenRange;
  target: string;
  cardTypeIds: string[];
  points: number;
  ability?: Ability | null;
  text?: string;
  label?: string;
}
export interface GenAbilityTargets {
  playZoneId: string | null;
  cardTypeId: string | null;
  damageField: string | null;
  buffField: string | null;
  playerResourceId: string | null;
  gainResourceId: string | null;
}
export interface GenTagValue {
  value: string;
  elementIds: string[];
}
export interface GenWordList {
  key: string;
  words: string[];
}
export interface Recipe {
  name: string;
  count: number;
  cardTypes: GenWeighted[];
  elements: GenWeighted[];
  colorlessShare: number;
  hybridShare: number;
  maxElements: number;
  hybridSets: string[][];
  keywords: GenKeywordRule[];
  keywordsPerCard: GenRange;
  cost: GenCostRule;
  stats: GenStatRule[];
  statLeans: GenStatLean[];
  power: GenPowerRule;
  rarities: GenWeighted[];
  abilities: GenAbilityRule[];
  abilitiesPerCard: GenRange;
  abilityTargets: GenAbilityTargets;
  customAbilityShare: number;
  customAbilityPoints: number;
  tags: { field: string; values: GenTagValue[] };
  setId: string | null;
  names: { mode: "words" | "numbered" | string; first: GenWordList[]; last: GenWordList[]; epithets?: GenWordList[]; patterns?: boolean };
  variety?: GenVariety;
}
export interface GenVariety {
  roles: boolean;
  triggers: boolean;
  targets: boolean;
  spread: boolean;
}
export interface GenSlot {
  cardTypeId: string;
  rarityId: string | null;
  cost: number;
  elementIds: string[];
  needsAbility: boolean;
  role?: string;
}
export interface GenPointLine {
  label: string;
  points: number;
}
export interface GeneratedCard {
  slot: GenSlot;
  cardTypeId: string;
  name: string;
  values: Record<string, unknown>;
  budget: number;
  spent: number;
  points: GenPointLine[];
  reserved: number;
  flag: "over" | "under" | null;
  problems: string[];
}
export interface GenCalibration {
  cardTypeId: string;
  cards: number;
  base: number;
  perCost: number;
  used: boolean;
}
export interface GenSummary {
  byCost: Record<string, number>;
  byElement: Record<string, number>;
  byRarity: Record<string, number>;
  byType: Record<string, number>;
  hybrids: number;
  averageBudget: number;
  flagged: number;
  withProblems: number;
  needsAbility: number;
}
export interface GenPreview {
  seed: number;
  cards: GeneratedCard[];
  summary: GenSummary;
  calibration: GenCalibration[];
  warnings: string[];
}
export interface GenCreateReport {
  batchId: string;
  created: number;
  skipped: string[];
  cardIds: string[];
}
export interface GenBatch {
  batchId: string;
  recipe: string;
  createdAt: string;
  seed: number;
  cards: number;
  edited: number;
}
export interface GeneratedNotes {
  batchId: string;
  recipe: string;
  seed: number;
  createdAt: string;
  budget: number;
  spent: number;
  points: GenPointLine[];
  needsAbility: boolean;
  reserved: number;
  abilities: number;
  fingerprint: string;
}
export interface RecipeItem {
  id: string;
  name: string;
  recipe: Recipe;
  createdAt: string;
  updatedAt: string;
}
export interface RecipeImport {
  recipe: Recipe;
  missing: string[];
}
/** A deck holding a card about to go to the trash. */
export interface DeckUse {
  deckId: string;
  deckName: string;
  cardId: string;
  cardName: string;
  copies: number;
  leader: boolean;
}
/** Something else that names a card about to go to the trash. */
export interface CardUse {
  cardId: string;
  cardName: string;
  usedBy: string;
}
/** What trashing cards would leave pointing at nothing. */
export interface TrashImpact {
  decks: DeckUse[];
  uses: CardUse[];
}
