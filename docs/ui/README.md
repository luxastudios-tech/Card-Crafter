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

IBM Plex Sans (interface) and Fraunces (headings) ship inside the app through the `@fontsource/ibm-plex-sans` and `@fontsource/fraunces` packages, imported in `ui/src/fonts.ts`. Both are under the SIL Open Font License.
