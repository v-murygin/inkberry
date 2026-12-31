# Plugins, written by an AI assistant

Inkberry has a skill for AI assistants: a folder with everything that they have to know to write a plugin, to check it and to put it where others can install it. Any assistant that knows [Agent Skills](https://agentskills.io/) can use it.

## With an assistant on your computer

1. Download [inkberry-plugin-skill.zip](https://github.com/v-murygin/inkberry/releases/latest/download/inkberry-plugin-skill.zip) and unpack it. In a copy of this repository it is the folder [skills/inkberry-plugin](../skills/inkberry-plugin/SKILL.md).
2. Put the folder `inkberry-plugin` where your assistant looks for skills, in your project or in your home folder:

   | Assistant | Folder |
   |---|---|
   | Claude Code | `.claude/skills/` |
   | Codex | `.agents/skills/` |
   | Cursor | either of them |

3. Start the assistant anew and say what you want to see, for example: "Make an Inkberry plugin that shows the next three departures from my stop. The data are at this address: …"

It asks what is missing, writes the plugin, draws it and looks at the pictures. For that it needs the program `inkberry` and tells you how to get it.

## With an assistant in a chat window

Attach the file [format.md](../skills/inkberry-plugin/references/format.md), which you can also [download](https://github.com/v-murygin/inkberry/raw/main/skills/inkberry-plugin/references/format.md), and say: "Read this, then write a plugin that shows …". You save the files, run the commands that it names, and send back what they print, together with two or three pictures.

Without the program, pack the folder of the plugin as a ZIP file and drop it on the page **Plugins** of your board, under **From a link or a file**. If something is wrong, it stands there, and you can send that back.

## Before you use the result

Look at what the plugin may do. The panel shows it before you install one, and on your computer it stands in `plugin.toml`: the `[[sources]]` are the sites and devices that it asks. Do not give an assistant keys or links to your calendars.

How it all works, for people: [plugins.md](plugins.md).
