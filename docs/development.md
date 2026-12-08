# Development, testing and packaging

## Requirements

- Rust stable (1.89 or newer)
- Node.js 22
- Windows: WebView2 runtime (preinstalled on Windows 10 and 11) and the MSVC build tools
- Linux: `libwebkit2gtk-4.1-dev libsoup-3.0-dev librsvg2-dev libayatana-appindicator3-dev`

## Common commands (from the repository root)

| Command | What it does |
| --- | --- |
| `npm run setup` | Installs the Tauri CLI and the `ui/` packages |
| `npm run dev` | Starts the Vite dev server and launches CardForge with hot reload |
| `npm test` | `cargo test --workspace` and the UI tests |
| `npm run lint` | Clippy with warnings as errors, and the TypeScript check |
| `npm run build` | Release build and Windows installer in `target/release/bundle/nsis/` |
| `npx tauri build --debug --no-bundle` | Debug app with the UI embedded, used by the end-to-end tests |

## Tests

| Layer | Location | Run with |
| --- | --- | --- |
| Core unit and integration tests (config, projects, database, assets, backups, extensions, Lua sandbox, game setup, cards, templates and the game engine) | `crates/cardforge-core/src`, `crates/cardforge-core/tests` | `cargo test -p cardforge-core` |
| UI component tests (navigation, project creation, settings, error states, game setup screens, card library, card editor, trash, import and export, template renderer rules, shapes, gradients, shadows, frame styles, arranging, template list and designer, multi-select, groups, copy and paste) | `ui/src/*.test.tsx` | `cd ui && npm test` |
| End to end, against the real app binary (launch, navigation, create project, asset protocol, settings, restart persistence, shutdown, game setup, card editor, search, trash, card import and export, rendered card grid, template designer, publish and update, card template picker, PNG export, frame styles, uploaded icon shapes, multi-select and groups, the test bench, responding, the leader deck rule, the demo decks) | `e2e/specs` | see below |
| Windows install check (silent install, first launch, data outside install folder, reinstall, uninstall) | `scripts/windows-install-check.ps1` | CI, or locally after `npm run build` |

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

- **Linux:** all Rust tests, Clippy, the UI type check and tests, a debug app build, and the end-to-end tests under Xvfb.
- **Windows:** core tests, UI tests, the release installer build, the install check script, and the end-to-end tests with Edge WebDriver (non-blocking for now, see known issues). The installer is uploaded as the **CardForge-windows-installer** artifact, and attached to a GitHub release for `v*` tags.

## Packaging

- Installer: NSIS, per-user (`installMode: currentUser`), installing to `%LOCALAPPDATA%\CardForge`. No admin rights needed.
- Official effects ship as resources (`builtin/effects/`).
- WebView2: the installer embeds Microsoft's bootstrapper. Windows 10 and 11 already include WebView2, so normally nothing is downloaded. On a PC without WebView2 the bootstrapper needs internet once. See [known-issues.md](known-issues.md).
- The installer and uninstaller only touch the install folder. Settings, logs, projects and custom effects stay in user folders. The install check script verifies this in CI.
- Code signing is not set up yet, so SmartScreen shows a warning on first run.

## Releasing

1. Bump the version in `crates/cardforge-app/tauri.conf.json`, `Cargo.toml` (`[workspace.package]`) and `package.json`.
2. Commit, then tag `vX.Y.Z` and push the tag. CI attaches the installer to the release.
