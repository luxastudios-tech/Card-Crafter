# Known issues and limitations

| Area | Issue | Impact | Plan |
| --- | --- | --- | --- |
| Installer | Not code-signed | SmartScreen warning on first run | Add signing before public distribution (Phase 9) |
| Installer | WebView2 bootstrapper needs internet if WebView2 is missing | Only affects PCs without WebView2 (rare on Windows 10 and 11) | Offer an offline-installer variant if needed |
| Lua | Wall-clock and instruction limits are checked between VM instructions; a single long C call (for example `table.concat` on a huge table) can overrun 250 ms slightly | Bounded by the 16 MB memory limit | Revisit with the real engine in Phase 5 |
| Lua | Pattern functions limit subject size (8 KB) and repetition operators (2) | Rare legitimate patterns may be refused | Tune limits when real effects exist |
| Lua | `xpcall` handlers run after the stack unwinds | No stack inspection in handlers (there is no debug library anyway) | None needed |
| End-to-end tests | On the Windows CI runner, tauri-driver with Edge WebDriver fails to create a session ("DevToolsActivePort file doesn't exist"). The step runs as non-blocking. The same 22 end-to-end tests pass on Linux, and the Windows install check launches the installed app and verifies startup, settings and data locations | Windows UI flows are covered by Linux end-to-end tests and manual testing, not automated on Windows yet | Ruled out (Phase B CI): a driver/runtime version mismatch (both are 158.0.4370.45 on the runner). The app writes no log under the driver, so it fails before startup when launched by msedgedriver. Next: capture the app's stderr and try a self-hosted or newer Windows runner |
| End-to-end tests | Native file dialogs cannot be driven by WebDriver; asset import is tested by calling the same command the button uses | The dialog wiring itself is covered only by manual testing | Manual checklist |
| Projects | Renaming a project changes its display name, not its folder name | Folder and name can differ | By design (identity is the UUID) |
| Projects | OS file locks may be unreliable on some network drives | Two machines could open the same project on a network share | Document; keep projects on local disks |
| Backups | Pre-migration database copies (written before the schema 1 to 2 upgrade) can only be restored manually | Only needed to go back to an older CardForge | Add a restore button if users need to downgrade |
| Assets | `other` accepts the same image and font types, not arbitrary files | Cannot store e.g. audio yet | Extend the type list when a phase needs it |
| Game setup | Keyword behaviors are stored and validated but do nothing in play | Expected until the effect engine exists; the screen says so | Phase 5, milestone 2 |
| Engine | The engine has no screen yet; matches run in tests only | Nothing to try in the app for milestone 1 | Effect test bench (Phase 5, milestone 5) |
| Engine | Custom summoning requirements and custom win conditions are not checked; element costs are not paid | The log says so when it happens | Milestones 2 and 3 (element pools, Lua conditions) |
| Engine | Cards without play zones (such as the demo Spell) go to the first Play zone and stay there | Spells do not resolve and leave yet | Effects (milestone 2) |
| Rules | The draw phase and state checks can be set in rule set files and through the core, but the Rules screen has no controls for them yet | Default behavior (draw in the first phase, no state checks) applies until edited | Add controls with the test bench |
| Game setup | Deck-building limits are stored but not checked | No decks exist yet | Deck Builder phase |
| Game setup | Rule set import cannot pick individual items; it imports the whole file | Delete unwanted items afterwards | Add item selection if needed |
| Templates | Picture crop focus and zoom are approximate for images whose aspect ratio is far from the box | The card editor preview shows the result live | Add a crop handle on the canvas if needed |
| Templates | Text is measured with the WebView's fonts; a custom font that fails to load falls back to the family's default and may fit differently | Shrink-to-fit still keeps text in the box | Show a warning when a font asset is missing |
| Templates | The demo game does not use element costs (it uses resource costs) | Try element cost by adding an "Element cost" field to a card type and a Cost component to its template | Add an example if wanted |
| Templates | Gradient colors are solid; there is no transparency inside a gradient | Use the component's opacity for see-through panels | Add color transparency if needed |
| Templates | Letter spacing is in pixels and does not shrink with shrink-to-fit | Small at most sizes | Scale with the text size if needed |
| Templates | Copy and paste between templates uses CardForge's own clipboard, not the system clipboard | Cannot paste layers into other programs | By design |
| Templates | Rotated components rotate around their center and are hit-tested by their unrotated box in the designer | Selecting a rotated layer near its corners can miss; use the Layers list | Rotated hit-testing if needed |
| Cards | The library offers one field filter at a time | Combine with type, element, rarity, keyword and search filters | Add more if needed |
| Cards | Search matches word prefixes, not parts of words (searching "pup" finds "Pup" but "up" does not) | Expected FTS5 behavior | None planned |
| Cards | Filters and sorting run in memory over all matching cards | About 70 ms at 10,000 cards; would slow down for very large projects | Add indexed generated columns if needed |
| Cards | Import cannot pick individual rows; every valid row is imported | Delete unwanted cards afterwards (they go to the trash) | Add row selection if needed |
