---
name: move-to-inkberry
description: Moves an e-ink panel from another program to Inkberry with all of its plugins and their settings, also the plugins by others and those that the user has written. Finds the same plugin in Inkberry or its store, makes it with the skill inkberry-plugin if there is none, and takes over what the user has entered. Knows InkyPi. Use when someone wants to move, migrate or switch to Inkberry, or to bring a plugin over from another e-ink dashboard.
license: MIT
compatibility: Needs SSH to the Raspberry Pi and Python 3.11 or newer on it. Plugins that are missing are made with the skill inkberry-plugin.
---

# Move to Inkberry

For every plugin that the user has in the old program, whether it came with it, was installed from somebody else or was written by the user: **Inkberry has one like it?** Add it and take the settings over. **It has none?** Make it with the skill `inkberry-plugin`, add it and take the settings over.

The user is done when each of these plugins is on the panel of Inkberry with the settings that it had, or the user knows why one is not.

Each program that this skill knows has a file. **Read it completely before you begin:**

| From | File | `PROGRAM` |
|---|---|---|
| [InkyPi](https://github.com/fatihak/InkyPi) | [references/inkypi.md](references/inkypi.md) | `inkypi` |

If the user comes from another one, say that this skill does not know it yet. Steps 2, 3 and 5 still help, and the user enters the settings on the phone.

The old program stays installed and is only read. **Keys, and addresses such as the link of a calendar, never come into this conversation:** the script hides them and copies them on the board itself. Do not print the files with the settings or keys of either program.

## 1. Look at both

Inkberry has to be installed and set up on the phone first: [install.md](https://github.com/v-murygin/inkberry/blob/main/docs/install.md). Only one program can have the panel. Switch the old one off only after the user has said yes.

Ask for the SSH address of the board, if you do not know it. The file of the program says how to find its folder, `OLD` below. Copy [scripts/move.py](scripts/move.py) to the board and look:

```sh
scp scripts/move.py BOARD:move.py
ssh BOARD 'sudo python3 move.py show PROGRAM OLD /var/lib/inkberry'
```

It prints what the old program has, and what Inkberry has already:

- `lists` are the plugins with their hours. `old` is where one stands; the plan in step 4 needs it.
- `from` says whose a plugin is: the program's own, the repository of somebody else, or only its folder on the board, often because the user has written it.
- `unused` are plugins by others that are installed, but not in use and without settings. Ask the user whether they shall come along.

## 2. Find the same plugins

For each one look in this order:

1. The file of the program: its own plugins, and below them those by others that are known.
2. For one by others or by the user that is not in there, **read its folder first**, on the board: what it shows, which service it asks, what each setting does, and whether it keeps anything of the user in files of its own. The name alone says too little. Then look in [the store](https://github.com/v-murygin/inkberry-plugins/tree/main/plugins), by what the plugin shows. Read `about` in `locales/en.json` and the settings in `plugin.toml`. It is the same if it shows the same fact from the same service, or from another one that needs nothing new from the user.
3. Neither has it: it has to be made.

Show the user one table, and ask once whether to go on:

| Until now | Whose | In Inkberry | What comes over | What does not |
|---|---|---|---|---|

Name in the last column each setting that has no place in Inkberry, such as a colour or a size of letters. Leave out what Inkberry shows already, unless the user wants it twice.

## 3. Get the plugins

**Built in** (`calendar`, `note`, `photos`, `tasks`, `today`, `weather`): nothing to do.

**In the store:** ask the user to open **Plugins**, **More plugins** on the phone and to press **Install** on each; name them all at once. Installed this way they get new versions. They need not be set up or added there, because step 4 does it. Run `show` again and see that they stand under `installed`.

**Missing:** make it with the skill `inkberry-plugin`. If you do not have it: `npx skills add v-murygin/inkberry-plugins`. Everything that it asks first, the old plugin answers, so ask the user only what stays open:

- Copy the folder of the plugin to the computer and read all of it. The file of the program says what stands where.
- Make the same plugin: the same facts, service and choices. Draw it anew by the rules of that skill.
- Every setting that the user has filled in gets a setting in the new plugin, if it still has a meaning. A key, a password or a token becomes one of the type `secret`.

When the user is content with its pictures, put it onto the board:

```sh
scp -r ID BOARD:ID
ssh BOARD 'sudo cp -R ID /var/lib/inkberry/plugins/ && sudo chown -R _inkberry: /var/lib/inkberry/plugins && rm -r ID'
```

Make `/var/lib/inkberry/plugins` first if it is not there. Ask at the end whether the user wants to give the plugin to others; that skill says how.

If a plugin cannot be made, for example because it signs in to an account on a page of the service, drives pins or takes a picture of a web page, say so and go on with the others.

## 4. Take the settings over

Write `plan.json`. Take the keys and options of the settings from the `plugin.toml` of each plugin, and translate the values by their meaning:

```json
{
  "change_every_minutes": 60,
  "calendars": [
    { "name": "Family", "link": { "old": [0, 1, "calendarURLs[]", 0] } }
  ],
  "screens": [
    { "id": "calendar", "plugin": "calendar", "settings": { "show": "month", "calendar": ["Family"] } },
    { "id": "holiday", "plugin": "countdown", "name": "Holiday",
      "when": { "from": "07:00:00", "to": "22:00:00" },
      "settings": { "title": "Italy", "date": "2027-06-19" } },
    { "id": "feed", "plugin": "feed", "settings": { "address": { "old": [0, 3, "feedUrl"] } } },
    { "id": "ai-text", "plugin": "ai-text",
      "settings": { "service": "openai", "what": "own", "words": { "old": [0, 4, "textPrompt"] } },
      "secrets": { "openai-key": { "env": "OPEN_AI_SECRET" } } },
    { "id": "shopping", "plugin": "tasks", "name": "Shopping", "tasks": ["Milk", "Bread"] },
    { "id": "message", "plugin": "note", "message": "Back at eight" }
  ]
}
```

- `{ "old": [list, plugin, setting, …] }` takes a value of the old program as it is, and `{ "env": NAME }` one of its `keys`. Use them for everything that `show` hides.
- **screens:** one for each plugin in `lists`, in the same order. `id` is new and has only `a-z`, `0-9`, `-` and `_`. `name` is the one that it had, at most 40 letters; leave it out if it says no more than the name of the plugin.
- **An address of the board itself,** such as `localhost` or `127.0.0.1`, does not work in Inkberry. Write the address that the board has in the home network.
- **What a plugin keeps in files of its own** is not in `old`. Write it into the plan if it is not private. A key or a password there the user types on the phone afterwards.
- **settings:** leave out what the user has not chosen; the plugin then takes its default. A choice and a date are text, a box is `true` or `false`.
- **when:** the `hours` of its list. Leave it out for a whole day, `00:00` to `24:00`. `24:00` is `00:00:00` here. A list in the night, such as `21:00` to `03:00`, works as it is. If a plugin stands in several lists, it gets a screen for each.
- **place:** `{ "name": "Hamburg", "latitude": 53.55, "longitude": 9.99, "time_zone": "Europe/Berlin" }`, only if it is another one than that of the panel. `"imperial": true` or `false` likewise.
- **change_every_minutes:** that of the old program, at most 720. Leave it out if the user has chosen it in Inkberry already, or if there is only one plugin.

Then add it. Inkberry has to be stopped for these seconds, or it writes its own settings over the new ones. It starts again in any case:

```sh
scp plan.json BOARD:plan.json
ssh BOARD 'sudo systemctl stop inkberry && sudo python3 move.py write PROGRAM OLD /var/lib/inkberry plan.json; sudo systemctl start inkberry'
```

The script only adds: what the user has in Inkberry stays. If something in the plan does not fit, it says what, and writes nothing. Correct the plan and repeat. The files as they were lie beside the new ones as `settings.toml.before-move` and `states.json.before-move`.

## 5. Look and tell

```sh
ssh BOARD 'systemctl is-active inkberry; sudo journalctl -u inkberry -n 30 --no-pager'
ssh BOARD 'sudo python3 move.py show PROGRAM OLD /var/lib/inkberry; rm move.py plan.json'
```

Every plugin of the plan has to stand under `screens`. Ask the user to open **Plugins** on the phone: each tile shows its picture, and one that has no data says why. Correct what is wrong there, on the phone or with the user.

Tell the user

- what is on the panel now, and which settings came over,
- what did not, and why,
- how to go back: the file of the program says it. The old program is as it was.
