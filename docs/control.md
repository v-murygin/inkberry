# Control the panel from a program

For people who write programs, such as a tool for an AI assistant or a script at home. It uses the same board and the same sign-in as the [pages on the phone](phone.md), with JSON in place of pages. This page has every address that there is.

## Rules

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

**How often.** A refresh takes long and flashes, so all programs together have five at once, and one more comes back after each pause that the panel wants between two refreshes, mostly 3 minutes. After that the answer is `too_soon`, and nothing is done. What is refused does not count, and neither do buttons and the pages. So put several changes into one.

## Connect

**`POST /api/connect`** has the panel show a code of 8 digits. It needs no access.

```json
{}
```
```json
{"result": "asked", "seconds": 15}
```

The code is on the panel after about so many seconds. `{"result": "shown"}`: one that counts is there already. Errors: `too_soon` (429), `no_panel` (503).

**`POST /api/access`** gives the access for these digits. It needs none either. A space between the digits does no harm. `name` is that of the computer and may be left out.

```json
{"code": "4839 2071", "name": "mac-mini"}
```
```json
{"access": "5f0c…64 hex digits…", "name": "mac-mini (AI)"}
```

`name` in the answer is what stands in the list of phones and computers. A code counts once and for 10 minutes. Errors: `wrong_code` (401), which after five tries becomes `code_over` (401): ask for a new code then; `no_panel` (503). Fewer or more than 8 digits are a `wrong_code` too, but no try.

## Look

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

## Show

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
| `needs_setup` | the plugin needs a place, a calendar or photos first |
| `failed` | the plugin cannot be drawn; `problems` in the status say why |
| `replaced` | something else came first, such as a press on the frame, or the plugin left the list. Look at the status before trying again: a button that was pressed may have done its work |
| `no_such_plugin`, `no_such_button` (404) | there is none with this `id`, or the button belongs to a plugin that is not on the panel |
