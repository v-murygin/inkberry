# Move to Inkberry

You have a panel with another program, and do not want to enter everything again? An AI assistant can move your plugins with their settings. It has a ready skill for that, the folder [skills/move-to-inkberry](../skills/move-to-inkberry/).

| From | What it knows |
|---|---|
| [InkyPi](https://github.com/fatihak/InkyPi) | its own plugins, those by others, and those that you have written yourself |

More programs will follow. [Say](https://github.com/v-murygin/inkberry/issues/new/choose) which one you come from.

## How to

1. [Install Inkberry](install.md) and set it up on the phone. If InkyPi is on the same board, [switch it off](install.md#if-inkypi-is-on-the-board) first; it stays installed.
2. On your computer, install the skill, with [Node.js](https://nodejs.org/). It works with Claude Code, Codex, Cursor, GitHub Copilot, Gemini CLI and others:

   ```sh
   npx skills add v-murygin/inkberry --skill move-to-inkberry
   ```

   Without Node.js, copy its folder to where your assistant looks for skills, such as `.claude/skills/` or `.agents/skills/`.
3. Start the assistant and say where the board is:

   > Move my panel from InkyPi to Inkberry. The board is at me@inkberry.local.

## What happens

- The assistant looks at the plugins of the old program and shows you what comes over and what does not. It goes on when you say yes.
- **Inkberry has the same plugin:** you press **Install** on the phone, if it is not built in.
- **It has none:** the assistant makes it, with [the skill for plugins](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/assistants.md).
- Then your settings come over: what you have entered, keys, calendars, lists of tasks and the hours.

What you have in Inkberry already stays, and nothing is changed in the old program. Keys and the links of your calendars are copied on the board itself, and the assistant does not see them.

Some things cannot come over, such as plugins that sign in to an account on a page of the service, or photos: you add those afterwards, on the phone or with an [assistant](control.md).
