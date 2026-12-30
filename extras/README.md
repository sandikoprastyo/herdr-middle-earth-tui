# Extras: agent commands and status line

Optional add-ons for Claude Code and `omp` inside Herdr. The installer does not add them; copy the files you want by hand.

| File | What it does |
|---|---|
| `claude/commands/gandalf.md`, `omp/commands/gandalf.md` | `/gandalf`: turns a short request into a brief and hands it to a resting agent |
| `claude/commands/task.md`, `omp/commands/task.md` | `/task`: starts an agent on a ClickUp/Jira task in its own git worktree |
| `omp/extensions/fellowship.ts` | `/fellowship` (`omp` only): lists the agents, then jumps to one or hands it a task. `omp` runs it itself |

The commands reply in the language you write in. The Claude Code status line is part of the program (`menu claude-status`), so there is no file to copy for it.

## Requirements

- Windows and [Herdr](https://herdr.dev). The commands only work inside Herdr.
- The theme installed first (`menu.exe install`, see the main README): `/gandalf` and `/task` keep their files under `%APPDATA%\herdr\middle-earth`, and `/task` asks the installed program for your tasks.
- `/task` also needs a tracker and a project folder, both set in the menu's Settings.

## Install

Run these in PowerShell from this `extras` folder. They overwrite files of the same name, so check for your own versions first.

Claude Code:

```powershell
New-Item -ItemType Directory -Force "$HOME\.claude\commands"
Copy-Item claude\commands\*.md "$HOME\.claude\commands\"
```

For the status line, which shows the model and context use the Herdr sidebar reads, add this to `~/.claude/settings.json`, with your own user name in the path:

```json
"statusLine": {
  "type": "command",
  "command": "\"C:/Users/<you>/AppData/Roaming/herdr/middle-earth/app/menu.exe\" claude-status"
}
```

`omp`:

```powershell
New-Item -ItemType Directory -Force "$HOME\.omp\agent\commands", "$HOME\.omp\agent\extensions"
Copy-Item omp\commands\*.md "$HOME\.omp\agent\commands\"
Copy-Item omp\extensions\fellowship.ts "$HOME\.omp\agent\extensions\"
```

Restart the agent afterwards.

The Claude commands pin a model in their `model:` line; change or remove it if you prefer another.
