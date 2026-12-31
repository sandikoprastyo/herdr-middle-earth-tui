# Extras: agent commands, skill and status line

Add-ons for Claude Code, `omp`, `agy` and `opencode` inside Herdr. `hme-tui install` adds the commands and the skill; the status line is set up by hand.

| File | What it does |
|---|---|
| `claude/commands/gandalf.md`, `omp/commands/gandalf.md` | `/gandalf`: makes the agent you call it in the coordinator for the rest of the session. It picks a character for the task (Aragorn, Legolas, Gimli and so on, each with its own job; the light model from Settings, the heavy one only for hard design calls or a retry), turns the request into a brief, sums it up and hands it at once to a resting agent, or a new one if none is free, without asking, and reports when that agent finishes or gets stuck. An agent it starts is named after the character (`legolas`, `legolas-2`) and shows as that character in the sidebar. The agent you call it in names itself `gandalf`, and there is only one at a time: while another live agent holds the name, `/gandalf` only tells you its pane. `/gandalf takeover` moves the role; the old one stays open. A resumed session needs `/gandalf` again |
| `skills/faramir-research/SKILL.md` | The research skill of Faramir, for all four: *explore* lists what is new, *research* compares and recommends. Claims rest on primary sources, with a link and a date; he edits no code and runs nothing he finds. Reports go to `Research\` in your notes folder. `/gandalf` starts him with `hme-tui faramir`, without a shell and able to write only his reports (what each CLI enforces: the main README) |
| (made by the installer) | `/gandalf` for `opencode` (the `omp` file) and `agy` (a skill made from it) |
| `claude/commands/task.md`, `omp/commands/task.md` | `/task`: starts an agent on a ClickUp/Jira/Trello task in its own git worktree |
| `omp/extensions/fellowship.ts` | `/fellowship` (`omp` only): lists the agents, then jumps to one or hands it a task. `omp` runs it itself |

The commands reply in the language you write in. The Claude Code status line is part of the program (`hme-tui claude-status`), so there is no file to copy for it.

## Requirements

- Windows and [Herdr](https://herdr.dev). The commands only work inside Herdr.
- The theme installed first (`hme-tui.exe install`, see the main README): `/gandalf` and `/task` keep their files under `%APPDATA%\herdr\middle-earth`, and `/task` asks the installed program for your tasks.
- `/task` also needs a tracker and a project folder, both set in the menu's Settings.

## Install

`hme-tui install` writes the commands to `~\.claude\commands`, `~\.omp\agent\commands`, `~\.omp\agent\extensions`, `~\.config\opencode\commands` and `~\.gemini\antigravity-cli\skills`, and the `faramir-research` skill to `~\.claude\skills`, `~\.omp\agent\skills`, `~\.config\opencode\skills` and `~\.gemini\antigravity-cli\skills`. `/task` and `/fellowship` are not made for `agy` or `opencode`. A different file of the same name is copied to `*.bak-*` first. `hme-tui uninstall` removes the ones you have not changed. Restart running agents after installing.

For the Claude Code status line, which shows the model and context use the Herdr sidebar reads, add this to `~/.claude/settings.json`, with your own user name in the path:

```json
"statusLine": {
  "type": "command",
  "command": "\"C:/Users/<you>/AppData/Roaming/herdr/middle-earth/app/hme-tui.exe\" claude-status"
}
```

No command names a model: agents are started with the light or heavy model and effort set in the menu's Settings, or with their own default when those are empty. `opencode` takes neither when it starts, so the settings do not apply to it.
