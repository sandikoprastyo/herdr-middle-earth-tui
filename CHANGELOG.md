# Changelog

What changed in each version of `hme-tui`, for the people who use it. Downloads are on the [Releases](https://github.com/sandikoprastyo/herdr-middle-earth-tui/releases) page.

## 1.7.1 - 2027-01-01

### Fixed

- An `omp` coordinator gets its name `gandalf` back by itself after `!cd`, `/resume` or a Herdr restart, once that session is open again. It never takes the name from another agent.

## 1.7.0 - 2027-01-01

### Added

- The buddy chat has a **Send to Gandalf** button: it hands the conversation to the running agent named `gandalf` to turn into a brief, so there is nothing to copy and paste. Nothing is sent until you click, and not while that agent is busy or waiting on you.

### Fixed

- Chatting with the buddy, and asking Gandalf from the Inbox, no longer make an extra agent show up in Herdr's sidebar while the answer is written.

## 1.6.5 - 2026-12-31

### Fixed

- Auto report and the second look work for turns started with a slash command such as `/gandalf` or `/task`. A compaction or an interrupt no longer moves the start of a turn.
- A new agent in a pane no longer announces the previous one's turn as done, and an agent first seen already working gets its report.
- Two panes on one session no longer announce "done" every few seconds.
- A file added with the same content on both branches no longer blocks a merge.
- One ticked Trello card no longer makes its whole list look Done.
- Running the installer again keeps "not used" for the git host and the kanban; the installer now offers it.
- No more "(empty note)" in the Inbox while Gandalf answers.
- The update notice shows the whole version, and a conflicting file keeps its name in a narrow panel.
- A failed update is always reported, and the update button comes back if an install dies.
- The installer says why it could not link or reload the plugin and which menu did not reopen.

### Security

- No git command runs on a repo whose settings cannot be read first.
- A time limit now also ends programs that close their output and stay, and what they started.
- The secret filter knows more shapes (unquoted values in `.env` and YAML, API keys, AWS temporary keys, Hugging Face tokens, bearer headers, webhooks), and an attached text file that holds one is refused. PDF, Office files and pictures are not checked.
- A file that is too large or cannot be read is left out of reviews, because it may hold a private key.
- Release builds run without write access, with actions pinned to commits.

### Changed

- Only one install or uninstall runs at a time.
- The installer shows where your old `config.toml` is kept, and does not write one that Herdr rejects.

## 1.6.4 - 2026-12-31

### Changed

- The buddy's speech bubbles are developer jokes now, in English and Indonesian, and in chat he is told not to quote the books or films. The Wiki page about Gollum drops a quote too.
- Each release on GitHub shows its section of this changelog as its notes.
- The README links the download and this changelog, and says how to check the download and how to update by hand.

## 1.6.3 - 2026-12-31

### Changed

- The buddy's spoken lines are now about deploys, commits and branches. The voice is made again on your machine to pick them up.

## 1.6.2 - 2026-12-31

This release also brings the version number at the foot of the menu, from 1.6.1, which was never released.

### Changed

- Gollum now mutters about his pull request. The voice is made again on your machine to pick up the new line.

## 1.6.1 - 2026-12-31

Tagged, but never released: the build on GitHub Actions failed, so there is nothing to download. Its change reached users in 1.6.2.

### Added

- The installed version shows at the foot of the menu, where there is room for it.

## 1.6.0 - 2026-12-31

### Added

- Updates from the menu. Once a day it asks GitHub for the latest release; **↑ Update** then downloads it, checks its SHA-256, installs it and reopens the menu. Nothing is installed without your click. **Check for update** in Settings looks at once.

### Fixed

- The Wiki shows one icon per agent, and its pixel art keeps its colours.
- `hme-tui faramir` starts Faramir again instead of failing with "herdr gave no pane".

## 1.5.0 - 2026-12-31

### Added

- The buddy crawls, scurries, squats and looks about, startles when clicked, kicks when picked up and lands in a heap when dropped.
- In Settings you can tell him to stay put, and tell the menu not to keep blank rows for him.

### Changed

- The buddy keeps off your text: he stands only on blank cells of the terminal, shrinks when space is tight and hides when there is none.

## 1.4.0 - 2026-12-31

### Added

- The buddy can live in a small window of his own over Windows Terminal, which you can drag around.
- He has a voice, made on your machine by the Windows speech engine. You can mute him in Settings.

### Changed

- The buddy is redrawn: wide-eyed as Sméagol, narrow-eyed as Gollum, each with his own way of speaking.
- Faramir started by `/gandalf` is locked down: no shell, and he writes only his reports. He reads repositories over https instead of cloning them. See the README for what each agent CLI enforces.

### Fixed

- Panels stay readable in narrow and short panes, including the install wizard.
- Keys typed quickly or held down are all applied, and function and Alt keys no longer act as Escape.
- Escape sequences in file names, titles and diffs are shown as text instead of changing the screen.
- The menu no longer hangs when Herdr does not answer, or when a program leaves a child process running.
- A large Inbox no longer makes the menu lag, and notes made at the same moment no longer overwrite each other.
- Text files saved as UTF-16 are read correctly.
- Installing keeps dotted keys and multi-line strings in Herdr's `config.toml` intact.

## 1.3.0 - 2026-12-31

### Added

- Faramir, a research character, with the `faramir-research` skill: what is new, or what to choose, from primary sources.
- A buddy in the menu, Gollum, who is also Sméagol. Click him to chat or brainstorm; he cannot open, edit or run anything.

### Changed

- **Ready to merge** does not merge while the main worktree has an unfinished merge, cherry-pick, revert or rebase.
- Reviews hold back more secrets, including `secrets/` and `credentials/` folders and quoted passwords.

### Fixed

- The menu responds at once and no longer closes by itself.
- A repository's own git settings can no longer make the menu run commands.

## 1.2.1 - 2026-12-31

### Changed

- There is one Gandalf at a time: `/gandalf` names the agent you call it in `gandalf` and refuses while another live agent holds the name. `takeover` moves the role.
- Agents that Gandalf starts never run `/gandalf` or rename other agents.

## 1.2.0 - 2026-12-30

### Added

- An install wizard that asks for your language, agent CLIs, git host and Kanban, and lists what it will run before it does.
- Trello as a Kanban source.
- The installer adds the `/gandalf`, `/task` and `/fellowship` commands and offers the Herdr integrations; `hme-tui doctor` checks them.
- Character roles, shown in the Wiki. `/gandalf` picks a character to fit the task and coordinates for the whole session.
- `/gandalf` for `opencode` and `agy`.
- Light and heavy character models, each with an effort, in Settings.
- The installer offers to add FigCraft's MCP server when FigCraft is installed.

### Changed

- **The program is now `hme-tui.exe`** instead of `menu.exe`. Installing removes the old file; update your own shortcuts and Claude status line if they still name `menu.exe`.

### Fixed

- Programs are started by their full path, never from the current folder or the program's own folder.
- Private keys and tokens are kept out of everything sent to a model.
- A repository's git filters and signature checker no longer run.
- A click shows what came of it, and wide characters such as emoji and CJK no longer break the layout.

## 1.1.1 - 2026-12-30

### Added

- Ask about your day in an Inbox note ("what did I do today") and Gandalf answers from the day's data.

### Changed

- **Write daily** describes the work of your agents as your own and includes the first lines of today's result reports.

## 1.1.0 - 2026-12-30

### Added

- Auto report: a short Inbox note each time an agent finishes a turn that changed something, without calling a model. On by default.
- **Needs you** at the top of **Worker**: agents waiting for an answer, or with text typed but not sent.
- **Ready to merge** in **Changes**: finished worktrees, checked for conflicts and merged only after you confirm.
- `menu doctor` checks your setup and says how to fix what it finds.

## 1.0.1 - 2026-12-30

### Added

- The installer offers to install missing `omp`, `claude`, `agy`, `gh` and `glab`, one at a time.

### Fixed

- Double-clicking a downloaded `menu.exe` now offers to install it.

## 1.0.0 - 2026-12-30

The first release: `menu.exe`, a single program written in Rust.

### Added

- Middle-earth colours, character names for agents, realm names for spaces, status icons and notification sounds for the Herdr TUI.
- A clickable menu: Inbox, PR, Issue, Kanban (Jira or ClickUp), Summary, Files, Changes, Worker, Wiki, Music and Settings.
- Gandalf answers notes and reviews through `omp`, `claude` or `agy`.
- A board of your agents, **Continue last night**, a warning when two agents change the same repo, and an optional second review of an agent's report.
- Windows notifications when an agent finishes or needs an answer.
- A Wiki of characters and places with pixel art, and background music.
- English and Indonesian.
- Agent commands and a Claude Code status line in `extras/`; the commands are copied by hand.
