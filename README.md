# Middle-earth for the Herdr TUI

A Lord of the Rings theme for the terminal version of [Herdr](https://herdr.dev/tui), plus a clickable menu on the right side. It is one small program, `hme-tui.exe`, written in Rust.

Inspired by herdr-middle-earth by joaovitorwoliveira. This project is built only for the Herdr **TUI** and reuses some of that project's artwork, sounds and code under the MIT license (see [NOTICE](NOTICE) and [Credits](#credits-and-disclaimer)). It is not affiliated with Herdr or with the original project.

**[Download the latest release](https://github.com/sandikoprastyo/herdr-middle-earth-tui/releases/latest)** (Windows) · [How to install](#install) · [Changelog](CHANGELOG.md)

The menu speaks **English** (the default) or **Indonesian**: click **⚙ Settings** and pick one under **Language / Bahasa**. It applies at once, to the menu, the sidebar status, the wiki, and the language Gandalf, the daily update and reviews answer in. Character and place names are not translated.

## Screenshots

![Herdr with the Middle-earth theme: spaces and agents on the left, the agent terminal in the middle, the menu on the right showing a Wiki page](docs/layout.png)

Left: your spaces (named after realms) and agents (named after characters, with status and context use). Middle: your terminal. Right: the menu.

![The Changes menu listing uncommitted files and unpushed commits for each repo](docs/changes.png)

The **Changes** menu.

![The Wiki menu listing your agents, the characters with a skill, the other characters and the places](docs/wiki.png)

The **Wiki** menu: every character and place. Screenshots use sample projects.

<img src="docs/buddy.png" alt="The buddy's two sides: wide blue-eyed Sméagol on the left, narrow green-eyed Gollum on the right" width="420">

The **buddy**: Sméagol (left) and Gollum (right), as the program draws them.

## What you get

- Mordor (dark) and Shire (light) colours, a character name for each agent, a realm name for each space, and notification sounds. A name stays with the agent's session, also after a restart. Twelve characters have a role (Gandalf, Aragorn, Legolas, Gimli, Sam, Elrond, Galadriel, Saruman, Bilbo, Merry, Arwen, Faramir): only an agent that `/gandalf` starts under that name, such as `legolas` or `legolas-2`, wears it, and its Wiki page says what it does. The one agent you call `/gandalf` in wears Gandalf. Every other agent gets a random name from the rest, except Gollum, who is the menu's buddy.
- A Windows notification when an agent finishes or needs an answer (can be turned off in Settings).
- In **Worker**: a board with each agent's task, time and last report; a warning when two agents change the same repo; and **Continue last night**, which asks stalled agents to go on after you confirm, and never answers a trust or permission prompt.
- **Ready to merge**, at the top of **Changes**: worktrees with commits the main branch (the remote's default, else `main` or `master`) does not have, how many, and whether merging would conflict, checked with `git merge-tree` without touching a working tree. **Ask for review** sends the branch's diff to Gandalf. **Merge** appears only without conflicts and with both worktrees clean, asks you to confirm, and checks again before running. It never pushes, forces, resets or removes a branch or worktree, and it does not merge while the main worktree has an unfinished merge, cherry-pick, revert or rebase. Git hooks set in the repo are not run, and git never fetches here: in a partial clone, a diff or merge that needs a missing object fails. Needs git 2.38+.
- **Needs you**, at the top of **Worker**: agents waiting for a permission or an answer, and agents with words typed but not sent. A click jumps to the pane; the menu never presses a key or answers. Unsent text is detected for `claude`, `omp` and `agy` only, by the colors of their input box; on a screen without colors, and for other harnesses, only the waiting state is shown.
- **Auto report** (on by default, off in Settings): when an agent finishes a turn that left a commit, a changed file or a `*.result.md` in `%APPDATA%\herdr\middle-earth\handoff`, a three-line note lands in the Inbox: what got done, what was not tested, and the commit and branch. It is read from git and that file, without calling a model and without copying the agent's screen. One note per turn. Agents that share a folder can show up in each other's note.
- **Buddy** (on by default, off or switched in Settings): Gollum lives in a small window of his own over Windows Terminal, wide-eyed and pleading as Sméagol, narrow-eyed and grinning as Gollum. He crawls, scurries, squats and looks about, startles when clicked, kicks when picked up and lands in a heap when dropped.
  - **He keeps off your text:** a few times a second he asks Windows (UI Automation, read-only) which cells of the terminal are blank and stands only on those, low ones first. When text appears under him he moves, shrinks to a smaller size if only that fits, and hides if nothing does; on a full screen you will not see much of him. This is not instant: new text can sit under him for up to about half a second, and while you drag him or he falls he can be over text. What is read is turned into blank-or-not in memory and dropped; nothing is stored or sent. The menu keeps a few blank rows at its foot for him, so there is normally a spot for him there. In Settings he can be told to stay put, and the menu to keep no rows. He never takes the keyboard, and hides when another application or a tab not showing Herdr is in front.
  - **Voice:** he has a voice of his own, made on your machine by the Windows speech engine: he speaks when clicked, picked up or dropped, and now and then mutters to himself (mute him in Settings). He can be kept floating below the menu items instead, where he also remarks while idle and when an agent gets blocked or finishes; those are built-in lines, no model is called and nothing leaves the machine.
  - **Chat:** click him to open it in the current tab's menu. **Sméagol** (default) is friendly, for brainstorming and explaining code; **Gollum** argues against your idea. Only what you type in that chat goes to the model, the light one of your Gandalf brain, with no tools: it cannot open, edit or run anything. The chat is kept until that menu closes. After a reply, **Send to Gandalf** hands the whole chat to the running Herdr agent named `gandalf` to turn into a brief, only when you click it and only while that agent is idle or done; the chat is written to `%APPDATA%\herdr\middle-earth\handoff\chat` and stays there.
- **Second pair of eyes** (off by default, spends model quota): another run checks an agent's report against its diff and puts the verdict in the Inbox.
- **Ask about your day** in an Inbox note ("what did I do today", "daily hari ini gua ngapain"): Gandalf answers from the same data **Write daily** uses, in your daily format. Only a note that asks this sends that data to the model; its follow-ups do too. The data includes the first lines of today's `*.result.md` reports in the handoff folder, minus lines that look like a key or password.
- **Faramir**, a researcher: ask `/gandalf` what is new in a field or which option to pick, and he answers from primary sources, without a shell and able to write only his reports. What is and is not locked is under [Supported agent harnesses](#supported-agent-harnesses).
- **Updates from the menu:** **↑ v…** shows when a newer release is out, and the installed version shows at the foot of the menu. See [Updating](#updating).
- A Windows Terminal profile with a backdrop.
- A pixel icon for every character and place in the sidebar, through an icon font built at install time. Outside Windows Terminal the icons show as boxes; switch to emoji in the Settings menu.
- A menu on the right:

| Menu | What it does |
|---|---|
| Inbox | Brainstorming notes that Gandalf answers (through `omp`, `claude` or `agy`, your choice) |
| PR, Issue | From GitHub (`gh`) or GitLab (`glab`) |
| Kanban | Jira, ClickUp or Trello |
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
| `/fellowship` | `omp` |
| `/gandalf` | `omp`, `claude`, `agy` or `opencode` |
| `/task` | `omp` or `claude` |

Faramir works with the `faramir-research` skill, which the installer adds for all four: explore (what is new) or research (compare and recommend), from primary sources. Reports are also saved to `Research\` in your notes folder, which **Write daily** does not read.

`/gandalf` starts Faramir with `hme-tui faramir <omp|claude|agy|opencode>`: in an empty folder of his own (`middle-earth\faramir`), without a shell, and with the limits each CLI can enforce. An agent you start or name `faramir` any other way has only the skill's instructions.

| CLI | Commands | Writing | Reading files | Web pages |
|---|---|---|---|---|
| `claude` | refused | only `.md` in `Research\` and `.result.md` in the handoff folder | only those two folders and his own | any URL |
| `omp` | refused | the same | the same | any URL |
| `opencode` | refused | the same | the same, never `.env` | any URL |
| `agy` | refused | there without asking; his own folder and `%TEMP%` refused; **anywhere else it asks you** | **not limited** | **cannot open pages, search only** |

Not locked, in all four:

- A URL can carry data out. He sees little (briefs, earlier reports), but what a brief says can leave in a request.
- He can overwrite an earlier report or result file, since both are his to write.
- Your own sign-ins stay in the CLI's process: the lock is the CLI's tool rules, not a Windows sandbox. An update to a CLI can change what they do; hooks, plugins and managed settings of yours still run.

He cannot clone repositories any more; he reads their files over https. `claude` may ask once whether to trust his folder.

The installer adds these commands; see [extras/](extras/) for what each one does.

Herdr needs an integration for each agent to know which session it is in: without one a hero's name does not survive a Herdr restart, and the board cannot show the task and last report. For `omp` and `opencode` the integration also reports the status; without it Herdr can show them idle while they work. The installer offers to install it for `omp`, `claude`, `agy` and `opencode` on your `PATH`, and `hme-tui doctor` marks one that is missing or old. To do it yourself: `herdr integration install omp` (or `claude`, `opencode`, `antigravity-cli` for `agy`). Restart an agent that was already running.

## Memory use

Measured on 2026-12-31 on one PC. The menu and the buddy are small next to an agent CLI. The music player, which is on by default, is not: it takes more than the menu, its console host and the buddy together.

![Bar chart of RAM use in MB, with the same figures as the table below](docs/ram.svg)

| What | Processes | Working set (MB) | Private bytes (MB) |
|---|---:|---:|---:|
| `hme-tui` menu, one pane | 1 | 10.9 | 4.2 |
| Herdr's console host for that pane (`OpenConsole.exe`) | 1 | 15.2 | 4.3 |
| Buddy (`hme-tui pet`) | 1 | 27.0 | 7.5 |
| Music player (PowerShell and its console) | 2 | 141.0 | 90.6 |
| Herdr server and client, 20 panes open | 2 | 90.6 | 124.2 |
| `claude`, idle | 4 | 230.9 | 238.1 |
| `agy`, idle | 3 | 268.8 | 201.2 |
| `opencode`, idle | 5 | 534.2 | 1030.8 |
| `omp`, idle | 3 | 709.8 | 1090.9 |

- **Each extra menu pane** adds the menu and a console host: about 26 MB working set, 8.5 MB private. This is the median over 10 open menus.
- **One menu and the buddy:** about 53 MB working set, 16 MB private. **With music on:** about 194 MB and 107 MB. **Stop** in the Music menu ends the player.
- **Plan usage figures:** if `claude` is installed, the menu runs `claude -p /usage` at most once every 5 minutes. In 3 runs it peaked at 164 to 175 MB working set and 170 to 200 MB private, for 6 to 10 seconds.
- **Agents in real work use more.** Six `omp` sessions that had been working on this PC, with their child processes: 602 to 1118 MB working set, 1247 to 1538 MB private each.
- **`omp` also has one shared background process** for all sessions, not in the rows above: 93.9 MB working set, 408.4 MB private.
- **`opencode` leaves a background service running** after its window closes. The service is counted in its row.
- **MCP servers** an agent starts are in its row. Here `claude`, `agy` and `opencode` each ran one (FigCraft, about 15 MB working set); `omp` had no MCP server process when sampled. Your servers change these figures.
- Menu, buddy, music and agent rows include child processes. Agent rows leave out what Herdr adds to every agent pane: a console host and a PowerShell shell (54 to 91 MB working set, 66 to 73 MB private).

### How it was measured

PC: Intel Core i7-1185G7, 32 GB RAM, Windows 11 Pro build 26300. Versions: `hme-tui` 1.6.4 (the release program), Herdr 0.9.5, `omp` 19.9.1, Claude Code 2.1.358, `agy` 1.6.7, `opencode` 2.4.5, Bun 1.4.5.

Each agent was started fresh in a new Herdr tab, left at its input box with nothing typed, and sampled a few minutes later: 10 samples, 3 seconds apart, and the median of each. The music player was started on its own with the volume at 0. 1 MB is 1,048,576 bytes.

To repeat it, paste this into PowerShell and give it a process id. It adds up that process and everything it started:

```powershell
function Measure-Tree([int]$Id, [int]$Samples = 10, [int]$Seconds = 3) {
  $rows = foreach ($i in 1..$Samples) {
    $all = Get-CimInstance Win32_Process
    $tree = @($all | Where-Object ProcessId -eq $Id)
    for ($n = 0; $n -lt $tree.Count; $n++) {
      $p = $tree[$n]
      $tree += @($all | Where-Object { $_.ParentProcessId -eq $p.ProcessId -and $_.CreationDate -ge $p.CreationDate -and $_.ProcessId -ne $p.ProcessId })
    }
    [pscustomobject]@{
      n    = $tree.Count
      ws   = ($tree | Measure-Object WorkingSetSize -Sum).Sum / 1MB
      priv = ($tree | Measure-Object PrivatePageCount -Sum).Sum / 1MB
    }
    Start-Sleep $Seconds
  }
  $median = { param($name) $v = @($rows.$name | Sort-Object); ($v[[math]::Floor(($v.Count - 1) / 2)] + $v[[math]::Ceiling(($v.Count - 1) / 2)]) / 2 }
  [pscustomobject]@{ Processes = & $median n; WorkingSetMB = [math]::Round((& $median ws), 1); PrivateMB = [math]::Round((& $median priv), 1) }
}

# Find the process ids, then measure one.
Get-CimInstance Win32_Process | Where-Object { $_.Name -match '^(hme-tui|herdr|OpenConsole|omp|claude|agy|opencode)\.exe$' -or $_.CommandLine -match 'player\.ps1|__omp_worker_daemon' } |
  Format-Table ProcessId, ParentProcessId, Name, CommandLine
Measure-Tree -Id 1234
```

Use the outermost process of an agent (the one its pane's shell started). The Herdr server is the parent of every pane, so for Herdr read the server and client alone: `Get-Process -Id <server>, <client> | Format-Table Id, WorkingSet64, PrivateMemorySize64`. An `opencode` service started by an earlier window is not a child of the new one; measure it separately and add it.

### Limits

- One PC, one day. Other hardware, versions, settings, plugins and MCP servers give other figures.
- Adding up working sets counts memory shared between processes more than once. Private bytes is memory a process has reserved for itself, not all of it necessarily in RAM. Task Manager's **Memory** column is a third figure (private working set), so it will not match either.
- Idle means just started. Chats, tool runs and long sessions grow. `agy` ran in a small folder it already trusted, the other three in this repository.
- The menus and Herdr were measured as they were in use. The buddy grew from 23 to 27 MB working set over a few minutes; how far it goes over hours was not measured.
- Work the menu starts on demand (Inbox, review, Write daily, update checks, `git`, `gh`) is not included.

## Requirements

This theme and menu are for the **Herdr TUI**, the version of Herdr that runs in a terminal.

Required:

- Windows 10/11 and Windows Terminal
- The [Herdr](https://herdr.dev/tui) TUI 0.9.3 or newer (tested with 0.9.5)
- git 2.38 or newer (tested with 2.51)
- At least one agent CLI: `omp`, `claude`, `agy` or `opencode`
- `gh` (GitHub) or `glab` (GitLab)
- Rust 1.88 or newer, installed with [rustup](https://rustup.rs), only if you build from source

The installer offers to install everything above that is missing, except Rust.

Depending on the menus you use:

- `omp`, `claude` or `agy`, signed in, for Gandalf (see the table above); `opencode` cannot be Gandalf's brain
- `gh auth login` or `glab auth login`
- a Jira, ClickUp or Trello token
- `claude`, for the usage figures at the top right

## Install

### Step 1: Get the program and install it

Choose **one** of the two options.

**Option A: from a release**

1. Open the [latest release](https://github.com/sandikoprastyo/herdr-middle-earth-tui/releases/latest) and, under **Assets**, download `hme-tui.exe`.
2. Open PowerShell in the folder you downloaded it to.
3. Run:

```powershell
Unblock-File .\hme-tui.exe
.\hme-tui.exe install
```

You can also double-click `hme-tui.exe`: opened without a command, it shows a menu to install, or to copy a prompt for your agent CLI.

The program is not code-signed, so Windows may warn about it. To check the download, compare the output of `(Get-FileHash .\hme-tui.exe).Hash` with the value in `hme-tui.exe.sha256` from the same release (upper or lower case does not matter).

**Option B: from source**

1. Check that `cargo --version` shows 1.88 or newer.
2. Run:

```powershell
git clone https://github.com/sandikoprastyo/herdr-middle-earth-tui.git
cd herdr-middle-earth-tui
cargo build --release --manifest-path rust\Cargo.toml
.\rust\target\release\hme-tui.exe install
```

### Step 2: Answer the four questions

Move with the arrows, tick or untick with Space, confirm with Enter, go back a step with ← or Backspace, cancel with `q`. Unticking a program only leaves it out; nothing is uninstalled.

1. **Language:** English or Bahasa Indonesia.
2. **Agent CLI:** `omp`, `claude`, `agy` and `opencode`. At least one is required.
3. **Git host:** GitHub (`gh`), GitLab (`glab`), or not used.
4. **Kanban:** Jira, ClickUp, Trello, or not used.

It then lists what you chose and every command it will run, and installs only after you confirm. Missing programs, Herdr and git included, are installed with the vendor's install script or `winget`. If Herdr, git, the git host's program or every chosen agent is still missing, the menu is not installed. Sign in to each program before using it.

Last, it asks `[y/N]` about the Herdr integration of each agent you ticked that is on `PATH` without a current one. An agent you have just installed may have to be run once first: run `hme-tui install` again, or follow the fix `hme-tui doctor` prints.

#### Or let your agent CLI do it

Without a console there are no menus, so the choices are flags:

```powershell
.\hme-tui.exe install --agent claude,omp --git github --kanban trello --yes
```

`--yes` installs what is missing without asking, accepts winget's agreements and adds the Herdr integrations. Without it, the installer lists the commands to run and installs nothing while something is missing.

### Step 3: Add the `hme-tui` shortcut

The program is installed in `%APPDATA%\herdr\middle-earth\app`, which is a long path to type. Run this once in PowerShell to call it as `hme-tui` (short for herdr-middle-earth-tui):

```powershell
if (!(Test-Path $PROFILE)) { New-Item -ItemType File -Path $PROFILE -Force | Out-Null }
Add-Content $PROFILE ''
Add-Content $PROFILE 'function hme-tui { & "$env:APPDATA\herdr\middle-earth\app\hme-tui.exe" @args }'
. $PROFILE
```

If PowerShell says that running scripts is disabled, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned`, then `. $PROFILE` again. The shortcut works in PowerShell only, not in Command Prompt.

Check that everything is in order:

```powershell
hme-tui doctor
```

### Step 4: Open the Herdr TUI

1. Close Windows Terminal and open it again.
2. Click `˅` beside the tabs and choose **Herdr Middle-earth**.
3. Continue with [First-time setup](#first-time-setup).

### Troubleshooting

Run the doctor to check your setup (`hme-tui` is the shortcut from [Step 3](#step-3-add-the-hme-tui-shortcut)):

```powershell
hme-tui doctor
```

![Output of hme-tui doctor: the checks show [ok], glab (not installed) shows a [--] note, and the last line says "Nothing to fix."](docs/doctor.png)

- `[ok]` means the check passed.
- `[--]` is a note, not an error. For example, a `[--]` line for an optional tool you do not use, such as `glab`, is fine to leave as it is.
- `[!!]` needs fixing; follow the fix printed below it. The tools chosen in Settings (Gandalf brain, and `gh` or `glab` for PR & Issue) are not optional, so they show `[!!]` when missing or signed out.

The doctor exits with code 1 only when something needs fixing.

### What the installer changes

The installer copies the program to `%APPDATA%\herdr\middle-earth\app`, adds the theme to Herdr's `config.toml`, installs the icon font for your user only, adds that font as a fallback in Windows Terminal, and links the menu into Herdr. It also adds `/gandalf` and `/task` to `~\.claude\commands` and `~\.omp\agent\commands`, `/fellowship` (which also gives an `omp` coordinator its name back) to `~\.omp\agent\extensions`, and `/gandalf` for `opencode` and `agy` to `~\.config\opencode\commands` and `~\.gemini\antigravity-cli\skills`. Restart Windows Terminal and any running agent afterwards.

It is safe to run again, and that is also how you update (see [Updating](#updating)). Your notes, settings and tokens are never overwritten. In `config.toml` the `theme` and `ui` tables are replaced; your keys, terminal and other settings stay. A file of yours is copied to `*.bak-*` before it changes.

Upgrading from 1.1.x: the program is now `hme-tui.exe` instead of `menu.exe`. Install the new one as above; it removes the old file. Then update your own shortcuts and your Claude status line if they still name `menu.exe`.

## Updating

Once a day the menu asks GitHub for the latest release. When there is a newer one, **↑ v…** shows at the top of the menu: click it, then **Update to v…** in Settings. The menu downloads `hme-tui.exe`, checks it against the release's `hme-tui.exe.sha256`, runs its `install` and reopens. Nothing is installed without that click, and an older release is never installed. If the download or the check fails, the installed version stays. **Check for update** in Settings looks at once. The installed version shows at the foot of the menu where there is room for it. The download needs no sign-in and uses the `curl.exe` that comes with Windows.

To update by hand, which versions before 1.6.0 need, download the new `hme-tui.exe` and run `.\hme-tui.exe install` as in [Install](#install). What changed in each version is in the [changelog](CHANGELOG.md).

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
2. **Kanban:** Jira, ClickUp, Trello, or none. Jira Cloud needs a URL, email and API token. Jira Server/Data Center needs only a URL and a personal access token. Trello needs an API key and a token from <https://trello.com/power-ups/admin>; a card's list is its status, and it counts as done when its due date is ticked or the list is named Done, Selesai or Complete.
3. **Project folder:** the folder that holds your git repos.
4. **Character models:** a light and a heavy model, each with an effort, used when `/gandalf` and `/task` start agents. Empty (the default) leaves both to the agent. **Choose model** lists what `omp models` and `agy models` report, plus Claude Code's documented aliases (it has no list command). A model is only picked from the list; a saved name that is not in it is kept and marked as not available. A name works with the CLI it is listed under. `opencode` takes neither at start.
5. Optional: ticket prefix, notes folder, VPN script, editor.

Tokens go in `%APPDATA%\herdr\middle-earth\.env` (the **Open token file** button in Settings opens it), never in the panel:

```
CLICKUP_API_KEY=pk_...
JIRA_API_TOKEN=...
TRELLO_API_KEY=...
TRELLO_TOKEN=...
```

## Using /gandalf

`/gandalf` turns one agent into a coordinator: you give it a short request, and it writes a full brief and hands it to another agent in Herdr. Type it in an `omp`, `claude`, `agy` or `opencode` agent running inside Herdr.

### Send a task

```
/gandalf add a rate limit to the login endpoint
/gandalf find out why the date picker breaks on Safari, to legolas
```

Gandalf picks the character that fits the result you asked for (or a plain worker), shows the task, character and model in a few lines, then sends without waiting. It reuses a resting agent or starts a new one, writes the brief to `%APPDATA%\herdr\middle-earth\handoff`, and reports back when the worker stops. It asks for your approval only for something destructive or visible outside your PC, such as a push, tag or release, and it never answers a trust prompt for you.

The agent stays Gandalf until its session ends: it coordinates and answers questions, and each later task you type is dispatched the same way, without `/gandalf`. It does a task itself only when you explicitly ask.

### Check progress

```
/gandalf status
```

Lists the newest briefs, with each worker's state and its report if there is one. For a blocked worker it shows the last lines of its screen and leaves the answer to you.

### Move the role

Only one agent can be Gandalf. If another one already is, `/gandalf` tells you which pane it is in and stops. To take over:

```
/gandalf takeover
```

The old Gandalf keeps running; only the name moves. A task can follow `takeover`. Do this too after resuming a session: Herdr drops the name when an agent exits.

### Characters

| Character | Picked for | May | May not |
|---|---|---|---|
| Gandalf | Coordination (the agent you typed `/gandalf` in); review only when you ask | read, brief, start agents, review | edit or build unless asked |
| Aragorn | Large features, refactors across files | edit, test, use its own worktree | push, tag, release |
| Legolas | Finding the cause of a bug | read, run a reproduction | change code (it reports file and line) |
| Gimli | Build, tests, clear mechanical fixes | run commands, make small edits | redesign, weaken or delete tests |
| Sam | Docs, daily update, changelog | edit text files, read the git log | change code |
| Elrond | Design, architecture | read, write a design | implement it |
| Galadriel | Planning, risks | read, write a plan | implement it |
| Saruman | Adversarial testing: holes and breaking cases | read, run, write breaking tests | fix what he finds, attack anything outside your PC |
| Bilbo | Translation, i18n | edit text and locale files | change behaviour |
| Merry | Environment and repo setup | install project dependencies, edit local config | change global or system settings without approval |
| Arwen | UI design (with the FigCraft MCP if available) | design, edit UI code | change the logic behind the UI |
| Faramir | Technology research (compare, recommend) and exploration (what is new) | search and read the web, write the report | edit project code, install or run what he finds, sign in anywhere, send anything out |

Which model and effort each character starts with comes from **Character models** in [Settings](#first-time-setup). How Faramir is locked down is under [Supported agent harnesses](#supported-agent-harnesses).

## Data and privacy

- All settings, notes and uploaded files live in `%APPDATA%\herdr\middle-earth`, outside this repo.
- Once a day the menu asks `github.com` which release is the latest. It sends no token and nothing about you beyond the request itself.
- Inbox, Files, Write daily, review and Second pair of eyes **send their content to the model** behind the chosen brain (`omp`, `claude` or `agy`). Do not include confidential data without permission. Reviews skip files such as `.env` and keys, `secrets/` and `credentials/` folders, and files whose changes look like they hold a token, a private key or a quoted `password`, `secret` or `token` value of 8 characters or more. Secrets written any other way are still sent.
- `omp` and `claude` only read the text the menu sends them: they run with no tools and no MCP servers, and `@file` mentions in that text open nothing. With `claude`, Word, Excel and PowerPoint files are turned into text by `omp`, so they need `omp` installed (no login).
- **`agy` is less contained.** It has no way to switch its tools off, so the menu denies their permissions for each call (reading and writing files, commands, URLs, MCP) without touching your `agy` settings, and runs it sandboxed in an empty folder. It **can still search the web and start subagents** (image generation included), so text in a note or attachment could talk it into sending parts of what it was given to the web. It also keeps each call in its own conversation history, and adds your global `agy` rules and skills to it. It takes no pictures, and PDF and Office files need `omp` installed.
- The VPN script runs only after you confirm in the menu and accept the Administrator prompt.

## Doctor

```powershell
hme-tui doctor
```

Checks Herdr, git, `omp`, `claude`, `agy`, `gh` and `glab` (installed and signed in), the Herdr integration of each of `omp`, `claude`, `agy` and `opencode` on `PATH`, the icon font, the Windows Terminal profile, the plugin, the configs, whether the VPN script exists, and `claude` hooks whose program is not on `PATH`, and says how to fix each finding. It only reads: the VPN script is never run and no token or `.env` value is printed. It exits with code 1 when something needs fixing.

## FigCraft

If [FigCraft](https://github.com/storytold/figcraft) is installed, `hme-tui install` offers (`[y/N]`, or without asking with `--yes`) to add its MCP server, under the name `figcraft`, to each of `omp`, `claude`, `agy` and `opencode` on your `PATH` (only the ones you ticked). It never installs FigCraft and leaves an existing `figcraft` entry and your other servers alone. A config that changes is first copied to `<name>.bak-<time>`. `hme-tui doctor` notes an agent that does not have it.

The server is `figcraft-cli mcp` with `Documents\ArtCraft\Agents\FigCraft` as its read and write folder. To have agents work in the window you have open, tick **Preferences › Integrations › AI agents…** in FigCraft, then restart the agent; without that they work without a window, in the same folder.

## Uninstall

```powershell
hme-tui uninstall
```

The FigCraft MCP entries stay, like the Herdr integrations: remove `figcraft` with each agent's `mcp remove` command, or from `%USERPROFILE%\.omp\agent\mcp.json` for `omp`.

This unlinks the menu, removes the theme from `config.toml`, the font, the Windows Terminal profile, the slash commands you have not changed and the program. Your notes, settings, tokens and songs stay in `%APPDATA%\herdr\middle-earth`; delete that folder to remove them too. The `*.bak-*` files beside `config.toml` hold your earlier theme. A running program cannot delete itself, so one copy is left in `%TEMP%`.

Then delete the `function hme-tui` line from your PowerShell profile (`notepad $PROFILE`).

## Development

The program is in `rust/`. The texts people see, the wiki, the sprites and two PowerShell helpers are in `rust/data/`; the theme, backdrop and sounds are in `assets/`. All of it is built into `hme-tui.exe`.

```powershell
cd rust
cargo test
cargo build --release
```

Text goes in `rust/data/text.json`, one key with both languages; a missing key or language fails the build. To try the installer without touching your own setup, point `APPDATA`, `LOCALAPPDATA` and `USERPROFILE` at empty folders and run `hme-tui install --no-herdr --no-font` (`--no-font` leaves the registry alone).

A pushed tag such as `v1.0.0` makes GitHub Actions build `hme-tui.exe` and publish it as a release, with that version's section of [CHANGELOG.md](CHANGELOG.md) as its notes. The steps are in [.github/RELEASING.md](.github/RELEASING.md).

## Credits and disclaimer

- [Herdr](https://herdr.dev), the terminal workspace manager this plugin runs on.
- [herdr-middle-earth](https://github.com/joaovitorwoliveira/herdr-middle-earth) by joaovitorwoliveira, the original idea and the source of the assets listed in [NOTICE](NOTICE).
- The Rust crates built into the program, listed in [NOTICE](NOTICE) with their licences in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

The code and artwork of this project are under the [MIT license](LICENSE). The parts that come from others keep their own licenses, given in [NOTICE](NOTICE).

This is an unofficial, non-commercial fan project. The Lord of the Rings names and characters belong to their respective rights holders, who have not endorsed it.
