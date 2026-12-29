# Homebrew

Homebrew is a desktop studio for designing and playtesting your own trading card games. It runs offline, and each game lives in its own portable project folder.

**Status:** Phase 1 (Foundation), Phase A (Game Configuration), Phase B (Card Management), the Template Designer and Phase 5 (Mechanics) are built: the app shell, project system, database, assets, configuration, effect discovery, a Lua sandbox proof of concept, a Windows installer, game setup (card types, elements, resources, keywords, summoning requirements, rarities and rules) with optional demo content, and a card editor and library with search, filters, bulk edit, trash, JSON/CSV import and export, and a visual card template designer with frame styles, gradients, shadows, badge shapes, uploaded icon shapes, multi-select, groups, copy and paste, versions, per-card adjustments, element colors, multi-element cards, element costs and PNG export. The mechanics engine runs abilities built in a visual editor (triggers, conditions, targets, steps, keyword behaviors), custom Lua effects (actions, conditions, payments) in a sandbox, and a test bench where both sides of a match can be played with three ready-made demo decks. The Deck Builder comes next, once approved.

## Quick start (Windows)

1. Download `CardForge_x.y.z_x64-setup.exe` from the latest CI run (Actions, then **CardForge-windows-installer**) or a release.
2. Run it. It installs for your user only, so no admin rights are needed. Windows SmartScreen may warn because the installer is not code-signed yet: choose **More info**, then **Run anyway**.
3. Start Homebrew, open **Projects**, and click **New project**.

Your projects are stored in `Documents\CardForge\Projects`. Settings and logs are stored in `%APPDATA%\com.cardforge.app`. Updating or uninstalling Homebrew never touches either location.

## Developing

Requirements: Rust (stable), Node.js 22, and on Windows the WebView2 runtime (preinstalled on Windows 10 and 11).

```bash
npm run setup        # installs the Tauri CLI and ui/ dependencies
npm run dev          # launches Homebrew with hot reload
npm test             # Rust core tests + UI tests
npm run build        # release build + Windows installer (target/release/bundle/nsis)
```

See [docs/development.md](docs/development.md) for end-to-end tests and the install check.

## Repository layout

```
crates/cardforge-core   headless Rust core: projects, database, assets, config, extensions, Lua
crates/cardforge-app    Tauri desktop shell: window, commands, asset protocol
plugins/assistant       the creator assistant, an official plugin built apart from Homebrew
ui/                     React + TypeScript interface
builtin/effects/        official effects shipped with the app
e2e/                    WebdriverIO tests against the real app
scripts/                Windows install check
docs/                   documentation (start with docs/architecture.md)
```

## Documentation

| Topic | File |
| --- | --- |
| **User guide: making a game end to end** | [docs/user-guide.md](docs/user-guide.md) |
| **Writing custom effects in Lua (guide and reference)** | [docs/lua-guide.md](docs/lua-guide.md) |
| Architecture and modules | [docs/architecture.md](docs/architecture.md) |
| Project folder format | [docs/project-format.md](docs/project-format.md) |
| Database | [docs/database.md](docs/database.md) |
| Game setup (card types, elements, resources, keywords, requirements, rules, demo content, rule sets) | [docs/game-setup.md](docs/game-setup.md) |
| Cards (editor, library, search, bulk edit, trash, JSON and CSV import and export) | [docs/cards.md](docs/cards.md) |
| Card generator (recipes, power slider, rarity spread, generated notes, batches) | [docs/card-generator.md](docs/card-generator.md) |
| Templates (designer, components, colors, versions and updates, per-card adjustments, PNG export) | [docs/templates.md](docs/templates.md) |
| Visual effects (animations when cards are played, act or are destroyed) | [docs/visual-effects.md](docs/visual-effects.md) |
| Sound effects and music | [docs/sound.md](docs/sound.md) |
| Assets | [docs/assets.md](docs/assets.md) |
| Configuration | [docs/configuration.md](docs/configuration.md) |
| Extensions (custom effects) | [docs/extensions.md](docs/extensions.md) |
| Official plugins (signed programs; the creator assistant) | [docs/plugins.md](docs/plugins.md) |
| Purchases (selling things in a game for real money, with codes) | [docs/purchases.md](docs/purchases.md) |
| Addons (shareable `.cfaddon` game packages) | [docs/addons.md](docs/addons.md) |
| Publishing (signed `.cfgame` games, publisher key) | [docs/publishing.md](docs/publishing.md) |
| Live updates (new versions and news from a creator's web address) | [docs/live-updates.md](docs/live-updates.md) |
| Homebrew Player and standalone game zips | [docs/player.md](docs/player.md) |
| Online play (how a match between computers works, and what is safe) | [docs/online.md](docs/online.md) |
| Card packs (unlocking cards by opening packs in published games) | [docs/card-packs.md](docs/card-packs.md) |
| Lua scripting API and security (technical) | [docs/scripting.md](docs/scripting.md) |
| Development, testing, packaging | [docs/development.md](docs/development.md) |
| Decisions log | [docs/decisions.md](docs/decisions.md) |
| Known issues | [docs/known-issues.md](docs/known-issues.md) |

## License

Homebrew's source code is **all rights reserved** (source-available). You can read it and use official releases to make and play your own games, but you can't copy or redistribute the code without permission. See [LICENSE](LICENSE).

Anything you make with Homebrew, such as games, cards, templates, artwork, decks, addons and custom Lua effects, belongs to you. The license makes no claim on it.

Using Homebrew means agreeing to the [terms of use](TERMS.txt), which Homebrew shows before the first start. Homebrew Player has [terms of its own](PLAYER-TERMS.txt), and each game asks its players to accept the terms of its creator. How that works: [docs/terms.md](docs/terms.md).
