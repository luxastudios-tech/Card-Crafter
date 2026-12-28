# Interface look

The app's own screens get every colour, font and corner from CSS variables at the top of `ui/src/styles.css`.

## Themes

| Setting | Look |
| --- | --- |
| System | Light or Dark, following Windows |
| Light | Warm white page, forest green actions |
| Dark | Charcoal page, sage green actions |
| Homebrew | Sage paper, deep forest sidebar, moss green actions, terracotta for big moves, wheat gold highlights |

The setting is saved as `ui.theme` in `config.json` and applied as `data-theme` on the page's root element.

## Variables

| Variable | Used for |
| --- | --- |
| `--bg`, `--panel`, `--panel-raised` | Page, panels, raised surfaces |
| `--text`, `--muted` | Main and secondary text |
| `--border`, `--border-strong` | Dividers, and the edges of buttons and fields |
| `--accent`, `--accent-text`, `--accent-soft`, `--accent-faint` | Main actions, selection, focus |
| `--action`, `--action-text` | A page's big move (`button.action`) |
| `--highlight` | Small gold accents |
| `--link` | Links and link buttons |
| `--sidebar*`, `--brand-mark` | The navigation sidebar |
| `--good`, `--warn`, `--bad` | Status colours |
| `--font-body`, `--font-display` | Interface text and headings |

Game tables (`rules.table.theme`), front ends (`rules.frontEnd`) and card templates keep the colours their creator chose and do not follow the app theme.

## Fonts

IBM Plex Sans (interface) and Fraunces (headings), and for the Realms screens Alegreya Sans, Grenze, Cinzel, Oxanium and Lilita One, ship inside the app through the `@fontsource/ibm-plex-sans` and `@fontsource/fraunces` packages, imported in `ui/src/fonts.ts`. Both are under the SIL Open Font License.

## Sidebar

The sidebar lists `NAV_ITEMS` from `ui/src/nav.ts` under their group: no heading for Home, Projects and Current project, then **Front end** (Front End, Events with Pop-ups under it, Shop, Rewards, Campaigns, Themes), **Design**, **Play and test** and **Share**, with Settings pinned at the bottom. Each item has an icon from `ui/src/components/icons.tsx`; icons are decoration, so links keep their plain names (tests and screen readers find them by name).

When a project is open, a box at the top shows its name and links to Projects to switch. A Light, Dark, Homebrew switch at the bottom changes the theme straight away and saves it like Settings › Appearance. Picking System is done in Settings.

## Name

The app is called **Homebrew** (and **Homebrew Player**) everywhere people read it: window titles, screens, messages, file dialogs and these docs. Internal names stay as they were so nothing breaks: the Lua API (`cardforge.damage` and the rest), effect and addon ids, file types (`.cfproj`, `.cfdeck`, `.cfgame`, `.cfaddon` and others), crate and binary names, the app identifier `com.cardforge.app` (which decides where settings live), the `Documents\CardForge` folder, the install folder and the installer's file name. Renaming the installer and folders needs a tested move of existing installs on Windows, so it is left for later.
