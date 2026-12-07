# Decisions log

Finalized decisions, newest first. Changes to these need approval.

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-07 | Phase 7 plan approved by the project owner: [plan](https://claude.ai/artifact/2aNcCPxMCZLKYN23Npfbu6). Responding, the game table, signed `.cfgame` publishing and a separate CardForge Player program with standalone export | Owner review |
| 2026-12-07 | Responding is a rules setting, off by default; matches with it off run the old code path unchanged | Existing projects and tests keep their exact behavior and state hashes |
| 2026-12-07 | Negate cancels the entry an ability responds to (recorded on the stack entry) instead of a new target kind for stack entries | Covers counters and negation without changing every effect that handles targets |
| 2026-12-07 | Addon installs: name clashes default to rename ("Fire (Addon name)"), project rules are kept by default, sample cards are off by default, and replacing anything needs confirmation | Installing an addon never silently changes what the user already has |
| 2026-12-07 | The install preview is the real install inside a rolled-back transaction; the install writes a pre-addon backup and removes copied files if it fails | The preview cannot differ from the install, and a failed install leaves the project as it was |
| 2026-12-07 | Installed items are tracked in `addon_items` with a copy of the installed name and data and its SHA-256 | Updates (milestone 4) can tell user edits from addon content without a diff of every field |
| 2026-12-07 | Demo content is the official addon `cardforge.demo`, built from `demo.json`; only official packages may keep their own ids | Saved demo decks keep working, and the demo goes through the same install path as any addon |
| 2026-12-07 | Installing the same addon twice is refused until updates arrive in milestone 4 | No half-designed update path in the meantime |
| 2026-12-07 | Decks are stored per project (migration 5) as card ids with counts; decks may be saved while they break the rules, and are checked against the game's deck rules when shown and before a match | Approved plan; works in progress should be saveable, and rule changes should not destroy decks |
| 2026-12-07 | Copy limit precedence: the card type's limit, else the lowest matching rarity limit, else the game's limit | The most specific rule wins |
| 2026-12-07 | Deck rules are data (sizes, copies, allowed elements, most elements, counted rules with a filter and a minimum/maximum), not scripts | Visual editing first; covers common limits without code |
| 2026-12-07 | Deck files (`.cfdeck`, format `cardforge-deck` v1) carry card names next to ids; import matches by id, then by name | Decks can move between projects whose cards have other ids |
| 2026-12-07 | The demo rules' minimum deck size is 15 (was 30) | Keeps the 15-card demo decks valid |
| 2026-12-07 | Test matches use saved decks and refuse decks that break the deck rules, with a developer "allow" switch | Players must pick valid decks before matches; testing still needs unfinished decks |
| 2026-12-07 | Addons plan approved by the project owner: [plan](https://claude.ai/artifact/1PEiQ9uBZFdVaxdMAwwEzn). New core module `addons`; addons start after Phase 5 and before the Deck Builder; packs cannot bring rules in version 1; `.cfeffect` becomes an effects-only addon; a global addon library folder; signing waits for Phase 9 | Owner review |
| 2026-12-07 | Addon content is the rule set format with stable item keys (`element.fire`) in place of project ids; any text value equal to a key is a reference, assets are referenced by package path, dependency items as `addon:key` | Reuses the rule set data and remapping; keys survive renames, so updates can recognise items |
| 2026-12-07 | Checking an addon installs its content into a throwaway in-memory database with the normal validators and reference checks | A package that passes cannot fail an install into an empty project for content reasons; no second validator to keep in step |
| 2026-12-07 | Addon files are limited to 50 MB each (the plan said 200 MB) | Matches the asset import limit, so every packaged file can be installed |
| 2026-12-07 | Effects bundled in an addon must use the addon's namespace (the first part of its id) | One author cannot ship effects under another author's ids |
| 2026-12-07 | Tapped and face down are engine card states (not fields or keywords), cleared on zone change; face-down identity is removed from other players' views by the engine | Approved by the project owner; hidden information must be enforced by the engine, and many card games use both states |
| 2026-12-07 | A face-down card's abilities do not work until it is turned face up | Face-down cards are unknown to opponents, so their abilities cannot reveal them; `turnedFaceUp` covers "flip" effects |
| 2026-12-07 | Coin flips are a step decided at resolution with the match's seeded generator | Replays and later multiplayer get the same result |
| 2026-12-07 | "You may" and "choose one" are steps answered while an ability is prepared (after targets, before the stack), stored on the stack entry, and only allowed at the top level or inside other decisions | Requested by the project owner; answering before resolution keeps resolution a single run (needed for replays and later multiplayer) and keeps paid costs like activated-ability costs |
| 2026-12-07 | "Go to phase" is a built-in effect that skips forward (later phase this turn, or end the turn) once the stack is empty; it never goes back | Covers "end your combat phase"; moving forward only cannot create endless turns |
| 2026-12-07 | The demo's combat is a keyword (Fighter) made of ordinary activated and triggered abilities, not engine code | Combat stays a game rule the creator can change; the engine still has no built-in combat |
| 2026-12-07 | Demo decks are a core data file, added as saved decks with the demo content | Requested by the project owner; the Deck Builder stores decks |
| 2026-12-07 | The test bench is one developer match per open project, held by the app and driven only by engine commands; a refused command returns the unchanged view with an error | The game table and multiplayer will use the same commands; the screen never falls out of step with the match |
| 2026-12-07 | Editable type lines use ordinary fields (a Supertype text field and a Subtypes tags field) and optional `[...]` parts in template text; effects find cards by tag | Chosen by the project owner; no data model change, and any game can name and use these fields its own way |
| 2026-12-07 | The plain-language preview is generated in the interface from the ability data, not stored | It always matches the ability; the creator's own card text is stored separately and never overwritten |
| 2026-12-07 | One effect library command (`effect_library`) describes built-in and Lua effects in the same shape | The editor generates every settings form the same way and cannot tell official and custom effects apart |
| 2026-12-07 | The condition editor is shared by summoning requirements and ability conditions, offering only the types each place accepts | One editor to learn; the core still validates each place |
| 2026-12-07 | Demo gains a Rally keyword with a value and working abilities on Fireball, Healing Rain and Iron Blade; Swift, Guard and Ranged stay labels | Shows real behaviors without inventing combat rules the engine does not have |
| 2026-12-07 | Scripts never change the match directly; `cardforge.actions` queues built-in effects applied after the script succeeds | One set of rules for visual and scripted effects; failed scripts change nothing; replays stay exact |
| 2026-12-07 | Scripts read through the controller's own board view and may only act on cards they can see or were given | Hidden information is enforced by the engine for scripts too |
| 2026-12-07 | One Lua state per command, created only when a script runs, with a fresh environment per run | Keeps matches thread-safe (`Send`) and costs nothing for matches without scripts |
| 2026-12-07 | Effect `kind` (action, condition, payment) in the manifest, defaulting to action | Existing manifests stay valid; the place an effect is used can be checked |
| 2026-12-07 | API 1.0 `state.get/set` became per-match scratch values private to each effect | 1.0 scripts keep running; effects cannot read each other's values |
| 2026-12-07 | A recorded effect version stays until the user accepts a new one | A major version change keeps warning until someone checks the settings |
| 2026-12-07 | Triggered abilities are found by reading the event log after each action and queued active player first (APNAP), then put on the stack; targets are chosen as an ability goes on the stack and checked again when it resolves | One place finds triggers for every event; the order is the common TCG convention and repeatable |
| 2026-12-07 | Ongoing abilities are rebuilt from scratch after every action and make no log entries | Their effect always matches the board; no bookkeeping to go stale |
| 2026-12-07 | Any change to a card (damage, modifiers, counters) ends when it changes zone; attached cards move with their card and come off when it leaves play | Common rule across TCGs; keeps state small and predictable |
| 2026-12-07 | At most 200 abilities resolve per command | Stops endless trigger loops without freezing the app |
| 2026-12-07 | The turn passes only after "end of turn" abilities resolved (`nextTurn` in the state) | End-of-turn and start-of-turn abilities resolve in the right order |
| 2026-12-07 | Payment cards for sacrifice are chosen by the player in the play command (`payment`); every chosen card must be needed. Pools pay "any element" automatically unless the player gives a split | Payment is explicit and checkable before anything changes |
| 2026-12-07 | Card types can set an "after play" zone instead of the engine treating spells specially | No card type name is special; one-time cards are the creator's rule |
| 2026-12-07 | Turn draw happens in a configurable phase (`turn.drawPhase`, default the first phase); state checks are a rules setting | No phase name is treated specially; "card at 0 health leaves play" is the creator's rule, not the engine's |
| 2026-12-07 | Players only receive per-player views; hidden zones show counts, log events lose hidden card identities, and the random generator's state is never sent | Hidden information is enforced by the engine, as multiplayer will need |
| 2026-12-07 | Instance numbers are assigned after the starting shuffle | Numbers reveal nothing about deck order or card identity |
| 2026-12-06 | Phase 5 plan approved by the project owner: [plan](https://claude.ai/artifact/GKiyRVC3L2fKS5GNgZNgqx). New core modules `engine` and `effects` with commands, events and per-player views | Owner review; the engine stays headless and reusable by a future server |
| 2026-12-06 | Official primitive effects are written in Rust behind the same manifest interface as Lua effects | Speed and testability; the editor and engine treat both the same |
| 2026-12-06 | Abilities live inline on cards (Abilities field kind); keywords are the reusable form and can declare parameters, so one keyword carries different numbers per card (`{Cheaper 2}`) | Requested by the owner: the same keyword with different amounts on different cards |
| 2026-12-06 | Triggered abilities resolve as a stack (last triggered first). A queue option may come in a much later version, kept behind one setting | Owner's choice |
| 2026-12-06 | Lua API 1.1 is additive; standing rule: never break old APIs when it can be avoided | Owner's rule; existing custom effects keep working |
| 2026-12-06 | Element costs use per-player element pools with a payment method per card type: spend from pool, sacrifice cards, attached cards, count only, or custom; an element may instead be backed by a resource. Evolution uses a new "Place on a card" condition | Owner asked for maximum flexibility: land-style, tribute or level, and energy or evolution systems |
| 2026-12-06 | Element interactions on multi-element cards check every pair by default, with an option for the first element only | Owner's choice, kept flexible |
| 2026-12-06 | The game-state core (milestone 1) is built before the effect editor, with a plain test bench before the full table | Tests the data model with real play early |
| 2026-12-07 | Fills blend or split up to 5 colors; a new "All element colors" paint expands to the card's elements in order | Requested by the project owner so multi-element cards show every element color automatically; older one-color gradients are read as the first stop |
| 2026-12-06 | Designer upgrade approved by the project owner before the mechanics engine: gradients, shadows, text outlines, badge shapes, uploaded icons as shapes, frame styles, multi-select, groups, align and distribute, copy and paste | Owner asked for richer cards; all additions are optional template fields, so existing templates load unchanged |
| 2026-12-06 | Custom shapes are drawn as an alpha mask of the icon filled with the component's paint | One icon works with element color, gradients and shadows; no recoloring of the file |
| 2026-12-06 | Groups are a `group` key on each component, not nested layers | Keeps the flat component list (per-card adjustments, versions and rule sets need no change) |
| 2026-12-06 | The designer clipboard lives in the app's local storage, not the system clipboard | Works offline across templates and projects without clipboard permissions |
| 2026-12-06 | Templates are a seventh setup kind with the same table shape; published versions are immutable rows in `template_versions` | Reuses the generic setup code (references, delete checks, rule sets); versions give safe, reviewable updates |
| 2026-12-06 | Cards are pinned to a template version and only move to a newer one when the user applies the update (all, selected, or one card) | Template changes must never unexpectedly change existing cards |
| 2026-12-06 | Per-card layout adjustments are stored on the card by component id, separate from the template | A card can be tweaked without forking its template; adjustments survive updates while the layer exists |
| 2026-12-06 | One SVG renderer in TypeScript draws the library, editor preview, designer and PNG export; the game table will use it too | One rendering system for editing and play, as the project requires; SVG scales cleanly and rasterizes in the WebView |
| 2026-12-06 | Element color uses the card's first element; element fields keep their order | Requested by the project owner for multi-element cards |
| 2026-12-06 | `{Keyword}` in text counts as having that keyword (case-insensitive), in the core and the renderer | Lets creators write keywords inline; the same rule drives filters, the editor hint and bold rendering |
| 2026-12-06 | Rule set files carry each template's latest published version, not its draft | Shared files contain only finished layouts |
| 2026-12-06 | Phase B approved by the project owner; Template Designer phase started with the owner's additions (template picker, type default template, element color, multiple elements, element cost, keywords in text, length limits) | Owner review |
| 2026-12-06 | Values that do not fit a card's new type are parked on the card, not dropped | No data loss on type change; the user decides what to put back or discard |
| 2026-12-06 | Deleting a card moves it to a trash; permanent deletion only from the trash, with confirmation and an audit entry | Never delete user content without confirmation |
| 2026-12-06 | Card search uses SQLite FTS5 kept in sync by triggers; filters and sorting run in Rust over the matches | Fast text search with no extra dependency; 10,000 cards filter and sort in about 70 ms. Revisit with generated columns if projects grow past roughly 50,000 cards |
| 2026-12-06 | Card import always runs in a transaction; the preview is the same import rolled back | The preview report cannot differ from what the import does |
| 2026-12-06 | Phase A approved by the project owner; Phase B (Card Management) started | Owner review |
| 2026-12-06 | Phase order changed: Game Configuration (Phase A) before Card Management (Phase B), then templates, mechanics, decks, game, multiplayer | Requested by the project owner; card types and elements are defined before cards and templates are built on them |
| 2026-12-06 | Six setup tables with an identical shape plus a typed JSON document per item | One generic code path for six kinds; the documents can evolve without schema changes |
| 2026-12-06 | All cross-references found by one function (`setup::refs::collect`) | Save checks, delete checks, usage lists and the setup check cannot disagree |
| 2026-12-06 | Deleting is refused while an item is in use; only element interactions and rarity copy limits are cleaned automatically | Never silently breaks user content |
| 2026-12-06 | Demo content is a rule set file imported through the normal import path, flagged `is_demo`; editing an item clears the flag | One import path; demo removal never touches what the user changed |
| 2026-12-06 | Element interactions are free labels, not fixed strong/weak values | What an interaction does belongs to effects and rules, not to the element |
| 2026-12-06 | WebView2 delivered by the embedded bootstrapper, not the 127 MB offline installer | Windows 10 and 11 ship WebView2; keeps the installer small. Revisit if users report offline PCs without WebView2. |
| 2026-12-06 | Own migration runner instead of `rusqlite_migration` | Needs pre-migration backups and a report of applied steps; about 60 tested lines |
| 2026-12-06 | Effect manifests validated in Rust; JSON Schema shipped as an editor aid only | One authoritative validator; avoids a schema-engine dependency |
| 2026-12-06 | No Zustand or TanStack Query yet | Phase 1 state is small (app info, config, open project); a React context is enough. Revisit in Phase 2 when card lists arrive. |
| 2026-12-06 | `CARDFORGE_DATA_ROOT` environment override | Lets tests run against a throwaway profile; also a basis for a future portable mode |
| 2026-12-06 | Code lives in the existing `luxastudios-tech/Card-Crafter` repository | Requested by the project owner |
| 2026-12-06 | Phase 1 architecture approved | [Architecture proposal](https://claude.ai/artifact/VWsfn1D3FLHRcUjtKkSgpC): Tauri 2 + React/TypeScript + headless Rust core, per-project SQLite, Lua 5.4 via mlua, NSIS per-user installer built by GitHub Actions |
