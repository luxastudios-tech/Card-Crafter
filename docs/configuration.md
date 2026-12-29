# Configuration

Settings live in one JSON file outside the install folder:

| Platform | Settings | Logs |
| --- | --- | --- |
| Windows | `%APPDATA%\com.cardforge.app\config.json` | `%LOCALAPPDATA%\com.cardforge.app\logs\` |
| Linux (development) | `~/.config/com.cardforge.app/config.json` | `~/.local/share/com.cardforge.app/logs/` |

The exact paths are shown under **Settings, About**. Setting the environment variable `CARDFORGE_DATA_ROOT` moves settings, logs and the default Documents folder under one directory. Automated tests use it for an isolated profile.

## File

```json
{
  "configVersion": 1,
  "projectsDirectory": "C:\\Users\\you\\Documents\\CardForge\\Projects",
  "customEffectsDirectory": "C:\\Users\\you\\Documents\\CardForge\\CustomEffects",
  "addonLibraryDirectory": "C:\\Users\\you\\Documents\\CardForge\\Addons",
  "framesDirectory": "C:\\Users\\you\\Documents\\CardForge\\Frames",
  "recentProjects": [
    { "id": "6f1c…", "path": "C:\\…\\Example Game", "name": "Example Game", "openedAt": "2026-12-06T06:30:00Z" }
  ],
  "ui": { "theme": "system", "window": { "width": 1280, "height": 800, "maximized": false }, "guide": { "status": "new", "step": 0 } },
  "backups": { "onOpen": true, "keep": 10 }
}
```

| Setting | Meaning |
| --- | --- |
| `projectsDirectory` | Where new projects are created and listed |
| `customEffectsDirectory` | Global folder for user-installed effects |
| `addonLibraryDirectory` | The addon library: `.cfaddon` files to install from, and where missing dependencies are looked up ([addons.md](addons.md)) |
| `framesDirectory` | The creator's saved card frames, `.cfframe` files ([templates.md](templates.md)) |
| `liveSites` | By project id: the folder of the web site that gets a game's update files ([live-updates.md](live-updates.md)) |
| `recentProjects` | Up to 15, newest first, de-duplicated by id |
| `ui.theme` | `system`, `light`, `dark` or `homebrew` (earthy plant colors) |
| `ui.guide` | The getting started guide: `status` is `new` (offered on Home), `active` (open), `skipped` or `finished`; `step` is the step it shows, from 0. Missing in older files, which then start at `new`. |
| `ui.window` | Size and maximized state, restored on next launch |
| `backups.onOpen` / `backups.keep` | Automatic backup on open, and how many to keep (1 to 1000) |

## Loading and recovery

Configuration loads before the window opens. Loading never fails:

| Situation | Result |
| --- | --- |
| No file | Defaults are written. |
| Not valid JSON | Renamed to `config.invalid-<stamp>.json` (kept for inspection), then `config.backup.json` is used if valid, else defaults. |
| Some fields invalid | Valid fields are kept; only invalid ones reset to defaults. Broken recent-project entries are dropped individually. |
| Unknown fields | Ignored. |

Every recovery produces a notice, shown once on the Home screen and written to the log.

## Saving

Saves are atomic (temp file, sync, rename). After each save the same content is written to `config.backup.json` as the last known-good copy.

## Terms of use

What was agreed to is kept in `agreements/` beside `config.json`, apart from the settings, so that resetting them does not lose it. See [terms.md](terms.md).
