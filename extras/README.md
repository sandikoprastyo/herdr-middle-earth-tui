# Extras: agent commands and status line

Optional add-ons for Claude Code and `omp` inside Herdr. `install.ts` does not install them; copy the files you want by hand.

| File | What it does |
|---|---|
| `claude/commands/gandalf.md`, `omp/commands/gandalf.md` | `/gandalf`: turns a short request into a brief and hands it to a resting agent |
| `claude/commands/task.md`, `omp/commands/task.md` | `/task`: starts an agent on a ClickUp/Jira task in its own git worktree |
| `omp/extensions/fellowship.ts` | `/fellowship` (`omp` only): lists the agents, then jumps to one or hands it a task |
| `claude/statusline.js` | Claude Code status line with model and context use, which the Herdr sidebar reads |

The commands reply in the language you write in.

## Requirements

- Windows, [Herdr](https://herdr.dev) and Node. The commands only work inside Herdr.
- `/gandalf` and `/task` keep their files under `%APPDATA%\herdr\middle-earth`, so install the theme first (`node install.ts` in the repository root).
- `/task` also needs a tracker and a project folder, both set in the menu's Setting.

## Install

Run these in PowerShell from this `extras` folder. They overwrite files of the same name, so check for your own versions first.

Claude Code:

```powershell
New-Item -ItemType Directory -Force "$HOME\.claude\commands"
Copy-Item claude\commands\*.md "$HOME\.claude\commands\"
Copy-Item claude\statusline.js "$HOME\.claude\"
```

For the status line, add this to `~/.claude/settings.json`, with your own user name in the path:

```json
"statusLine": {
  "type": "command",
  "command": "node \"C:/Users/<you>/.claude/statusline.js\""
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
