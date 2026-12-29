# Development, testing and packaging

## Requirements

- Rust stable (1.91 or newer)
- Node.js 22
- Windows: WebView2 runtime (preinstalled on Windows 10 and 11) and the MSVC build tools
- Linux: `libwebkit2gtk-4.1-dev libsoup-3.0-dev librsvg2-dev libayatana-appindicator3-dev`

## Common commands (from the repository root)

| Command | What it does |
| --- | --- |
| `npm run setup` | Installs the Tauri CLI and the `ui/` packages |
| `npm run dev` | Starts the Vite dev server and launches Homebrew with hot reload |
| `npm test` | `cargo test --workspace` and the UI tests |
| `npm run lint` | Clippy with warnings as errors, and the TypeScript check |
| `npm run build` | Release build and Windows installer in `target/release/bundle/nsis/` (without Homebrew Player) |
| `npm run build:installer` | Windows: release Homebrew Player, then the installer with the Player inside |
| `npm run dev:player`, `npm run build:player` | Homebrew Player with hot reload, or its release program |
| `npx tauri build --debug --no-bundle` | Debug app with the UI embedded, used by the end-to-end tests (set `TAURI_APP_PATH=crates/cardforge-app` or `crates/cardforge-player` to pick the program; the repository has two) |

## Tests

| Layer | Location | Run with |
| --- | --- | --- |
| Core unit and integration tests (config, projects, database, assets, backups, extensions, Lua sandbox, game setup, cards, templates and the game engine) | `crates/cardforge-core/src`, `crates/cardforge-core/tests` | `cargo test -p cardforge-core` |
| Stress matches: random games with random abilities, played by random commands and by the computer, checked after every command (nothing is lost or left hanging, hidden cards stay hidden, offered actions are accepted, saves and replays match) | `crates/cardforge-core/tests/soak.rs` | part of the core tests; for a longer hunt set `SOAK_MATCHES`, `SOAK_SEED` (first seed), `SOAK_COMMANDS` (per match) and `SOAK_SECONDS` (time limit), and run `cargo test --release -p cardforge-core --test soak` |
| Online matches over real connections on this computer: a whole match, a lost connection, closing either app and going on, a relay, refusals, lobbies on the network | `crates/cardforge-net/tests/network.rs` | `cargo test -p cardforge-net --test network` |
| Online matches between two simulated computers: whole matches, time limits, claimed wins, saved matches, changed apps, a cheating host, and a search of every message for hidden cards | `crates/cardforge-net/tests` | `cargo test -p cardforge-net` |
| UI component tests (navigation, project creation, settings, error states, game setup screens, card library, card editor, trash, import and export, template renderer rules, shapes, gradients, shadows, frame styles, arranging, template list and designer, multi-select, groups, copy and paste) | `ui/src/*.test.tsx` | `cd ui && npm test` |
| End to end, against the real app binary (launch, navigation, create project, asset protocol, settings, restart persistence, shutdown, game setup, card editor, search, trash, card import and export, rendered card grid, template designer, publish and update, card template picker, PNG export, frame styles, uploaded icon shapes, multi-select and groups, the test bench, test bench undo, history and replays, deck stats, responding, the leader deck rule, the demo decks, match setup rules (mulligans, opening deals, words for card states, new win conditions), the pack test, card looks and printing (artist credits, repeating symbols, worst case, saved frames, playtest slips, Tabletop Simulator)) | `e2e/specs` | see below |
| Windows install check (silent install, first launch, data outside install folder, Homebrew Player installed, reinstall, uninstall) | `scripts/windows-install-check.ps1` | CI, or locally after `npm run build:installer` |
| Homebrew Player end to end (standalone launch, hotseat match, decks, updates) | `e2e/specs/player` | `npm run test:player` in `e2e/` after building the Player |
| Windows standalone game check (unpack and run, update keeps decks, other publisher refused) | `scripts/windows-standalone-check.ps1` | CI, or locally after `npm run build:player` |

### End-to-end tests

```bash
cargo install tauri-driver --locked
npx tauri build --debug --no-bundle
cd e2e && npm install
npm test                       # Linux: wrap in xvfb-run -a when there is no display
```

On Windows, also set `NATIVE_DRIVER` to an `msedgedriver.exe` that matches your WebView2 version. Each run uses a fresh temporary profile through `CARDFORGE_DATA_ROOT`, so your real projects and settings are never touched. Set `E2E_SCREENSHOTS=<folder>` to save screenshots.

## Continuous integration

`.github/workflows/ci.yml` runs on every push to `main`, on pull requests and on tags:

- **Linux:** all Rust tests, Clippy, the UI type check and tests, debug builds of Homebrew and Homebrew Player, and the end-to-end tests of both under Xvfb.
- **Windows:** core tests, UI tests, the release Player and the installer with the Player inside, the install check script, the standalone game check (its demo zip is uploaded as **FiveRealms-standalone-windows**), and the end-to-end tests with Edge WebDriver (non-blocking for now, and stopped after the first one when it cannot start; the run then shows a "NOT TESTED" step, see known issues). The installer is uploaded as the **CardForge-windows-installer** artifact, and attached to a GitHub release for `v*` tags.

`.github/workflows/assistant.yml` builds and tests the assistant plugin on Windows when it or the plugin host changes, and uploads it unsigned as **assistant-plugin-windows-unsigned** (see [plugins.md](plugins.md)).

## Packaging

- Installer: NSIS, per-user (`installMode: currentUser`), installing to `%LOCALAPPDATA%\CardForge`. No admin rights needed.
- Official effects ship as resources (`builtin/effects/`), and so does Homebrew Player (`player/cardforge-player.exe`), for standalone game exports.
- WebView2: the installer embeds Microsoft's bootstrapper. Windows 10 and 11 already include WebView2, so normally nothing is downloaded. On a PC without WebView2 the bootstrapper needs internet once. See [known-issues.md](known-issues.md).
- The installer and uninstaller only touch the install folder. Settings, logs, projects and custom effects stay in user folders. The install check script verifies this in CI.
- Code signing is not set up yet, so SmartScreen shows a warning on first run.

## Releasing

1. Bump the version in `crates/cardforge-app/tauri.conf.json`, `Cargo.toml` (`[workspace.package]`) and `package.json`.
2. Commit, then tag `vX.Y.Z` and push the tag. CI attaches the installer to the release.
