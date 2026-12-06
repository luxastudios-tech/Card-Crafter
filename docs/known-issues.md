# Known issues and limitations (Phase 1)

| Area | Issue | Impact | Plan |
| --- | --- | --- | --- |
| Installer | Not code-signed | SmartScreen warning on first run | Add signing before public distribution (Phase 9) |
| Installer | WebView2 bootstrapper needs internet if WebView2 is missing | Only affects PCs without WebView2 (rare on Windows 10 and 11) | Offer an offline-installer variant if needed |
| Lua | Wall-clock and instruction limits are checked between VM instructions; a single long C call (for example `table.concat` on a huge table) can overrun 250 ms slightly | Bounded by the 16 MB memory limit | Revisit with the real engine in Phase 5 |
| Lua | Pattern functions limit subject size (8 KB) and repetition operators (2) | Rare legitimate patterns may be refused | Tune limits when real effects exist |
| Lua | `xpcall` handlers run after the stack unwinds | No stack inspection in handlers (there is no debug library anyway) | None needed |
| End-to-end tests | On the Windows CI runner, tauri-driver with Edge WebDriver fails to create a session ("DevToolsActivePort file doesn't exist"). The step runs as non-blocking. The same 8 end-to-end tests pass on Linux, and the Windows install check launches the installed app and verifies startup, settings and data locations | Windows UI flows are covered by Linux end-to-end tests and manual testing, not automated on Windows yet | Investigate WebView2 remote-debugging setup on the runner |
| End-to-end tests | Native file dialogs cannot be driven by WebDriver; asset import is tested by calling the same command the button uses | The dialog wiring itself is covered only by manual testing | Manual checklist |
| Projects | Renaming a project changes its display name, not its folder name | Folder and name can differ | By design (identity is the UUID) |
| Projects | OS file locks may be unreliable on some network drives | Two machines could open the same project on a network share | Document; keep projects on local disks |
| Backups | Pre-migration database copies are listed but can only be restored manually | Rare (only after a schema upgrade) | Add a restore button when the first schema upgrade ships |
| Assets | `other` accepts the same image and font types, not arbitrary files | Cannot store e.g. audio yet | Extend the type list when a phase needs it |
