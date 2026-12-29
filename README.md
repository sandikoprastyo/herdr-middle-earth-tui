# Middle-earth for the Herdr TUI

A Lord of the Rings theme for the terminal version of [Herdr](https://herdr.dev), plus a clickable menu on the right side.

Inspired by [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, a layout for the Herdr **desktop** app. This project brings the idea to the **TUI** and reuses some of its artwork, sounds and code under the MIT license (see [NOTICE](NOTICE)). It is not affiliated with Herdr or with the original project.

The menu and its messages are in Indonesian.

## Screenshots

![Herdr with the Middle-earth theme: spaces and agents on the left, the agent terminal in the middle, the menu on the right showing a Wiki page](docs/layout.png)

Left: your spaces (named after realms) and agents (named after characters, with status and context use). Middle: your terminal. Right: the menu.

![The Changes menu listing uncommitted files and unpushed commits for each repo](docs/changes.png)

The **Changes** menu. Screenshots use sample projects.

## What you get

- Mordor (dark) and Shire (light) colours, a character name for each agent, a realm name for each space, and notification sounds.
- A Windows Terminal profile with a backdrop.
- A pixel icon for every character and place in the sidebar, through an icon font built at install time. Outside Windows Terminal the icons show as boxes; switch to emoji in the Setting menu.
- A menu on the right:

| Menu | What it does |
|---|---|
| Inbox | Brainstorming notes that Gandalf answers |
| PR, Issue | From GitHub (`gh`) or GitLab (`glab`) |
| Kanban | Jira or ClickUp |
| Ringkasan (summary) | What needs your attention, plus **Buat daily** to write your standup |
| Files | PDF, Word, Excel and images for Gandalf to read |
| Changes | Local changes across your repos, with diffs and review |
| Worker | Your agents; click one to jump to it |
| Wiki | Stories of 21 characters and 15 places with pixel art, in the panel or in a new tab |
| Musik (music) | Six original background loops or your own songs (mp3, wav, m4a, wma). Plays from the first launch; **Stop** is remembered. Pauses while no Herdr window is attached. Links open the official film soundtrack in your browser |
| Setting | Choose gh/glab, the Kanban source, your project folder and more |

## Requirements

- Windows 10/11 and Windows Terminal
- [Herdr](https://herdr.dev) 0.9.3+, Node 22.18+ (the code is TypeScript, run directly without a build), git
- Optional, depending on the menus you use:
  - `omp`, signed in, for every Gandalf feature
  - `gh` (`gh auth login`) or `glab` (`glab auth login`)
  - a Jira or ClickUp token
  - `claude`, for the usage figures at the top right

## Install

```powershell
git clone <repo-url>
cd <repo-folder>
node install.ts
```

To update, run `git pull`, then `node install.ts` again. Your notes, settings and caches are kept.

For agent status to be detected, install the integration for the agent you use, for example `herdr integration install claude`.

## Spaces, tabs and agents

A space holds any number of agents. Each **pane** runs one agent:

```
Space (e.g. Rivendell)
├── Tab 1
│   ├── Pane: omp    → Sam
│   └── Pane: claude → Gimli
└── Tab 2
    └── Pane: agy    → Gollum
```

Press `Ctrl+B`, release it, then the second key:

| Keys | Result |
|---|---|
| `Ctrl+B` then `V` | New pane beside this one |
| `Ctrl+B` then `-` | New pane below |
| `Ctrl+B` then `C` | New tab |
| `Ctrl+B` then `Shift+N` | New space |
| `Ctrl+B` then `X` | Close the pane |

These are Herdr's default keys. Start `omp`, `claude`, `agy` or another agent in the new pane: it gets its own character and appears in the sidebar and the **Worker** menu. Realm names belong to spaces, character names to agents.

Herdr detects many [other agents](https://herdr.dev/tui/docs/agents/) too. The model and context bar are read from the agent's screen, so some agents show only one of them, or neither.

## First-time setup

Open the menu with **Ctrl+Alt+M** (or `Ctrl+B` then `M`) and click **⚙ Setting**:

1. **PR & Issue:** pick `gh` or `glab`. The connection is checked before it is saved.
2. **Kanban:** Jira, ClickUp, or none. Jira Cloud needs a URL, email and API token. Jira Server/Data Center needs only a URL and a personal access token.
3. **Folder project:** the folder that holds your git repos.
4. Optional: ticket prefix, notes folder, VPN script, editor.

Tokens go in `%APPDATA%\herdr\middle-earth\.env` (the **Buka file token** button in Setting opens it), never in the panel:

```
CLICKUP_API_KEY=pk_...
JIRA_API_TOKEN=...
```

## Data and privacy

- All settings, notes and uploaded files live in `%APPDATA%\herdr\middle-earth`, outside this repo.
- Inbox, Files, Buat daily and review **send their content to the model** that `omp` uses. Do not include confidential data without permission. Review skips files such as `.env` and keys, but secrets written inside code are still sent.
- The VPN script runs only after you confirm in the menu and accept the Administrator prompt.

## Uninstall

```powershell
herdr plugin unlink middle-earth
```

Then restore `%APPDATA%\herdr\config.toml` from its `.bak-*` file and delete `%APPDATA%\herdr\middle-earth`.

## Development

All code is in `install.ts` and `src/*.ts`. Check the types before committing:

```powershell
pnpm install
pnpm typecheck
```

## Credits and disclaimer

- [Herdr](https://herdr.dev), the terminal workspace manager this plugin runs on.
- [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, the original idea and the source of the assets listed in [NOTICE](NOTICE).

This is an unofficial, non-commercial fan project. The Lord of the Rings names and characters belong to their respective rights holders, who have not endorsed it.
