# Middle-earth for the Herdr TUI

A Lord of the Rings theme for the terminal version of [Herdr](https://herdr.dev), plus a clickable menu on the right side. It is one small program, `menu.exe`, written in Rust.

Inspired by [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, a layout for the Herdr **desktop** app. This project brings the idea to the **TUI** and reuses some of its artwork, sounds and code under the MIT license (see [NOTICE](NOTICE)). It is not affiliated with Herdr or with the original project.

The menu speaks **English** (the default) or **Indonesian**: click **⚙ Settings** and pick one under **Language / Bahasa**. It applies at once, to the menu, the sidebar status, the wiki, and the language Gandalf, the daily update and reviews answer in. Character and place names are not translated.

## Screenshots

![Herdr with the Middle-earth theme: spaces and agents on the left, the agent terminal in the middle, the menu on the right showing a Wiki page](docs/layout.png)

Left: your spaces (named after realms) and agents (named after characters, with status and context use). Middle: your terminal. Right: the menu.

![The Changes menu listing uncommitted files and unpushed commits for each repo](docs/changes.png)

The **Changes** menu. Screenshots use sample projects.

## What you get

- Mordor (dark) and Shire (light) colours, a character name for each agent, a realm name for each space, and notification sounds. A name stays with the agent's session, also after a restart.
- A Windows notification when an agent finishes or needs an answer (can be turned off in Settings).
- In **Worker**: a board with each agent's task, time and last report; a warning when two agents change the same repo; and **Continue last night**, which asks stalled agents to go on after you confirm, and never answers a trust or permission prompt.
- **Ready to merge**, at the top of **Changes**: worktrees with commits the main branch (the remote's default, else `main` or `master`) does not have, how many, and whether merging would conflict, checked with `git merge-tree` without touching a working tree. **Ask for review** sends the branch's diff to Gandalf. **Merge** appears only without conflicts and with both worktrees clean, asks you to confirm, and checks again before running. It never pushes, forces, resets or removes a branch or worktree. Git hooks are not run. Needs git 2.38+.
- **Needs you**, at the top of **Worker**: agents waiting for a permission or an answer, and agents with words typed but not sent. A click jumps to the pane; the menu never presses a key or answers. Unsent text is detected for `claude`, `omp` and `agy` only, by the colors of their input box; on a screen without colors, and for other harnesses, only the waiting state is shown.
- **Auto report** (on by default, off in Settings): when an agent finishes a turn that left a commit, a changed file or a `*.result.md` in `%APPDATA%\herdr\middle-earth\handoff`, a three-line note lands in the Inbox: what got done, what was not tested, and the commit and branch. It is read from git and that file, without calling a model and without copying the agent's screen. One note per turn. Agents that share a folder can show up in each other's note.
- **Second pair of eyes** (off by default, spends model quota): another run checks an agent's report against its diff and puts the verdict in the Inbox.
- **Ask about your day** in an Inbox note ("what did I do today", "daily hari ini gua ngapain"): Gandalf answers from the same data **Write daily** uses, in your daily format. Only a note that asks this sends that data to the model; its follow-ups do too. The data includes the first lines of today's `*.result.md` reports in the handoff folder, minus lines that look like a key or password.
- A Windows Terminal profile with a backdrop.
- A pixel icon for every character and place in the sidebar, through an icon font built at install time. Outside Windows Terminal the icons show as boxes; switch to emoji in the Settings menu.
- A menu on the right:

| Menu | What it does |
|---|---|
| Inbox | Brainstorming notes that Gandalf answers (through `omp`, `claude` or `agy`, your choice) |
| PR, Issue | From GitHub (`gh`) or GitLab (`glab`) |
| Kanban | Jira or ClickUp |
| Summary | What needs your attention, plus **Write daily** to write your standup |
| Files | PDF, Word, Excel and images for Gandalf to read |
| Changes | Local changes across your repos, with diffs and review |
| Worker | The board of your agents: task, time, last report; click one to jump to it |
| Wiki | Stories of 21 characters and 15 places with pixel art, in the panel or in a new tab |
| Music | Six original background loops or your own songs (mp3, wav, m4a, wma). Plays from the first launch; **Stop** is remembered. Pauses while no Herdr window is attached. Links open the official film soundtrack in your browser |
| Settings | Choose the language, Gandalf's brain, gh/glab, the Kanban source, your project folder and more |

## Supported agent harnesses

This menu is not an agent harness. It runs on top of Herdr, which runs your agents; the menu reads what Herdr and the agents show. You bring the agent.

| Harness | Name and status | Model and context | Task and last report on the board |
|---|---|---|---|
| `omp` | Yes | Model and context | Yes |
| `claude` | Yes | Model and context. The context bar needs the status line in [extras/](extras/); without it, only Claude's own low-context warning is read | Yes |
| `agy` | Yes | Model only | No, only the terminal title |
| `codex`, `opencode` and [others Herdr detects](https://herdr.dev/tui/docs/agents/) | Yes | Not verified: shown only if the agent's screen uses a form the menu recognises | No, only the terminal title |

Model and context are read from the agent's screen, so they can lag or be missing. **Continue last night** and **Second pair of eyes** need the agent's session log, so they work for `omp` and `claude` agents. The repo collision warning and the notifications work for every agent; for agents without a log, the warning goes by the folder they run in.

Some features need a particular harness:

| Feature | Needs |
|---|---|
| Inbox, Files, Write daily, review in Changes, Second pair of eyes | `omp` (the default), `claude` or `agy`, signed in: pick one under **Settings → Gandalf brain**. The menu runs it for you, whichever agent you work in |
| `/fellowship` ([extras/](extras/)) | `omp` |
| `/gandalf`, `/task` ([extras/](extras/)) | `omp` or `claude` |

For agent status to be detected, install Herdr's integration for the agent you use, for example `herdr integration install claude`.

## Requirements

- Windows 10/11 and Windows Terminal
- [Herdr](https://herdr.dev) 0.9.3+ and git
- Optional, depending on the menus you use:
  - `omp`, `claude` or `agy`, signed in, for Gandalf (see the table above)
  - `gh` (`gh auth login`) or `glab` (`glab auth login`)
  - a Jira or ClickUp token
  - `claude`, for the usage figures at the top right

## Install

**From a release:** download `menu.exe`, open PowerShell in the folder it is in, and run:

```powershell
Unblock-File .\menu.exe
.\menu.exe install
```

Opening `menu.exe` without a command (a double click) asks whether to install. Afterwards, open Windows Terminal, click `˅` beside the tabs and choose **Herdr Middle-earth**.

The installer then asks, one by one, about any of `omp`, `claude`, `agy`, `gh` and `glab` that is missing; programs already on `PATH` are skipped. It uses the vendor's install script, or `winget` for `gh` and `glab`, and runs nothing unless you answer `y`. Sign in to each before using it.

The program is not code-signed. `menu.exe.sha256` beside it in the release holds its checksum.

**From source** (needs [Rust](https://rustup.rs) 1.88+):

```powershell
git clone https://github.com/sandikoprastyo/herdr-middle-earth-tui.git
cd herdr-middle-earth-tui
cargo build --release --manifest-path rust\Cargo.toml
.\rust\target\release\menu.exe install
```

The installer copies the program to `%APPDATA%\herdr\middle-earth\app`, adds the theme to Herdr's `config.toml`, installs the icon font for your user only, adds that font as a fallback in Windows Terminal, and links the menu into Herdr. Restart Windows Terminal afterwards.

It is safe to run again, and that is also how you update. Your notes, settings and tokens are never overwritten. In `config.toml` the `theme` and `ui` tables are replaced; your keys, terminal and other settings stay. A file of yours is copied to `*.bak-*` before it changes.

Coming from the earlier TypeScript version: just run the installer. It removes the old program files and keeps your data; Node is no longer needed.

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

These are Herdr's default keys. Start an agent in the new pane: it gets its own character and appears in the sidebar and the **Worker** menu. Realm names belong to spaces, character names to agents.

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
- Inbox, Files, Write daily, review and Second pair of eyes **send their content to the model** behind the chosen brain (`omp`, `claude` or `agy`). Do not include confidential data without permission. Reviews skip files such as `.env` and keys, and files whose changes look like they hold a token or private key, but a plain password written in code is still sent.
- `omp` and `claude` only read the text the menu sends them: they run with no tools and no MCP servers, and `@file` mentions in that text open nothing. With `claude`, Word, Excel and PowerPoint files are turned into text by `omp`, so they need `omp` installed (no login).
- **`agy` is less contained.** It has no way to switch its tools off, so the menu denies their permissions for each call (reading and writing files, commands, URLs, MCP) without touching your `agy` settings, and runs it sandboxed in an empty folder. It **can still search the web and start subagents** (image generation included), so text in a note or attachment could talk it into sending parts of what it was given to the web. It also keeps each call in its own conversation history, and adds your global `agy` rules and skills to it. It takes no pictures, and PDF and Office files need `omp` installed.
- The VPN script runs only after you confirm in the menu and accept the Administrator prompt.

## Doctor

```powershell
& "$env:APPDATA\herdr\middle-earth\app\menu.exe" doctor
```

Checks Herdr, git, `omp`, `claude`, `agy`, `gh` and `glab` (installed and signed in), the icon font, the Windows Terminal profile, the plugin, the configs, whether the VPN script exists, and `claude` hooks whose program is not on `PATH`, and says how to fix each finding. It only reads: the VPN script is never run and no token or `.env` value is printed. It exits with code 1 when something needs fixing.

## Uninstall

```powershell
& "$env:APPDATA\herdr\middle-earth\app\menu.exe" uninstall
```

This unlinks the menu, removes the theme from `config.toml`, the font, the Windows Terminal profile and the program. Your notes, settings, tokens and songs stay in `%APPDATA%\herdr\middle-earth`; delete that folder to remove them too. The `*.bak-*` files beside `config.toml` hold your earlier theme. A running program cannot delete itself, so one copy is left in `%TEMP%`.

## Development

The program is in `rust/`. The texts people see, the wiki, the sprites and two PowerShell helpers are in `rust/data/`; the theme, backdrop and sounds are in `assets/`. All of it is built into `menu.exe`.

```powershell
cd rust
cargo test
cargo build --release
```

Text goes in `rust/data/text.json`, one key with both languages; a missing key or language fails the build. To try the installer without touching your own setup, point `APPDATA` and `LOCALAPPDATA` at empty folders and run `menu install --no-herdr --no-font` (`--no-font` leaves the registry alone).

A pushed tag such as `v1.0.0` makes GitHub Actions build `menu.exe` and publish it as a release.

## Credits and disclaimer

- [Herdr](https://herdr.dev), the terminal workspace manager this plugin runs on.
- [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, the original idea and the source of the assets listed in [NOTICE](NOTICE).
- The Rust crates built into the program, listed in [NOTICE](NOTICE) with their licences in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

This is an unofficial, non-commercial fan project. The Lord of the Rings names and characters belong to their respective rights holders, who have not endorsed it.
