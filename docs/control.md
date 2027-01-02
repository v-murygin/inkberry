# Control the panel from a computer

- [With an AI assistant](#with-an-ai-assistant): in your own words
- [With the command line tool](#with-the-command-line-tool): in a terminal, or in a script
- [From a program of your own](#from-a-program-of-your-own): every address of the board, with JSON

All three can do nearly everything that the [pages on the phone](phone.md) do. Only the list of phones and computers, with the button that removes one, is there alone. All three need Inkberry 0.3.0 or newer on the board, and a computer in the same network at home.

## With an AI assistant

> Put the weather on the panel.

> Write on the panel: back at six.

> Add the football table, and show it only at weekends.

An assistant that can run commands does this with the skill [inkberry-panel](../skills/inkberry-panel/). It works with Claude Code, Codex, Cursor, OpenCode and others.

1. Install the skill on your computer, with [Node.js](https://nodejs.org/). It also needs Python 3.9 or newer, which a Mac has after `xcode-select --install`, and most Linux systems have.

   ```sh
   npx skills add v-murygin/inkberry --skill inkberry-panel -g
   ```

   Without Node.js, copy the folder to where your assistant looks for skills, such as `~/.claude/skills/` or `~/.agents/skills/`.
2. Start the assistant anew and say: "Connect to my Inkberry panel." The panel shows a code of 8 digits. Tell them to the assistant.
3. Say what you want to see.

This is needed once, and then counts for every assistant on this computer. Many assistants run commands in a sandbox that does not reach your network. They then ask whether this command may run outside of it: allow it, if you like for good.

**What to know.** The assistant can change everything that you can change on the phone, and the company behind it gets what it reads, such as your notes, tasks, events, photos and the picture on the panel. It never gets a saved key, or the link or the password of a calendar. It asks before it installs or deletes something, or switches the board off; this is what its skill tells it, and not a lock. Enter keys, passwords and private links on the phone and not in the conversation. To take the access away, open **Settings, Phones and computers** on the phone and remove the computer with "(AI)" in its name.

## With the command line tool

The skill uses one file, [inkberry-panel.py](../skills/inkberry-panel/scripts/inkberry-panel.py), and you can use it, too. It needs nothing but Python.

```sh
python3 inkberry-panel.py connect                  # the panel shows a code
python3 inkberry-panel.py connect --code 4839 2071 # with your digits
python3 inkberry-panel.py show weather
python3 inkberry-panel.py note "Back at six"
python3 inkberry-panel.py calendar --holidays DE   # asks for the region
python3 inkberry-panel.py --help                   # all commands; each has its own --help
```

- If the board is not at `http://inkberry.local:8080`, put its address behind `connect`. It stands on the panel beside the code.
- Each command prints one JSON object, which is mostly the answer of the board as described below. The exit code is 0 if it is done or on its way, and 1 if not. Then `error` and `text` say why, with the words below and a few of its own: `not_connected`, `not_found`, `blocked` (by the sandbox of an assistant), `too_old` (the board), `wrong_address`, `no_answer`, `no_such_file`, `exists` and `not_written`.
- While the panel is busy, it waits up to a minute and tries again.
- A key or a password is never an option, where other programs could read it. It comes from a line of the standard input or from the environment: `plugin ID --secret KEY` from `INKBERRY_SECRET_KEY`, and the password of a calendar from `INKBERRY_SECRET_PASSWORD`. What you type as an option is visible to other programs on the computer, such as `--user` and the link of a calendar. For a private link type `-` instead: `calendar "Club" -` takes it from such a line or from `INKBERRY_SECRET_LINK`.
- The access is kept in `~/.config/inkberry-panel/access.json`, which only you can read. It goes only to the address that stands there.

## From a program of your own

It uses the same board and the same sign-in as the pages, with JSON in place of pages. What follows has every address that there is.

### Rules

- The address is that of the pages, such as `http://inkberry.local:8080`, and only in the network at home.
- **Each POST needs the header `Origin`** with exactly this address, such as `Origin: http://inkberry.local:8080`. Without it the answer is 403, as for a page of another website.
- **The access** is the sign-in of a computer. Send it as a cookie: `Cookie: inkberry=ACCESS`. It stands in the list under Settings, Phones and computers, and ends when somebody removes it there. Whoever has it can change everything.
- Bodies and answers are JSON. A field that an address does not know is refused.

An error has a status of 400 or more and says what to do:

```json
{"error": "too_soon", "text": "Ask again in 42 seconds.", "retry_after": 42}
```

`error` is a word for programs, `text` is for people and can change. `retry_after` is there only if the same request can go well after so many seconds.

| Status | `error` | |
|---|---|---|
| 400 | `bad_request` | the body is no JSON, or has wrong fields |
| 401 | `no_access` | the cookie is missing, or the access was removed |
| 404 | `no_such_route` | there is no such address, or not with this method |
| 429 | `too_soon` | the panel has been changed too often, see below; or another code was asked for too soon |
| 503 | `no_panel`, `no_clock` | the panel is missing; the board does not know the time yet |
| 403, 413, 504 | | without JSON: a wrong `Host` or `Origin`, a body that is too large, no answer in time |

Errors that only one address has stand beside it.

**How often.** A refresh takes long and flashes, so all programs together have five at once, and one more comes back after each pause that the panel wants between two refreshes, mostly 3 minutes. After that the answer is `too_soon`, and nothing is done. What draws nothing does not count, such as what is refused or `unchanged`, and neither do buttons and the pages. So put several changes into one.

### Connect

**`POST /api/connect`** has the panel show a code of 8 digits. It needs no access.

```json
{}
```
```json
{"result": "asked", "seconds": 15}
```

The code is on the panel after about so many seconds, with what is left of a refresh that runs now. `{"result": "shown"}`: one that counts is there already. Errors: `too_soon` (429), `no_panel` (503).

**`POST /api/access`** gives the access for these digits. It needs none either. A space between the digits does no harm. `name` is that of the computer and may be left out.

```json
{"code": "4839 2071", "name": "mac-mini"}
```
```json
{"access": "5f0c…64 hex digits…", "name": "mac-mini (AI)"}
```

`name` in the answer is what stands in the list of phones and computers. A code counts once and for 10 minutes. Errors: `wrong_code` (401), which after five tries becomes `code_over` (401): ask for a new code then; `no_panel` (503). Fewer or more than 8 digits are a `wrong_code` too, but no try.

### Look

**`GET /api/status`** says what is on the panel and what there is to show.

```json
{
  "api": 1,
  "version": "0.3.0",
  "panel": {"name": "Inky Impression 7.3\"", "width": 800, "height": 480, "color": true, "refresh_seconds": 15},
  "on_panel": "weather",
  "drawing": false,
  "panel_failed": false,
  "plugins": [
    {
      "id": "weather", "plugin": "weather", "title": "Weather",
      "about": "The temperature now, when rain comes, the next days, the air and the wind.",
      "can_show": false, "why": "api.open-meteo.com does not answer.", "schedule": "always",
      "buttons": [{"id": "switch", "label": "Hours"}]
    },
    {
      "id": "note", "plugin": "note", "title": "Note", "about": "A few words for those at home. It appears as soon as you send it.",
      "can_show": true, "schedule": "out", "buttons": [{"id": "got-it", "label": "Got it"}],
      "note": {"text": "Back at six", "sent": "2027-01-01T16:02:11Z", "until": "2027-01-01T17:02:11Z"}
    },
    {
      "id": "tasks", "plugin": "tasks", "title": "Tasks", "about": "Things to do. Write them on the phone, tick them off with a button on the frame.",
      "can_show": true, "schedule": "hours", "buttons": [{"id": "done", "label": "Done"}],
      "tasks": [{"id": 1798819331000, "text": "Milk", "done": false}]
    }
  ],
  "problems": [
    {
      "title": "“Weather”: no answer from the source", "what": "api.open-meteo.com does not answer.",
      "meanwhile": "Until the data arrive, the plugin draws nothing and the schedule skips it. It keeps trying by itself.",
      "plugins": ["weather"]
    }
  ]
}
```

- `on_panel` is the `id` of a plugin, `home` for the picture with the sign-in code, `notice` for a message of Inkberry itself, or `null` before the first picture. While `drawing` is true it is already what comes.
- `drawing` is true from an accepted change until the panel has drawn it.
- `panel_failed`: the last refresh failed, or the panel is missing. What hangs there is an older picture, or a part of one. `problems` says more.
- `refresh_seconds` is how long the panel takes for something that somebody has chosen. Other refreshes can take longer. `width` and `height` are those of the picture, as it hangs now.
- `plugins` are those in the list, in its order. The same plugin can be there more than once, so `id` names one of them and `plugin` its kind.
- `schedule` is `always`, `hours` (at certain times), `rest` (not today) or `out` (taken out). One that is out can be shown all the same. `why` is there only if `can_show` is false.
- The label of a button that leads on to another view names that view.
- `note` and `tasks` are there only for plugins into which people write. `note` is `null` if nothing is written. It takes the place of everything else up to `until`, or waits for its turn if that is `null`.
- A problem can have `details`, for the author of the plugin.

**`GET /api/picture`** gives the picture on the panel, a PNG file. Errors, all 409:

| `error` | |
|---|---|
| `code_on_panel` | the sign-in code is on the panel, or still was when the last refresh failed. It is never given away |
| `busy` | another picture is on its way; try again after `retry_after` |
| `no_picture` | nothing has been drawn since the start, or the panel is missing |

### Show

**`POST /api/command`** does what the buttons do. The body has exactly one of these:

| Body | |
|---|---|
| `{"show": "weather"}` | shows the plugin with this `id`, also one that is out or outside its hours |
| `{"next": true}` | goes to the next plugin, but never to the picture with the sign-in code |
| `{"back": true}` | goes back to the schedule |
| `{"refresh": true}` | gets new data for what is there and draws it again |
| `{"press": "switch"}` | presses a button of the plugin that is on the panel, by the `id` of the button |

```json
{"show": "weather"}
```
```json
{"result": "drawing", "id": "weather", "seconds": 15, "stays_minutes": 10}
```

There is one answer, as soon as it is known what the panel does:

- `drawing`: the picture is made, and is on the panel after about `seconds`. If the refresh fails after all, `panel_failed` in the status says so.
- `unchanged`: the panel shows exactly this already.
- `pending`, with the status 202 and nothing else: after 30 seconds its data are still on their way. It may come later; the status tells.

`id` is what comes, as `on_panel` in the status. `stays_minutes` is there only if it stays because somebody has chosen it: so many minutes, or `null` if it stays until another choice. Then the schedule goes on.

A command never takes the place of a press or of another command. Errors, 409 if nothing else is said:

| `error` | |
|---|---|
| `busy` | the panel gets another picture, or somebody holds a button; try again after `retry_after` |
| `nothing_to_show` | the plugin has nothing to show, or the button nothing to do |
| `needs_setup` | the plugin needs a place, a calendar or photos first; `text` says what gives it one |
| `failed` | the plugin cannot be drawn; `problems` in the status say why |
| `replaced` | something else came first, such as a press on the frame, or the plugin left the list. Look at the status before trying again: a button that was pressed may have done its work |
| `no_such_plugin`, `no_such_button` (404) | there is none with this `id`, or the button belongs to a plugin that is not on the panel |

### Change

Each of these addresses changes only what the body names, and everything else stays. All of a body is one change, and the board checks it as it checks the pages. The answer comes when the new picture is made, and has one of these as `result`:

- `drawing`: saved, and the panel shows the change after about `seconds`.
- `saved`: saved, and the panel does not draw now. It shows something else, or exactly this already.
- `pending`, with the status 202: taken, but after 30 seconds there is no picture yet, because its data are on their way or the panel was busy. The status tells.

Errors that all of them have:

| Status | `error` | |
|---|---|---|
| 404 | `no_such_plugin` | none in the list has this `id`, or it is of another kind |
| 409 | `changed` | somebody else has changed this at the same moment; look again, then send it once more |
| 409 | `several` | more than one is meant; the answer says which there are |
| 422 | `wrong` | a value is not possible. `field` names it, `reason` is a word such as `unknown`, `too_long` or `out_of_range` |
| 500 | `not_saved` | the board cannot write, so nothing is changed |
| 503 | `no_clock` | the board does not know the time yet |

```json
{"error": "wrong", "text": "`settings.maker`: This is not possible here. Choose something else. GET /api/setup says what there is.", "field": "settings.maker", "reason": "unknown"}
```

#### Notes and tasks

**`POST /api/note`** writes a note. It takes the place of the one that is there, whoever has written it. `"text": null` takes the note away. `id` is needed only if several plugins take notes; without it `several` names them.

```json
{"text": "Back at six"}
```
```json
{"result": "drawing", "seconds": 19, "id": "note", "minutes": 60, "replaced": "Gone shopping"}
```

`minutes`: for so long it stays before everything else. It is missing if the plugin is set to wait for its turn. `replaced` is the text of the old note, if there was one.

**`POST /api/tasks`** changes the list of tasks. Every field may be left out. The numbers are the `id` of tasks in the status.

```json
{
  "add": ["Milk", "Bread"],
  "done": [1798819331000],
  "open": [1798819331001],
  "change": {"1798819331002": "Oat milk"},
  "delete": [1798819331003],
  "order": [1798819331002]
}
```
```json
{"result": "saved", "id": "tasks"}
```

`open` puts back what was done. `order` names those that come first; the others follow as they are. `id` as for a note. Error: `no_such_task` (404); then nothing of it is done.

#### What can be set

**`GET /api/setup`** says what is set and what is possible.

```json
{
  "schedule": {"order": ["weather", "house"], "change_every_minutes": 0, "by_hand_minutes": 10},
  "panel": {
    "language": "en", "languages": [{"id": "en", "label": "English"}],
    "units": "metric", "clock": "24",
    "place": {"name": "Berlin", "latitude": 52.52, "longitude": 13.41, "time_zone": "Europe/Berlin"},
    "rotation": 0, "fast": true, "light": true,
    "margins": {"top": 0, "right": 0, "bottom": 0, "left": 0},
    "buttons": {"B": "offer", "C": "offer", "D": "refresh"}, "labels": true
  },
  "plugins": [
    {
      "id": "house", "plugin": "house", "title": "House", "name": null,
      "hours": {"from": "06:00", "to": "10:00", "days": ["sat", "sun"]}, "out": false, "rest": false,
      "look": "board", "looks": [{"id": "board", "label": "Departure board"}, {"id": "colour", "label": "Colour fields"}],
      "view": "rooms", "views": [{"id": "rooms", "label": "Rooms"}, {"id": "garden", "label": "Garden"}],
      "place": null, "units": null,
      "settings": [
        {"key": "maker", "type": "choice", "label": "Maker", "value": "near", "options": [{"id": "near", "label": "Close by"}, {"id": "far", "label": "Far away"}]},
        {"key": "address", "type": "address", "label": "Address of the device", "value": "https://192.168.1.20:8006", "optional": false, "needs": {"key": "maker", "values": ["near"]}},
        {"key": "token", "type": "secret", "label": "Token", "is_set": true, "optional": false, "help": {"cost": "Free", "link": "https://far.example/keys", "steps": ["Sign in"]}}
      ],
      "certificate": {"site": "192.168.1.20:8006", "fingerprint": "AB:AB:…"}
    }
  ]
}
```

- What a panel or a plugin does not have is missing, such as `light`, `looks` or `units`.
- `hours` is `null` for a plugin that comes whenever nothing else is scheduled. `name`, `place` and `units` are `null` if the plugin has none of its own and takes that of its kind or of the panel.
- The `type` of a setting is `bool`, `text`, `date` (`"2027-06-19"`, or `""`), `choice` (the `id` of an option), `calendar` (a list with the names of calendars; `[]` is all of them; one name can also be sent as a text), `address` or `secret`.
- `needs`: the setting counts only while the one with this `key` has one of these `values`.
- **Keys never come back.** Of a `secret` there is only `is_set`, and of a calendar only its name.
- `certificate` is there if the device of the plugin shows one that nobody has agreed to. See `trust` below.

**`POST /api/schedule`** changes the order and the times. All three may be left out.

```json
{"order": ["house"], "change_every_minutes": 30, "by_hand_minutes": 10}
```
```json
{"result": "saved"}
```

`order` names those that come first. `change_every_minutes` is how often plugins without hours take turns; 0 is never. `by_hand_minutes` is how long something stays that somebody has chosen.

#### Plugins in the list

**`POST /api/plugins/{id}`** changes one.

```json
{
  "name": "Attic",
  "hours": {"from": "06:00", "to": "10:00", "days": ["mon", "tue"]},
  "out": false,
  "rest": false,
  "look": "colour",
  "view": "garden",
  "place": "Lisbon",
  "units": "imperial",
  "settings": {"maker": "near", "address": "192.168.1.21:8006"},
  "secrets": {"token": "the key"}
}
```
```json
{"result": "drawing", "seconds": 19, "id": "house", "forgotten": ["spare"]}
```

- `null` takes away what is set in `name`, `hours`, `place`, `units` and each of the `secrets`.
- Of `hours` one part is enough. The same time as `from` and `to` is the whole day, and it is that if the plugin had no hours before: `{"days": ["sat", "sun"]}` is all of the weekend.
- `out` takes the plugin out of the schedule and keeps its hours. `rest` does so until midnight.
- `place` is an object as in the setup, or a name to look for. If several places have this name, `several` (409) has them as `places`, each with `detail` and the `place` to send. `failed` (409): the search does not answer.
- **`forgotten` names keys that are gone**, because the address beside them leads somewhere else now. Send them again in `secrets`, if they are meant for the new address. Sent together with the address they stay.
- `"trust": {"site": "…", "fingerprint": "…"}` agrees to the certificate of a device at home. Send the `certificate` of the setup, after the person has compared it.
- In the `field` of an error `look` is called `theme`, a key `secret.token`, and a setting `settings.maker`.

**`POST /api/plugins`** adds one to the list. `plugin` is its kind, and has to be on the board. All fields of a change can be there too, except `rest` and `trust`. The `id` in the answer is that of the new one.

```json
{"plugin": "weather", "place": {"name": "Lisbon", "latitude": 38.72, "longitude": -9.13, "time_zone": "Europe/Lisbon"}}
```
```json
{"result": "saved", "id": "weather-2"}
```

**`POST /api/plugins/{id}/delete`** takes one out of the list, with its settings, hours and keys. The kind stays on the board. The body is `{}` or empty.

```json
{}
```
```json
{"result": "saved", "id": "weather-2"}
```

#### The panel

**`POST /api/panel`** changes what belongs to all plugins. Every field may be left out, and they are those of `panel` in the setup.

```json
{
  "language": "en", "units": "metric", "clock": "24",
  "place": "Lisbon",
  "rotation": 90, "fast": true, "light": false,
  "margins": {"left": 3},
  "buttons": {"C": "refresh", "D": "screen.weather"}, "labels": true
}
```
```json
{"result": "drawing", "seconds": 19}
```

- `place` as for a plugin, but an object can also have the `region`, which is the country, such as `PT`. It says on which day a week begins, and plugins get it.
- `rotation` is how far the panel hangs turned clockwise: 0, 90, 180 or 270.
- `margins` is what a mat covers, in millimetres. One side is enough.
- `buttons` has what each does: `offer` (what the plugin on the panel offers), `refresh`, `nothing`, `action.1` (the first button of the plugin, and so on) or `screen.weather` (shows the plugin with this `id`). The first button of the panel belongs to Inkberry.
- What the setup does not show, such as `light`, this panel does not have: then it is `wrong`.

#### Calendars

**`GET /api/calendars`** names those that are connected.

```json
{
  "calendars": [
    {
      "name": "Club", "kind": "link", "source": "club.example", "opened": "2027-01-01T07:00:00Z",
      "shown_by": ["calendar", "today"],
      "events": [{"day": "Today", "time": "17:00", "title": "Training"}]
    },
    {
      "name": "School holidays", "kind": "holidays", "source": "Germany", "opened": null,
      "shown_by": ["calendar"], "events": [], "problem": "openholidaysapi.org does not answer.",
      "holidays": {"country": "DE", "region": "DE-BY", "school": true}
    }
  ]
}
```

- `kind` is `link`, `account` (with a name and a password), `file` or `holidays`, and `source` says for people where it comes from. **The link, the name for the sign-in and the password never come back.**
- `opened` is when it opened last, and `problem`, which is there only if it does not open now, says why.
- `events` are the next five.

**`POST /api/calendars`** opens the link of a calendar and connects it. This takes up to 20 seconds.

```json
{"link": "https://club.example/feeds/club.ics", "name": "Club", "shown_by": ["today"]}
```
```json
{"result": "saved", "name": "Club", "events": [{"day": "Today", "time": "17:00", "title": "Training"}]}
```

- Without `name` it gets that of the calendar itself. `name` in the answer is how plugins call it.
- `shown_by` has the `id` of each plugin that shall show it. Without it, all do that choose their calendars, and with `[]` none of them.
- `events` are the next five, for a look whether it is the right one. `until` is the last day of one that lasts for several.
- `text` is there if no events are coming, or if no plugin in the list shows calendars.
- With `replaces` in place of `name` and `shown_by`, the calendar with this name gets the new link, whatever it was before. Its name stays, and so do the plugins that show it.
- If nothing can be read, the answer is `wrong` with the `field` `link`. `reason` is a word such as `page` or `forbidden`, and `text` says where to find the right link. The link itself is never repeated.

Instead of `link` it takes `holidays`:

```json
{"holidays": {"country": "DE", "region": "DE-BY", "school": true}, "name": "School holidays"}
```

- `country` has two letters. For another one the answer is `wrong` with all of them as `countries`, each with `id` and `label`. `region` is the `id` of one, or `null` for what the whole country has. If its regions can have days of their own and none is named, the answer is `several` (409) with all of them as `regions`, each with `id` and `label`.
- `school`: also the holidays of schools. Where these differ by region, they need one. Without `school` there are only public holidays.
- With `replaces`, what is not named of them stays, as long as the country does.
- `failed` (409): the service for holidays does not answer.

**`POST /api/calendars/file`** connects the calendar in an `.ics` file. The body is a form with the file as `calendar`, as `curl -F calendar=@club.ics` sends it. `name`, `shown_by`, once for each plugin, and `replaces` stand in the address: `/api/calendars/file?name=Club&shown_by=today`. An empty `shown_by=` is none. The answer is that of a link. A file that is no calendar is `wrong` with the `field` `file`. Another error is `card_full` (507).

**`POST /api/calendars/account`** is for calendars with a name and a password, such as those of iCloud, Nextcloud and everything else with CalDAV. It works in steps, and the body has exactly one of these:

| Body | |
|---|---|
| `{"sign_in": {…}}` | looks which calendars there are, and saves nothing |
| `{"trust": {"tried": "…", "fingerprint": "AB:CD:…"}}` | agrees to the certificate of a device at home, and looks then |
| `{"choose": {"tried": "…", "calendars": [0, 2], "shown_by": ["today"]}}` | connects these |

```json
{"sign_in": {"address": "https://cloud.example", "user": "mila", "password": "the password"}}
```
```json
{
  "result": "found", "tried": "5f0c…",
  "calendars": [
    {"id": 0, "name": "Family", "connected_as": null, "chosen": false},
    {"id": 1, "name": "Work", "connected_as": "Office", "chosen": true}
  ],
  "gone": [], "text": "Nothing is saved yet. …"
}
```

- iCloud is `https://caldav.icloud.com`, with a password for apps from account.apple.com.
- For one that is connected already, `{"sign_in": {"calendar": "Office", "password": "the new one"}}` is enough: `address`, `user` and `password` are those that are saved, if they are missing. The saved password goes only to its old address. Then `choose` saves the new one.
- `tried` is the number of the sign-in. It counts for 10 minutes, once, and only for the computer that has sent it. After a `choose` that was refused it can be sent again.
- **`choose` connects those that it names and disconnects all others of the account.** Without `calendars` it takes those that are `chosen`: what is connected now, or the only one. `gone` are connected ones that the server does not have any more. `shown_by` is for new ones, as with a link.
- The answer of `choose` has the names as `connected` and `disconnected`.
- A wrong name or password is `wrong` with the `field` `password`, and everything else that goes wrong at the address has the `field` `address`. Another error is `nothing_found` (404): no sign-in with this `tried` waits.

If a device at home shows a certificate that nobody has agreed to, it gets neither the name nor the password, and the answer is 409:

```json
{"error": "unknown_certificate", "text": "…", "tried": "5f0c…", "certificate": {"site": "192.168.1.20:5006", "fingerprint": "AB:CD:…"}}
```

Send `trust` only after a person has compared the fingerprint with that on the device. If the password was wrong, `sign_in` with the right one: for 10 minutes the same certificate is not asked about again.

**`POST /api/calendars/change`** does one of these with a connected one:

| Body | |
|---|---|
| `{"rename": {"name": "Club", "to": "Chess"}}` | gives it another name, also in the settings of plugins |
| `{"check": "Club"}` | opens it now, at most once a minute |
| `{"disconnect": "Club"}` | takes it away. Ask the person first |

```json
{"result": "saved", "name": "Chess"}
```

After `check` the `result` is `opens`, or the error is `failed` (409) and says why not. If it opens, its events come anew, so it counts as a refresh. Nobody has this name: `no_such_calendar` (404).

#### Photos

**`GET /api/photos/{id}`** names the photos of the plugin with this `id`, the newest first.

```json
{
  "id": "photos", "most": 50, "due": "1767000000.png",
  "photos": [
    {"name": "1767000001.png", "added": "2025-12-29T09:20:01Z", "width": 1200, "height": 800, "fit": "auto"},
    {"name": "1767000000.png", "added": "2025-12-29T09:20:00Z", "width": 900, "height": 1200, "fit": "hand", "x": 0.5, "y": 0.25, "size": 1.2}
  ]
}
```

`due` is the one whose turn it is, and `most` how many a plugin can have. `fit` is how a photo lies on the panel:

| `fit` | |
|---|---|
| `auto` | fills the panel if little is cut off, otherwise `whole` |
| `whole` | all of it, with white paper on two sides |
| `fill` | fills the panel, and what does not fit is cut off |
| `hand` | `x` and `y` from 0 to 1 are the point of the photo in the middle of the panel. With a `size` of 1 it fills the panel, a larger one comes closer, and a smaller one shows more. It is never smaller than `whole`, and comes only as close as the dots of the photo allow |

**`GET /api/photos/{id}/{name}`** gives a PNG file: the photo as the panel shows it. With `?fit=hand&x=0.5&y=0.25&size=1.2` it is as it would be, and nothing is changed.

**`POST /api/photos/{id}/{name}`** changes one. The body is the new `fit`, with `x`, `y` and `size` only for `hand`, or `{"delete": true}`. Ask the person before you delete one.

```json
{"fit": "hand", "x": 0.5, "y": 0.25, "size": 1.2}
```
```json
{"result": "drawing", "seconds": 19, "id": "photos", "name": "1767000000.png"}
```

What is missing of `x`, `y` and `size` stays as it is. After `hand` the answer has the `size` that is drawn, which can be less or more than what you have sent. Errors: `no_such_photo` (404), and `failed` (409) if the picture cannot be drawn.

**`POST /api/photos/{id}`** adds a photo to the plugin with this `id`. The body is the picture, a JPEG or a PNG with at most 6 MB and 2 million pixels, as `curl --data-binary @photo.jpg` sends it.

```json
{"result": "saved", "id": "photos", "name": "1767000000.png"}
```

Only the first photo of a plugin can be `drawing`, if nothing else has anything to show, and only then it counts as a refresh. Errors: `too_large` (413), `not_a_picture` (415), `damaged` (422), `too_many` (409), `card_full` (507), `busy` (409).

### Install

The kinds of plugins: those that come with Inkberry, and those by other people from the store, a link or a file. After a new one is installed, add it to the list with `POST /api/plugins`.

**`GET /api/catalog`** gives everything that the board has or the store offers.

```json
{
  "store": "here",
  "plugins": [
    {
      "id": "rates", "title": "Rates", "about": "What your money costs in other currencies.",
      "category": "finance", "author": "Mila Brandt", "version": "1.2.0",
      "built_in": false, "installed": true, "key": null,
      "may": [{"title": "Asks api.frankfurter.dev", "note": null}],
      "update": {"version": "1.3.0"}
    }
  ]
}
```

- `store`: `here`, `loading`, `silent` (the internet does not answer), `newer` (the list needs a newer Inkberry) or `none` (this Inkberry was built without one).
- `category` is `calendar`, `weather`, `news`, `work`, `finance`, `travel`, `sport`, `entertainment`, `photos`, `home` or `other`.
- `key`: whether a person has to get a key or a password somewhere, `needed` or `optional`.
- `update` is there only if there is a newer version; its `version` is `null` if the plugin does not number them.
- `withdrawn`: why the makers of Inkberry advise against it.
- `problem`: why the board cannot use a plugin that is installed. Most other fields are missing then.

The board asks for the list and for new versions about once a day, and this address waits for it. **`POST /api/catalog`** with `{}` asks now, at most once a minute, and answers the same.

**`POST /api/install`** works in two steps. The first reads a plugin and installs nothing. The body has exactly one of these:

| Body | |
|---|---|
| `{"id": "rates"}` | one from the store |
| `{"link": "https://github.com/mila-example/inkberry-rates"}` | the page of a plugin on GitHub, GitLab or Codeberg |
| `{"update": "rates"}` | what the place of an installed plugin has now |

```json
{
  "result": "read",
  "plugins": [
    {
      "id": "rates", "title": "Rates", "about": "What your money costs in other currencies.",
      "category": "finance", "author": "Mila Brandt", "version": "1.3.0", "key": null,
      "from": "github.com/mila-example/inkberry-rates", "sha256": "9f2c…", "looked_through": false,
      "may": [{"title": "Asks api.frankfurter.dev", "note": "This happens every 6 hours. The site sees the internet address of your home and what you enter under “One unit of” and “Costs in, with commas”."}],
      "closed": "Everything else is closed to it: your calendars, your photos, your place, devices in your home and every other site.",
      "allow": [], "installed": true, "same": false,
      "change": "Version 1.3.0 of 14 December 2026. You have 1.2.0."
    }
  ]
}
```

- `may` and `closed` are what the page shows before "Install". Tell the person, above all if `looked_through` is false: then the makers of Inkberry have not seen the plugin.
- **`allow`** has a sentence for each device at home that the plugin may ask. Some devices do something as soon as they are asked, so a person has to know the device before you go on.
- `installed`: a version of it is on the board. `same`: exactly this one, and nothing is left to do. Otherwise `change` says what is different, and `new` has those lines of `may` that the installed version does not have.
- Several plugins can be behind one link. One that cannot be installed has `reason` and `text` like an error below, and no `sha256`.

The second step installs one of them, and agrees to all that it may do and to everything in `allow`:

```json
{"agree": "9f2c…"}
```
```json
{"result": "installed", "id": "rates"}
```

An update keeps the settings, name and hours of the plugin.

**`POST /api/install/file`** is the first step for a ZIP file. The body is a form with the file as `archive`, as `curl -F archive=@rates.zip` sends it.

`pending`, with the status 202: the plugin has not arrived after 30 seconds. **`GET /api/install`** waits again and gives the answer of the first step. What was read is kept for 10 minutes, and only the last one.

**`POST /api/uninstall`** deletes a plugin by somebody else from the board, with all its copies in the list, their settings, photos and keys.

```json
{"id": "rates"}
```
```json
{"result": "uninstalled", "id": "rates"}
```

Updating or deleting a plugin that is in the list counts as one refresh, whether the panel draws or not. Errors:

| Status | `error` | |
|---|---|---|
| 404 | `no_such_plugin` | the store has none with this `id`, or none by somebody else is installed |
| 404 | `nothing_read` | nothing with this `sha256` has been read, or too long ago |
| 409 | `busy` | the board reads another plugin; try again after `retry_after` |
| 409 | `no_updates` | it came as a file, by hand or from a link to one version, so nobody knows where a new one is |
| 422 | `not_installed` | `reason` is a word, such as `address`, `mistake`, `withdrawn`, `network` or `card`. A mistake in a plugin has `details` for its author, and perhaps `author_page` |

### The board

**`GET /api/system`** says which version runs and what the board is at.

```json
{"version": "0.3.0", "newest": "0.4.0", "possible": true, "doing": null, "failed": null}
```

- `newest` is `null` if nobody has said it. The board asks at most once a day.
- `possible` is false if Inkberry was not set up by its installer. Then nothing of the following works.
- `doing` is `update`, `restart` or `off` while that goes on. `failed` says what has become of the last one if it did not work, such as an update that was taken back.

**`POST /api/system`** does one of these. Ask the person first.

| Body | |
|---|---|
| `{"do": "update"}` | fetches the newest version and restarts Inkberry, in about five minutes. If it does not keep running, the version before comes back |
| `{"do": "restart"}` | restarts the board, in about two minutes |
| `{"do": "off"}` | switches the board off. **Nobody can switch it on again from here:** somebody has to pull out its plug and put it in again |

```json
{"result": "doing", "version": "0.4.0"}
```

`version` is there only for an update. While the board restarts, nothing answers; look at the version afterwards. Errors, 409 if nothing else is said:

| `error` | |
|---|---|
| `no_system` | this Inkberry was not set up by its installer |
| `no_update` | no newer version is known |
| `no_panel` (503) | an update has to wait until the panel works again |
| `too_early` | the board has only just started; it goes off or restarts five minutes after its start |
| `busy` | the board is at something else |
| `failed` | it did not work; `text` says what a person can do |
