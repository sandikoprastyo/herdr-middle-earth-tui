# Middle-earth for the Herdr TUI

A Lord of the Rings theme for the terminal version of [Herdr](https://herdr.dev), plus a clickable menu on the right side.

Inspired by [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, a layout for the Herdr **desktop** app. This project brings the idea to the **TUI** and reuses some of its artwork, sounds and code under the MIT license (see [NOTICE](NOTICE)). It is not affiliated with Herdr or with the original project.

The menu speaks **English** (the default) or **Indonesian**: click **⚙ Settings** and pick one under **Language / Bahasa**. It applies at once, to the menu, the sidebar status, the wiki, and the language Gandalf, the daily update and reviews answer in. Character and place names are not translated.

## Screenshots

![Herdr with the Middle-earth theme: spaces and agents on the left, the agent terminal in the middle, the menu on the right showing a Wiki page](docs/layout.png)

Left: your spaces (named after realms) and agents (named after characters, with status and context use). Middle: your terminal. Right: the menu.

![The Changes menu listing uncommitted files and unpushed commits for each repo](docs/changes.png)

The **Changes** menu. Screenshots use sample projects.

## What you get

- Mordor (dark) and Shire (light) colours, a character name for each agent, a realm name for each space, and notification sounds. A name stays with the agent's session, also after a restart.
- A Windows notification when an agent finishes or needs an answer (can be turned off in Setting).
- In **Worker**: a board with each agent's task, time and last report; a warning when two agents change the same repo; and **Lanjutkan semalam** (continue last night), which asks stalled agents to go on after you confirm, and never answers a trust or permission prompt.
- **Sepasang mata** (second pair of eyes, off by default, spends model quota): another run checks an agent's report against its diff and puts the verdict in the Inbox.
- A Windows Terminal profile with a backdrop.
- A pixel icon for every character and place in the sidebar, through an icon font built at install time. Outside Windows Terminal the icons show as boxes; switch to emoji in the Settings menu.
- A menu on the right:

| Menu | What it does |
|---|---|
| Inbox | Brainstorming notes that Gandalf answers |
| PR, Issue | From GitHub (`gh`) or GitLab (`glab`) |
| Kanban | Jira or ClickUp |
| Summary | What needs your attention, plus **Write daily** to write your standup |
| Files | PDF, Word, Excel and images for Gandalf to read |
| Changes | Local changes across your repos, with diffs and review |
| Worker | The board of your agents: task, time, last report; click one to jump to it |
| Wiki | Stories of 21 characters and 15 places with pixel art, in the panel or in a new tab |
| Music | Six original background loops or your own songs (mp3, wav, m4a, wma). Plays from the first launch; **Stop** is remembered. Pauses while no Herdr window is attached. Links open the official film soundtrack in your browser |
| Settings | Choose the language, gh/glab, the Kanban source, your project folder and more |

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

Open the menu with **Ctrl+Alt+M** (or `Ctrl+B` then `M`) and click **⚙ Settings**:

1. **PR & Issue:** pick `gh` or `glab`. The connection is checked before it is saved.
2. **Kanban:** Jira, ClickUp, or none. Jira Cloud needs a URL, email and API token. Jira Server/Data Center needs only a URL and a personal access token.
3. **Project folder:** the folder that holds your git repos.
4. Optional: ticket prefix, notes folder, VPN script, editor.

Tokens go in `%APPDATA%\herdr\middle-earth\.env` (the **Open token file** button in Settings opens it), never in the panel:

```
CLICKUP_API_KEY=pk_...
JIRA_API_TOKEN=...
```

## Data and privacy

- All settings, notes and uploaded files live in `%APPDATA%\herdr\middle-earth`, outside this repo.
- Inbox, Files, Write daily and review **send their content to the model** that `omp` uses. Do not include confidential data without permission. Review skips files such as `.env` and keys, but secrets written inside code are still sent.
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

Text people see goes in `src/text.json`, one key with both languages; the wiki's text is in `src/lore.json`. The TypeScript and Rust menus read the same files, so a missing key or language fails `pnpm typecheck` or `cargo build`.

## Credits and disclaimer

- [Herdr](https://herdr.dev), the terminal workspace manager this plugin runs on.
- [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, the original idea and the source of the assets listed in [NOTICE](NOTICE).

This is an unofficial, non-commercial fan project. The Lord of the Rings names and characters belong to their respective rights holders, who have not endorsed it.
