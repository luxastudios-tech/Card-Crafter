# Decisions log

Finalized decisions, newest first. Changes to these need approval.

| Date | Decision | Reason |
| --- | --- | --- |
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
