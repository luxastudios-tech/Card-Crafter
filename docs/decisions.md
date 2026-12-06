# Decisions log

Finalized decisions, newest first. Changes to these need approval.

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-06 | WebView2 delivered by the embedded bootstrapper, not the 127 MB offline installer | Windows 10 and 11 ship WebView2; keeps the installer small. Revisit if users report offline PCs without WebView2. |
| 2026-12-06 | Own migration runner instead of `rusqlite_migration` | Needs pre-migration backups and a report of applied steps; about 60 tested lines |
| 2026-12-06 | Effect manifests validated in Rust; JSON Schema shipped as an editor aid only | One authoritative validator; avoids a schema-engine dependency |
| 2026-12-06 | No Zustand or TanStack Query yet | Phase 1 state is small (app info, config, open project); a React context is enough. Revisit in Phase 2 when card lists arrive. |
| 2026-12-06 | `CARDFORGE_DATA_ROOT` environment override | Lets tests run against a throwaway profile; also a basis for a future portable mode |
| 2026-12-06 | Code lives in the existing `luxastudios-tech/Card-Crafter` repository | Requested by the project owner |
| 2026-12-06 | Phase 1 architecture approved | [Architecture proposal](https://claude.ai/artifact/VWsfn1D3FLHRcUjtKkSgpC): Tauri 2 + React/TypeScript + headless Rust core, per-project SQLite, Lua 5.4 via mlua, NSIS per-user installer built by GitHub Actions |
