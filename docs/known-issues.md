# Known issues and limitations

| Area | Issue | Impact | Plan |
| --- | --- | --- | --- |
| Installer | Not code-signed | SmartScreen warning on first run | Add signing before public distribution (Phase 9) |
| Installer | WebView2 bootstrapper needs internet if WebView2 is missing | Only affects PCs without WebView2 (rare on Windows 10 and 11) | Offer an offline-installer variant if needed |
| Lua | Wall-clock and instruction limits are checked between VM instructions; a single long C call (for example `table.concat` on a huge table) can overrun 250 ms slightly | Bounded by the 16 MB memory limit | Revisit with the real engine in Phase 5 |
| Lua | Pattern functions limit subject size (8 KB) and repetition operators (2) | Rare legitimate patterns may be refused | Tune limits when real effects exist |
| Lua | `xpcall` handlers run after the stack unwinds | No stack inspection in handlers (there is no debug library anyway) | None needed |
| End-to-end tests | On the Windows CI runner, tauri-driver with Edge WebDriver fails to create a session ("DevToolsActivePort file doesn't exist"). The step runs as non-blocking. The same end-to-end tests pass on Linux, and the Windows install check launches the installed app and verifies startup, settings and data locations | Windows UI flows are covered by Linux end-to-end tests and manual testing, not automated on Windows yet | Ruled out (Phase B CI): a driver/runtime version mismatch (both are 158.0.4370.45 on the runner). The app writes no log under the driver, so it fails before startup when launched by msedgedriver. Next: capture the app's stderr and try a self-hosted or newer Windows runner |
| End-to-end tests | Native file dialogs cannot be driven by WebDriver; asset import is tested by calling the same command the button uses | The dialog wiring itself is covered only by manual testing | Manual checklist |
| Projects | Renaming a project changes its display name, not its folder name | Folder and name can differ | By design (identity is the UUID) |
| Projects | OS file locks may be unreliable on some network drives | Two machines could open the same project on a network share | Document; keep projects on local disks |
| Backups | Pre-migration database copies (written before the schema 1 to 2 upgrade) can only be restored manually | Only needed to go back to an older CardForge | Add a restore button if users need to downgrade |
| Assets | `other` accepts the same image and font types, not arbitrary files | Cannot store e.g. audio yet | Extend the type list when a phase needs it |
| Engine | Custom win conditions are not run (custom effects, requirements, conditions and payments are) | The rule is kept but never ends a match | Add a win-condition effect kind if wanted |
| Lua | The 250 ms wall-clock limit depends on the computer's speed, so a very slow script could pass on one PC and fail on another, which would break replays and multiplayer sync | The instruction budget is the same everywhere and normally trips first | Consider dropping the wall-clock limit for engine runs before multiplayer (Phase 8) |
| Lua | A script's functions (`execute`, `check`, `pay`) are checked when it first runs, not at discovery | A broken script shows as valid until used; the log then says why it failed | Run the module at discovery if wanted |
| Lua | Scripts see the board as it was when they started; their own queued actions are not visible until the script ends | Read first, then act | By design (actions apply only if the whole script succeeds) |
| Abilities | Ability references to setup items (card types, keywords, resources inside steps and filters) are not translated by name when cards are imported into another project; keyword entries and other fields are | Imported abilities may point at items the project does not have; saving or matches name the problem | Translate ability references on import if needed |
| Abilities | The plain-language preview is English only and covers built-in effects in full; custom effects are shown by name with their settings | Creators can write their own card text | Add phrasing hints to effect manifests if wanted |
| Engine | Abilities that trigger at the same moment for one player go on the stack in card order; the player cannot reorder them | Order is fixed and repeatable | Add an ordering choice if wanted |
| Engine | There is no priority passing: the stack resolves on its own, so players cannot respond to an ability with another | Matches what hotseat testing needs | Revisit with the game table and multiplayer |
| Engine | Ongoing abilities are applied in one pass: a keyword granted by an ongoing ability does not run that keyword's own ongoing behavior | Rare | Repeat the pass if needed |
| Engine | "You may" and "choose one" are answered before the ability goes on the stack, not when it resolves, and cannot be inside "if" or "for each" | "If X, you may…" is written as "you may: if X…", so the question is asked even when X turns out false | Ask at resolution if needed |
| Engine | A "you may" element cost is paid automatically; payment methods that need picked cards (sacrifice) count as unpayable there | Use resource costs or pool/attached element costs for optional payments | Let the player pick payment cards if wanted |
| Engine | "Go to phase" only moves forward; there are no extra phases or repeated phases | "Take an extra combat phase" cannot be built yet | Add if a game needs it |
| Engine | Once a face-down card is turned face up, earlier log lines about it stay hidden from the opponent; a card moved face down from a public zone was already seen there | Expected for hidden information | None planned |
| Engine | Only played cards can enter play face down; effects that move or summon cards put them in face up (turn them face down afterwards) | One extra step | Add a face-down option to move and summon if wanted |
| Engine | "Tapped" and "face down" are fixed names in the editor and logs | Games that say "exhausted" or "set" can still use them | Allow renaming the states per project if wanted |
| Engine | Tokens that leave play stay in their new zone as cards | Creators can move or ignore them | Add a "tokens cease to exist" rule if wanted |
| Decks | Deck rules are fixed kinds (size, copies, elements, counted rules); a Lua deck rule is not possible yet | Custom counted rules cover most "at most/at least N of a kind" limits | Add scripted deck rules if a game needs them |
| Decks | Decks do not stop a card from being deleted; the deck reports the missing card when checked | Restore the card from the trash or edit the deck | Offer to fix decks when a card is deleted |
| Demo | Guard has no behavior, and the demo combat lets an attacker pick any enemy Unit or the player | Guard is a label; attacks ignore it | Express Guard as a condition once a "count cards with a keyword" condition exists |
| Demo | The demo decks have 15 cards (the demo rules allow 15 to 40), and a 15-card deck runs out after about ten turns (drawing from an empty deck loses) | Fine for testing | Make bigger demo decks if wanted |
| Test bench | Paying an element cost with specific cards uses a pay-with list in the card details; the bench does not suggest which cards qualify | Leave it empty to let the match pick | Improve with the game table (Phase 7) |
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
| Addons | An update compares the effect's `effect.json` to tell whether the person changed a bundled effect; an edit only to its `.lua` file is not noticed, and taking the new version replaces it (the old folder goes to `backups/trash/`) | Keep your own effect under a different id if you change its script | Revisit with dependencies (milestone 5) |
| Addons | The update screen compares items field by field as stored, so references show as ids | The item names are listed beside each row | Show names in the compare (polish) |
| Addons | Export has no cover image or preview pictures yet | The installed addon shows no picture | Milestone 6 |
| Addons | There is no example addon to download yet | Export one from any project (for example one with the demo content) | Milestone 6 (an original example addon) |
| Addons | Any text value in addon content that equals an item key exactly is treated as a reference | A description that is exactly `element.fire` would be read as a reference | Keys look like `kind.name`, so clashes are unlikely; revisit if it happens |
| Addons | The author named in an addon is not verified | An addon could claim to be by someone else; its scripts are still sandboxed | Signing with public distribution (Phase 9) |
