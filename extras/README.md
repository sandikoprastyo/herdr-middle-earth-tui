# Extras: agent commands and status line

Add-ons for Claude Code and `omp` inside Herdr. `hme-tui install` adds the commands; the status line is set up by hand.

| File | What it does |
|---|---|
| `claude/commands/gandalf.md`, `omp/commands/gandalf.md` | `/gandalf`: turns a short request into a brief and hands it to a resting agent |
| `claude/commands/task.md`, `omp/commands/task.md` | `/task`: starts an agent on a ClickUp/Jira/Trello task in its own git worktree |
| `omp/extensions/fellowship.ts` | `/fellowship` (`omp` only): lists the agents, then jumps to one or hands it a task. `omp` runs it itself |

The commands reply in the language you write in. The Claude Code status line is part of the program (`hme-tui claude-status`), so there is no file to copy for it.

## Requirements

- Windows and [Herdr](https://herdr.dev). The commands only work inside Herdr.
- The theme installed first (`hme-tui.exe install`, see the main README): `/gandalf` and `/task` keep their files under `%APPDATA%\herdr\middle-earth`, and `/task` asks the installed program for your tasks.
- `/task` also needs a tracker and a project folder, both set in the menu's Settings.

## Install

`hme-tui install` writes the commands to `~\.claude\commands`, `~\.omp\agent\commands` and `~\.omp\agent\extensions`. A different file of the same name is copied to `*.bak-*` first. `hme-tui uninstall` removes the ones you have not changed. Restart running agents after installing.

For the Claude Code status line, which shows the model and context use the Herdr sidebar reads, add this to `~/.claude/settings.json`, with your own user name in the path:

```json
"statusLine": {
  "type": "command",
  "command": "\"C:/Users/<you>/AppData/Roaming/herdr/middle-earth/app/hme-tui.exe\" claude-status"
}
```

The Claude commands pin a model in their `model:` line; change or remove it if you prefer another.
