# Reference

Everything that a plugin can say and use. For a start, [write your first plugin](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/first-plugin.md) instead.

This page describes format 1, `api = 1`. What comes later does not break a plugin that follows it, and [Not there yet](#not-there-yet) lists what is missing.

- [The files](#the-files)
- [The manifest](#the-manifest)
- [Its page on the phone](#its-page-on-the-phone)
- [Data](#data)
- [The page](#the-page)
- [Texts in several languages](#texts-in-several-languages)
- [The settings of the panel](#the-settings-of-the-panel)
- [Themes and sizes](#themes-and-sizes)
- [What the drawing engine can do](#what-the-drawing-engine-can-do)
- [Scripts](#scripts)
- [Scripts that ask](#scripts-that-ask)
- [Not there yet](#not-there-yet)

## The files

| File | What it is |
|---|---|
| `plugin.toml` | the manifest, required |
| `template.html` | the page, required |
| `samples/*.json` | recorded data to draw from, at least one for `check` and `render` |
| `locales/en.json`, `locales/ru.json`, … | texts, one file for each language; English is the one that the others fall back to |
| `themes/colour.html`, `themes/calendar.html`, `themes/board.html` | take the place of `template.html` in one theme |
| `summary.txt` | one or two lines for Home, the overview, see [themes.md](themes.md#a-line-on-home). `dev` notices a change of it only when you save another file too |
| `main.js` or `main.py` | a script that calculates or remembers, if the manifest names it as `script` |
| `load.js` or `load.py` | a script that asks a web service, if a source names it as `load` |

Other files are not read, apart from the pictures that a sample names, and the page cannot show a picture that lies in the folder. A file that is a link to another one is refused.

| At most | |
|---|---|
| one plugin | 100 files, 1 MB together |
| one text file | 256 KB |
| `plugin.toml` | 32 KB, 50 settings, 100 options for each |
| the texts of one language | 64 KB |
| `summary.txt` | 4 KB |

## The manifest

An unknown key is a mistake, and the message names the line.

```toml
id = "example"          # like the folder
api = 1                 # the number of this format; 0 in older plugins means the same
name = "t:name"         # `t:` looks the text up in locales/; without it, the text itself
about = "t:about"       # one sentence: what it shows
another = "t:another"   # the name that is proposed for a second one
category = "news"       # what it is about, see below
version = "1.0.0"       # three numbers; others are offered only a higher one
author = "Mila Brandt"  # one line, shown up to 40 letters
licence = "MIT"         # the short name from spdx.org, at most 40 letters
homepage = "https://example.com/rates"  # only if it has a better page than its repository
inkberry = "0.2.0"      # the oldest Inkberry that can use it; needed only with keys that came later
looks = ["calendar", "board"]   # the themes that it is made for
update = "1h"           # how often the page is drawn again
uses = ["weather"]      # shared data: "weather", "air", "calendars", "place", "photos"
labels = false          # no line with the names of the buttons, for a page that is one picture
views = ["days", "hours"]
later = { view = "hours", from = "18:00" }   # from then until midnight, this view comes first
script = "main.js"      # leave it out if there is no script
sites = ["api.example.com"]  # whom the scripts of the sources may ask; only with `load`

[credit]                # whom the licence of the data wants to be named
name = "Example"
url = "https://example.com/"
licence = "CC BY 4.0"   # this line and the next only for a licence with a name
licence_url = "https://creativecommons.org/licenses/by/4.0/"
```

`id`, `api`, `name` and `update` are required. All lines without a table, such as `looks`, stand above the first `[…]`. A time is a whole number with `m`, `h` or `d`, from `1m` to `7d`.

`update` counts from midnight: a page with `6h` changes at 0, 6, 12 and 18 o'clock. New data waits for the next such moment, except the first time and after "Refresh". So `update` need not be shorter than the `every` of your sources. A new day always draws the page again, so more than `1d` changes nothing.

- **`category`:** one of these words, so that people find the plugin in the list: `calendar`, `weather`, `news`, `work`, `finance`, `travel`, `sport`, `entertainment`, `photos`, `home` for a smart home, and `other`. Without the line it is `other`. The pages show the word in the language of the phone.
- **`version`, `author`, `licence`, `homepage`, `inkberry`** are for a plugin that you [give to others](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/share.md#make-it-ready-for-others).
- **`inkberry`:** `sites`, `load` and the settings `secret` and `address` need `"0.2.0"`; `prefill`, `help`, a setting that `needs` another one and the shared data `air` need `"0.2.1"`. `inkberry check --publish` says so if you forget it.
- **`sites`:** at most 20 hosts, without `https://` and without a path. `*.example.com` stands for every host below `example.com`, but not for `example.com` itself. Another port than 443 stands behind the host: `api.example.com:8443`. A device at home cannot stand here, see [Scripts that ask](#scripts-that-ask).
- **`looks`:** the user can choose only among these, and a new plugin starts with `calendar` if it is there, otherwise with the first. Name all three, `["calendar", "colour", "board"]`, if the page is made of the shared [parts](#themes-and-sizes). Without the line it is always drawn in `calendar`, and an empty list says that this is meant so.
- **`later`:** `setting = "evening"` in it makes it count only while the box `evening`, a setting of the type `bool`, is ticked.

### Settings

What the user can choose. The page sees each as `settings.<key>`.

```toml
[[settings]]
key = "large"
label = "t:label.large"   # without it, the key
type = "bool"             # true or false
default = false

[[settings]]
key = "city"
type = "text"
default = "Berlin"

[[settings]]
key = "town"
type = "text"
default = ""
prefill = "place"         # proposes the town of the panel; only with an empty default

[[settings]]
key = "color"
type = "choice"           # one of the options
options = ["red", "blue"] # their names are the texts `color.red` and `color.blue`
default = "red"
needs = "color"           # hidden on a panel in black and white
pictures = true           # shows each option as a picture of the page

[[settings]]
key = "day"
type = "date"             # a day like "2027-06-19", or "" for none
default = ""

[[settings]]
key = "calendar"
type = "calendar"         # some of the user's calendars, see Data
default = []              # always empty, which means all; needs uses = ["calendars"]

[[settings]]
key = "token"
type = "secret"           # a key, a token or a password; no default
optional = true           # only if the plugin has something to show without it
help = { cost = "t:help.cost", link = "https://example.com/keys", steps = ["t:help.step1", "t:help.step2"] }

[[settings]]
key = "feed"
type = "address"          # a whole address that the user types; no default, may be optional too
needs = { large = [true] }  # shown only while the box `large` is ticked
```

`default` is required except for a `secret` and an `address`, and is never translated. There is no type for numbers: offer a choice, or take a text and turn it into a number in the page with `settings.count|int`, which stops the page if someone types a word. A value that does not fit its type is replaced by the default. A date has a calendar on the phone; the page counts to it with `settings.day|days_until`.

**A `secret`** goes only to the service. It stands in the address of a source, `https://api.example.com/latest?key={{token}}`, but never in its host, or a script [that asks](#scripts-that-ask) gets it. The page, `run`, `summary.txt` and the pages on the phone do not have it: the phone shows only whether there is one, and the user can replace or remove it. It has 1 to 2000 letters on one line. If the user changes the scheme, host or port of an address that they have typed for the plugin, its secrets are removed and have to be entered again: they belong to the old site.

**An `address`** is only for a script that asks. The user can type `https://` or, for a device at home, `http://`; without either, a device at home gets `http://` and everything else `https://`. It has at most 1000 visible letters of ASCII and no name or password in front of the host. Everybody who is signed in can read it, so what is secret in it is not hidden. The page sees it as `settings.feed`.

**`prefill = "place"`** is for a script that needs a town, because it [does not get the place](#scripts-that-ask) of the panel. The page on which a plugin is added then proposes the town in the field, where the user sees it and can change it, and the script gets what stands there. The preview on that page already asks with the proposal. The text is `Portland, US (45.52, -122.68)`: the name, the country in two letters if it is known, and the coordinates, rounded to about a kilometre. Many towns share a name, often within one region too, so take the coordinates and do not look up the name. What the user types instead can be anything, such as `Portland, Maine`. A plugin that is already on the panel keeps its town when the panel moves. What the plugin may do then includes "Knows your place", which the user reads before installing it.

As long as a text with `prefill` is empty, or a secret or an address that is not `optional`, the plugin is left out, and its page leads the user to that setting. An optional one is then an empty text.

**`needs`** hides a setting that does not count, so that nobody has to ask what to enter there. `needs = { service = ["openai", "gemini"] }` names one setting of the same plugin, a `choice` or a `bool`, and the values with which this one is shown; for a box `[true]` or `[false]`. The setting that is named has no `needs` itself, and several can need the same one. The phone follows the choice at once.

- What is hidden keeps its value, and the page and the scripts still get it: look at the choice first. Only saved secrets go, also the hidden ones, when the user changes the host of an address; the form says so there.
- Such a setting cannot stand in the `url` of a source, which is asked whatever is chosen. Take a script with [`load`](#scripts-that-ask) for that.
- A hidden secret, address or text with `prefill` is never missing. One that is shown is, unless it is `optional`. So if only some services want a key, give the key `needs` and leave out `optional`.
- If each service has a key of its own, give each a setting of its own. Otherwise the key for one is sent to the other after a change.
- What the plugin may do counts all settings, also the hidden ones.

`needs = "color"` stands for a panel with colours. A secret, an address and a text with `prefill` cannot have it.

**`help`** tells how to get a key. Only a `secret` and an `address` can have it, it stands above the field, and it is hidden with it. Each of its three keys can be left out:

- `cost`: one line that says what the key costs, and whether the plugin works without it, such as "Free, but it does not work without a key."
- `link`: the page on which the key is made, `https://` only and without settings. The phone makes a button of it that names the site, and opens it in a new tab.
- `steps`: up to 4 short steps, without numbers of their own. They are folded away until the user wants them.

The texts are plain text like a label, `t:` and a key from `locales/` or the text itself, with up to 160 letters each. No HTML, and no links in them. Once there is a key, all of the help is folded away. Take the steps from the pages of the service itself, and leave them out if you could not check them.

### Sources

What Inkberry fetches for the plugin. The page sees each as `data.<name>`.

```toml
[[sources]]
name = "rates"            # not weather, air, calendars, photos or place
url = "https://api.example.com/latest?in={{city}}"
format = "json"           # or "text", or "calendar" for an iCal file
every = "6h"

[[sources]]
name = "news"
load = "load.js"          # a script that asks, in the place of url and format
every = "1h"
```

Take a `url` if one plain GET brings the data, and `load` for everything else. [Data](#data) has the rules for the first, [Scripts that ask](#scripts-that-ask) those for the second, and [Ask a web service](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md) examples. [Which language](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md#which-language) to take for a script stands there too. A plugin can have both kinds.

### Actions

What a button does while the page is on the panel, the most important first. A plugin never names a button, because panels have different ones. Many have none at all, so the page has to make sense without its actions.

```toml
[[action]]
id = "switch"
label = "t:views"
does = "switch-view"      # shows the next of `views`
repeat = true

[[action]]
id = "refresh"
label = "t:refresh"
does = "refresh"          # fetches the sources now
repeat = true
```

- `repeat` is required. It says whether a press may be kept while the panel is drawing: `true` for looking around, `false` for what changes something. A press of the second kind is refused then, and the light blinks twice.
- `next-page` and `previous-page` turn the pages of a long list, see [The page](#the-page). While there is only one page, a press of them is refused.
- `clear` removes the text that somebody has sent, see [What people write](#what-people-write).
- An action without `does` is for the script.
- The label `t:views` of `switch-view` is looked up as `views.<name>` of the view that comes **next**, so the button says where it leads.

| Buttons on the panel | First | Between | Last |
|---|---|---|---|
| 5 | next plugin, held: Home | actions 1, 2, 3 | a plugin that the user chose |
| 4 | the same | actions 1, 2 | the same |
| 3 | the same | action 1 | the same |
| 2 | the same | | action 1 |
| 1 | next plugin, held: action 1 | | |
| 0 | | | |

Put what matters into the first action, and let the page make sense without any. After 10 minutes, unless the user has set another time, the panel goes back to its list, and the page to its first view.

### What people write

One `[[input]]` in `plugin.toml` gives the plugin a field on its page on the phone. What is written there lies in `state` under the key of the input, and a plugin without anything in it is left out of the schedule.

```toml
[[input]]
key = "message"
type = "text"            # or "list"
label = "t:message"
takes_over = "at_once"   # only for a text: the key of a setting of the type bool

[[action]]
id = "got-it"
label = "t:got_it"
does = "clear"           # removes the text
repeat = false
```

| Type | In the template |
|---|---|
| `text` | `state.message.text`, at most 160 characters, with its lines as written, and `state.message.sent` |
| `list` | `state.tasks`, in order, each with `id`, `text` of at most 80 characters and `done`, a time or `none`. At most 50 are open, and the last 20 that are done are kept |

While the setting that `takes_over` names is on, a new text has the panel at once, for an hour or until the button for `clear` is pressed.

A script gets the same `state` and gives back what is kept. It never meets an unfinished change from the phone: that waits until the script has ended and is then applied to its result. Do not count on the place of a line, only on its `id`. `items` says what each button is about; a press brings that `id` back as `event.item`, even if the list has changed since the picture was drawn. [Tasks](../../plugins/tasks/main.js) is the example, with comments.

### Photos

With `uses = ["photos"]` the page of a plugin takes photos from the phone, and the program chooses the one that is due. Without one the plugin is left out of the schedule.

```toml
uses = ["photos"]
labels = false                                     # no line with the names of the buttons
photos = { every = "every", profile = "profile" }  # the keys of two settings, each may be left out
```

The setting `every` is a choice out of `never`, `1h`, `3h` and `1d`. The actions `next-page` and `previous-page` go through the photos.

The setting `profile` says how all photos of the plugin look on a panel with colours. It is a choice out of these; without it they are `smooth`:

| Profile | What one sees |
|---|---|
| `smooth` | light, strong colours, little grain |
| `grainy` | the same colours, with white dots in deep black |
| `pale` | the lightest, with paler colours; bright areas become white |
| `natural` | the closest to the photo, and the darkest |

Give the setting `pictures = true`, so that its page shows the person's own photo in each, and `needs = "color"`: a black and white panel has one way for all.

On the pages, in `dev` and in what `render` writes, photos and pictures from the network have the colours of the panel's inks. Everything else has the pure colours in `dev` and `render`.

`data.photos` is the photo that is due: `name`, `number` of `count`, `width` and `height` in pixels, `fit`, and `frame`. The page shows it with `<img src="photo">`, and nothing else on the page is dithered.

`frame` is where the photo lies on the panel, in pixels, as it was chosen on the phone: `left`, `top`, `width` and `height`. A photo that fills the panel is mostly larger than it, so `left` or `top` can be below 0:

```html
{% set frame = data.photos.frame %}
<img src="photo" style="position: absolute; left: {{ frame.left }}px; top: {{ frame.top }}px; width: {{ frame.width }}px; height: {{ frame.height }}px">
```

A plugin that shows the photo in a part of its page uses `fit` instead: `fill`, `whole`, or `{"hand": {"x": 0.5, "y": 0.4, "size": 1.2}}`, the point of the photo in the middle and the size relative to one that fills. On a page with a photo, `check` does not report an empty box or the photo when it reaches over the edge, only text.

A sample names a picture beside it: `"photo": "wide.png"`.

## Its page on the phone

You write no page for the phone. Inkberry makes one from the manifest, the same for every author, and asks there for the name and the hours too. [The rules for it](../pages.md) are the program's business, not yours.

| In the manifest | On the page |
|---|---|
| `name`, `about` | how it is offered under "You can add", with a picture of its first sample |
| `another` | the name that is proposed for a second one. Without it: the name with a number |
| `author` | "by Mila Brandt" under the name |
| `looks`, two or more | "How it looks", with a picture for each |
| `views`, two or more | "What to show first". The names are the texts `first.<name>`, or `views.<name>` if there are none |
| a setting | a field, a date, a box, a choice in words or, with `pictures`, in pictures. `label` stands above it |
| a setting of the type `secret` | a field that never shows what is in it, and a way to remove it |
| a setting of the type `calendar` | the user's calendars, and the way to connect one |
| `[[input]]` | a field for a text, or a list to write, order and tick off |
| `uses` with `"photos"` | the photos, and the way to add some |
| `uses` with `"weather"` or `"place"` | a place of its own for this copy |
| `uses` with `"weather"` | units of its own too: °C and km/h, or °F and mph |
| `[credit]` | a line at the foot. Shared weather names its source there by itself |

A name is cut after 40 letters and `about` after 160.

**Everybody can add your plugin more than once,** with other settings, another name and other hours. Each copy has data and a state of its own.

**Problems.** If something fails, a mark appears on the picture of the plugin. Behind it stands in the user's language what has happened, what the panel shows meanwhile and what to do, and for you, in English, the message of the program. The same stands under **Settings, Problems**. The program finds and explains it all, and you write nothing for it:

| What happens | What the panel does |
|---|---|
| the page or the script fails, takes too long or needs too much memory | keeps the old picture, tries again, and after three failures in a row skips the plugin for half an hour |
| a source does not answer, refuses, or sends something else | keeps the last good data. Before the first answer it skips the plugin |
| a setting that stands in an address is empty, or a text with `prefill`, or a secret or an address that is not `optional` | skips the plugin and leads the user to that setting |
| no calendar is connected, or no place is chosen. For a plugin that uses both, one is enough | leaves the plugin out of the day. Its page says so and shows your sample |
| the folder of the plugin has a mistake | leaves the plugin out |

## Data

**Sources**

- A plugin has at most eight sources. What follows is for those with a `url`.
- The address begins with `https://`. `http://` is only for devices in the home network: a private address such as `192.168.1.20`, a name without a dot, or one that ends in `.local`, `.lan`, `.home`, `.home.arpa` or `.internal`. The computer on which Inkberry runs is refused, and so is an `https://` site whose name leads to a device at home, unless a person has entered this host.
- An address has at most 300 letters, all of them visible ones of ASCII: people see it as you have written it. Write others with `%`, like `%C3%A9` for é.
- `{{key}}` in an address stands for a setting, and `{{panel.language}}` and `{{panel.units}}` for [those of the panel](#the-settings-of-the-panel). After the host, signs like `,` or a space are escaped for you. A setting of the type `calendar` cannot stand in an address.
- A host is written out, or it is one setting as a whole, with or without a port: `http://{{host}}/status`, `http://{{host}}:8080/status`. This setting is a `text` with an empty `default` and without `needs`, because only the person at home may name a device. Put an example into its label.
- Inkberry sends a plain GET, without headers or a body of yours. A service that wants more, such as its key in a header, needs a [script that asks](#scripts-that-ask).
- The answer is at most 1 MiB, comes within 20 seconds and says a type that fits: JSON or `text/plain` for `json`, text or JSON for `text`. The answers to all sources of a plugin have at most 30,000 values together. An object counts as ten, and a text once more for every 64 letters. A redirect may only lead to a site that is also the site of one of your sources, and never from `https` to `http`.
- Before the first answer the page is not drawn. If the first fetch fails, the plugin is skipped until one succeeds. Later the last good data stays, and a line at the bottom says from when it is once it is older than two intervals.
- A plugin that was added twice has data of its own each time, because the settings can differ.

- With `format = "calendar"`, the page sees a list of events, sorted and without those that are over, in the form that is described [below](#calendars).

**Shared data** is the same for all plugins and needs no source. Ask for it with `uses`.

`data.weather`, metric, whatever the provider:

| Field | Holds |
|---|---|
| `place`, `credit` | names; the page must show `credit`, for example "Weather data by Open-Meteo.com" |
| `now` | the conditions now |
| `hours` | the same for up to 48 hours, the first is the current one |
| `days` | up to 7 days, the first is today |

Conditions always have `time`, `code`, `is_day` and `temperature`. They can have `feels_like`, `humidity`, `wind_kmh`, `gusts_kmh`, `wind_from`, `pressure_hpa` at sea level, `dew_point`, `visibility_km`, `rain_chance` and `rain_mm`, but the hours mostly have only the wind, the pressure and the rain. A day always has `date`, `code`, `high` and `low`, and can have `rain_chance`, `rain_mm`, `uv` for the highest UV index, `sunrise` and `sunset`. What is missing is `none`. `code` is a WMO weather code: [themes.md](themes.md#the-sky-in-words) lists the filters for it.

`uses = ["weather", "air"]` adds `data.air` for the same place. It comes only with `weather`, from a request of its own every three hours:

| Field | Holds |
|---|---|
| `credit` | names; the page must show it where it shows the air |
| `levels` | how many levels the index has |
| `hours` | up to 72 hours, the first is the current one: `time`, `index`, `level` from 1 for the best air, `word`, and in µg/m³ `pm2_5`, `pm10`, `ozone` and `nitrogen_dioxide` |
| `days` | up to 3 days, the first is today: `date` and `pollen`, the worst first, each with `kind`, `grains` in a cubic metre and `word` |

The index is the European one in Europe, with the words `good`, `fair`, `moderate`, `poor`, `very_poor` and `extremely_poor`, and elsewhere that of the USA: `good`, `moderate`, `sensitive`, `unhealthy`, `very_unhealthy` and `hazardous`. Pollen is `low`, `moderate` or `high`, and its kinds are `alder`, `birch`, `grass`, `mugwort`, `olive` and `ragweed`. An empty list means that there is none, and `none` that nobody knows, as everywhere outside Europe. If only the air is missing, the page is drawn all the same, without `data.air`.

`data.place` has `name`, `latitude`, `longitude` and `time_zone`. It cannot be used in the address of a source, and a script that asks does not get it: let the user confirm a town with [`prefill`](#settings), as in [this example](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md#several-requests-in-a-row).

### Calendars

`uses = ["calendars"]` gives the events of the calendars that the user has connected once for all plugins. You never see their links. `data.calendars` has

| Field | Holds |
|---|---|
| `names` | all calendars |
| `missing` | those without current data; name them on the page |
| `events` | what is not over yet, for up to 100 days ahead, at most 1000 events, sorted |

An event has `calendar`, `title` (empty if it has none), `location` (or `none`), `first` and `last`, the days that it touches, like `2026-12-30`, and `start` and `end`, times with a zone, or `none` if it lasts all day. Repeated events stand there once for each time.

Always go through the filter `only`, which picks the calendars that the user has chosen and leaves out what stands in several of them:

```jinja
{% set calendars = data.calendars|only(settings.calendar) %}
{% set events = calendars.events %}
{% if events %}
  <div class="headline">{{ events[0]|event_day }}, {{ events[0]|event_time }}: {{ events[0].title or t("busy") }}</div>
{% endif %}
```

[themes.md](themes.md#events-in-words) has more on `event_day` and `event_time`, and [the plugin Calendar](../../plugins/calendar/) uses all of it. The `dev` page has the calendars of your samples; for real ones make a list with `[[calendars]]`, as [the one that comes with Inkberry](../../crates/inkberry/starter/list.toml) explains.

### Samples

Samples have the same shape as the real data:

| Key | |
|---|---|
| `now` | the time at which the page is drawn, with its zone: `"2026-12-30T09:15:00Z"` |
| `time_zone` | like `"Europe/Berlin"` |
| `data` | an entry for each source and for shared data; `{}` if there is none |
| `settings` | optional; the others have their defaults |
| `state` | optional: what a script has kept, or what somebody has written |
| `photo` | optional, with `uses = ["photos"]`: the name of a picture in the same folder |
| `words` | optional: texts of `data` and `state` in other languages, like `{ "ru": { "Dentist": "Стоматолог" } }` |

With `load`, a picture in `data` is the name of a JPEG or PNG in the same folder: `"picture:sunset.jpg"`.

To record one, let [`inkberry load`](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md#try-it) write it with `--sample day`, or set **Data** to **Live** on the `dev` page and copy what stands under **Data**. Make several: an ordinary one, the longest texts, an empty list, missing values. Take out what is private, because samples are published with the plugin.

Users see them too: under "You can add", and on the page of the plugin as long as it has no data, for example before a calendar is connected. The picture of each choice is then made from the sample whose settings are most like it. So give each option that changes the page much a sample with data that suit it.

## The page

`template.html` is HTML with CSS and SVG, filled in by [MiniJinja](https://docs.rs/minijinja/), which works like Jinja2. The page sees:

| Name | |
|---|---|
| `data`, `settings`, `state` | see above; `state` is what a script keeps and what people write |
| `title` | what the user calls this plugin, like "Shopping" for a second list; otherwise its name |
| `result` | what the script gives as `view` |
| `view` | the name of the active view |
| `now` | the time as text; format it with `time` or `date` |
| `panel` | `width` and `height` in pixels without the line of button labels, `color`: true or false, and [the settings of the panel](#the-settings-of-the-panel) |
| `theme` | `"colour"`, `"calendar"` or `"board"` |
| `t("key")` | a text |

Besides `t` there are three functions of Inkberry:

| Function | Gives |
|---|---|
| `day(1)` | tomorrow as `2026-12-31`, `day(0)` is today. Such dates can be compared: `event.first <= day(1)` |
| `month(0)` | this month: `first`, its first day, and `weeks`, lists of seven dates. [themes.md](themes.md#days-and-months) has an example |
| `paged(list, 8)` | one page of a long list: `rows`, `page`, `pages`. The actions `next-page` and `previous-page` turn it. Only once in a template |

**A page that holds only white space means that there is nothing to show.** The plugin is then skipped. Do this for an empty list instead of drawing "No data".

These filters write values in the language of the page, and in the time zone and units that the user has chosen, at home or for this copy. A missing value becomes "–".

| Filter | For example |
|---|---|
| `now\|time` | 10:15, or 10:15 AM for a user of 12 hours, and 6 PM for a full hour |
| `now\|date("full")` | Wednesday 30 December; also `"long"`, `"short"`, `"day_month"`, `"month_year"`, `"long_year"`, `"weekday"`, `"weekday_long"`, `"day"`, `"month"`, `"iso"` |
| `"2027-06-19"\|days_until` | 171, the days from today; 0 is today, below 0 is over, and `none` stands for a missing or empty date |
| `1.0674\|number(2)` | 1.07, or 1,07 in Russian |
| `7.4\|degrees` | 7°, from Celsius; 45° for a user of °F |
| `19\|speed` | 19 km/h, from km/h; 12 mph for a user of °F. `speed("ms")` always writes 5 m/s, and `"kmh"` and `"mph"` the two others |
| `259\|compass` | W, from degrees |
| `["A", "B"]\|listed` | A, B |
| `"diş"\|upper` | DİŞ in Turkish, DIŞ elsewhere; also `lower` and `capitalize` |

Choose the style of a date for what it says and leave its parts together: Chinese and German order them in another way. `date("day")` and `date("month")` are for a page that sets the parts in different sizes.

`time` wants a text with a zone, like `2026-12-30T09:15:00Z` or `…+01:00`; `date` also takes `2026-12-30`. Many services leave the zone out. If their time is UTC, add it: `(value ~ "Z")|time`. If it is already the local time, cut it out: `value[11:16]`, which always has 24 hours. A number in quotation marks has to become one first: `value|float|number(2)`. Only a script can read seconds since 1970, or add days to a date other than today.

What is different from Jinja2 in Python:

- Values have no methods. Write `text|split(",")`, not `text.split(",")`, and `map|items`, not `map.items()`.
- There is no `break`, `striptags`, `truncate`, `tojson` or `urlencode`.
- `data.a.b` is a mistake if there is no `data.a`; `data.a` alone is only empty. Write `{% if data.a %}` first.
- A page may do a limited amount of work. A loop over some thousand entries is fine, a loop within such a loop is not. `summary.txt` may do a twenty-fifth of it.

Values are escaped, so a `<` in a title stays a `<`. Leave out `|safe` for anything that comes from the network.

## Texts in several languages

Put no words into the page. `locales/en.json` holds them, and other languages have the same keys in files of their own, called by their code: `de.json`, `pt-BR.json`, `zh-Hans.json`.

The user chooses one language for the whole panel. A plugin needs to know neither which one that is nor which ones Inkberry speaks: it brings the languages that it has, and each text comes from the first of these that has it:

1. the language of the panel,
2. the same language of another country: `pt.json` for `pt-BR`,
3. English,
4. the others in the order of their codes.

So a plugin that is half translated has no holes, and one without English still says something. Dates, weekdays and numbers follow the language in which the plugin really appears, which is the first of this list that has a file. A plugin without any texts writes them in the language of the panel. The page on the phone takes names, choices and explanations of the plugin by the same rule.

```json
{
  "name": "Birthdays",
  "greeting": "{{name}} is {{age}} today",
  "left_one": "{{count}} day left",
  "left_other": "{{count}} days left",
  "views": { "week": "This week", "year": "All year" }
}
```

```jinja
{{ t("greeting", name="Ada", age=36) }}
{{ t("left", count=3) }}
{{ t("views.week") }}
```

`count` chooses the plural form. English has `_one` and `_other`. Russian also needs `_few` and `_many`: 1 день, 2 дня, 5 дней. [translating.md](../translating.md#plural-forms) lists the forms of each language. `count` must be a whole number.

Build no sentences from pieces: other languages have another order. Leave room, because the same text is often a third longer in another language. Chinese writes no spaces, and has no capital, slanted or spaced letters.

## The settings of the panel

The user says once where the panel hangs and how it counts. Templates, `summary.txt` and scripts read it in `panel`, scripts as `ctx.panel`:

| | |
|---|---|
| `panel.language` | the language of the panel, such as `"en"`, `"pt-BR"` or `"zh-Hans"` |
| `panel.page_language` | the language in which this plugin appears |
| `panel.units` | `"metric"` or `"imperial"` |
| `panel.clock` | 12 or 24, the hours of the clock that the user has chosen |
| `panel.place` | `name`, `latitude`, `longitude`, `time_zone`; only with `"place"` or `"weather"` in `uses`, and empty as long as nobody has chosen a place |
| `panel.region` | the country as `"DE"`, if it is known |
| `panel.time_zone` | such as `"Europe/Berlin"` |
| `panel.first_weekday` | 1 for Monday to 7 for Sunday, by the region |
| `panel.width`, `panel.height`, `panel.color` | the page, as above, without the edge that a mat covers; `summary.txt` has no page and does not see them |

If a copy of the plugin has a place or units of its own, `panel` has those. Nothing else is handed out: no links of calendars, and nothing of other plugins.

You rarely need this, because the filters follow it by themselves. It is for a service that has texts or units of its own. An address may contain `{{panel.language}}` and `{{panel.units}}`; the data are then fetched again when the user chooses others. `panel.clock` is only for the page: it cannot stand in an address, and a script that asks does not know it. The place goes to nobody but the weather service.

### Follow what the user has chosen

Make no setting for what the panel already knows. The user has chosen it once, and your plugin follows by itself:

| For | Write | Not |
|---|---|---|
| a time | `event.time\|time` | `event.time[11:16]`, a pattern of your own, or "AM" in a text |
| a temperature, a wind | `7\|degrees`, `19\|speed`, from °C and km/h | a setting for the units |
| a date, a number | `\|date("long")`, `\|number(1)` | the order of day and month in the page |
| a week | `month(0)`, or `panel.first_weekday` | Monday as the first day |
| a text or a unit that the service writes itself | `{{panel.language}}`, `{{panel.units}}` in the address, or `ctx.panel` in a script that asks | a setting for the language |

**What the filters do not cover,** such as a distance, asks `panel.units`. Keep the words in `locales/`:

```jinja
{% if panel.units == "imperial" %}{{ t("miles", value=(km * 0.621)|number(1)) }}{% else %}{{ t("km", value=km|number(1)) }}{% endif %}
```

**A choice that goes beyond the panel** starts with what the panel has, so that nobody has to set it. Weather does this for the wind, because many want m/s with °C:

```toml
[[settings]]
key = "wind"
label = "t:wind_in"
type = "choice"
options = ["units", "kmh", "mph", "ms"]   # `units`: as the panel has it
default = "units"
```

```jinja
{{ data.weather.now.wind_kmh|speed(settings.wind) }}
```

`speed` knows the word `units`. For a choice of another kind, take an option like `panel` as the default and ask for it: `{% set units = panel.units if settings.units == "panel" else settings.units %}`.

**A local time without a zone,** like `2026-12-30T18:30`, can follow the clock too, if it is meant in the time zone of the user: a script makes `new Date(text).toISOString()` of it, and the page writes that with `time`.

**Look at it with the other choices.** `check` and `render` always draw with 24 hours, °C and km/h. Put these lines at the top of a [list](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/share.md#several-plugins-on-your-computer) and run `inkberry dev list.toml`:

```toml
twelve_hours = true
imperial = true

[[screens]]
id = "mine"
plugin = "mine"       # its folder lies beside the list
```

A time is then up to twice as long, "10:45 PM" instead of "22:45", and longer still in Spanish. Give it `white-space: nowrap; text-fit: shrink`, and no width that only five signs fit into.

## Themes and sizes

The user chooses between three looks, as far as `looks` in the manifest names them:

| Theme | Look | Font |
|---|---|---|
| `calendar` | white paper with a coloured header and ruled lines | Bitter |
| `colour` | the page is a field of colour, the `sheet` on it is white | Rubik |
| `board` | black like a departure board, narrow tall letters | Sofia Sans Extra Condensed |

Build the page from the shared **parts**, such as `header`, `number`, `headline`, `facts`, `row`, `tile` and `chart`, and it is right in all of them. [themes.md](themes.md) lists every part, colour and icon. A page without `{% include "parts.css" %}` works too and looks the same in all themes.

**Three steps, from little work to much:**

1. One `template.html` from parts. This is enough for most plugins.
2. A small difference inside it:

   ```jinja
   {% if theme == "board" %}.number { font-size: 18rem; }{% endif %}
   ```

3. A layout of its own: copy `template.html` to `themes/board.html` and change it there. The other themes keep `template.html`. Take this for a page that is seen all day; you then have more pages to keep right.

**Every page has to work at 800×480 and 480×800**, in colour and in black and white; `check` also draws 1600×1200. The line at the bottom with the labels of the buttons takes a sixteenth of the shorter side.

- Measure in `rem`. One rem is 10 px on the two small sizes and grows with the panel.
- A page can have any size between these. Whoever frames the panel with a mat sets how much it covers, and the page gets what is left: `panel.width`, `panel.height`, `rem` and `vh` already count that way. Never write the size of a panel into the page.
- `panel.height >= panel.width` tells a template that it stands upright, and counts a square panel as upright too. In CSS it is `@media (max-aspect-ratio: 1/1)`.
- Let rows share the height, `.row { flex: 1; max-height: 9rem; }`, and choose how many you show: `items[:9 if panel.height >= panel.width else 7]`.
- A row cuts a long text in its `span` and ends it with "…". For several lines use `display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-height: 1.3; overflow: hidden`; without the `line-height` the lower part of g and y is cut off.
- For a long word or an address, `overflow-wrap: anywhere`. For one line that has to fit, `white-space: nowrap; text-fit: shrink`.
- `panel.color` is false on a panel in black and white. The colours of the parts follow by themselves.

## What the drawing engine can do

There is no browser. [Takumi](https://github.com/kane50613/takumi) lays the page out and draws it once.

| Works | Does not |
|---|---|
| flexbox, grid, floats, tables, lists, absolute positions | `columns`, `writing-mode` |
| variables, `calc()`, `clamp()`, `min()`, `@media`, nesting, `:has()`, `:nth-child()`, `::before` | `:hover` and all else that needs a visitor |
| borders, rounded corners, linear, repeating and conic gradients, `transform`, `clip-path` | animations and transitions: a page is one still picture |
| SVG inside the page, with `var()`, patterns, gradients, `<use>` and `<text>` | HTML inside SVG with `foreignObject` |
| PNG, JPEG and SVG written into the page as `data:` addresses, and [what a script has fetched](#pictures) | the address of a picture in the network, or a file from the folder |
| Inter and the fonts of the three themes, for Latin, Cyrillic and Greek; a font for simplified Chinese | other fonts, `@font-face`, emoji, Japanese, Korean, Arabic, Hebrew |
| | `<script>`, stylesheets by `<link>`, frames, automatic hyphens |

- `check` names CSS that is ignored, fonts, pictures and characters that are missing. It cannot name an embedded picture that is damaged, or a `foreignObject`: they are simply not there.
- A sign that no font has, such as an emoji, is left out; a word becomes "…". So a title from the network never shows empty boxes. Written as an escape like `&#128512;` it stops the picture.
- For symbols, use the icons of [themes.md](themes.md#parts) or draw an SVG.
- One picture has 5 seconds and 32 MiB, with the page and the data. Keep embedded pictures small.

**Colours.** The panel has black `#000`, white `#fff`, yellow `#ff0`, red `#f00`, blue `#00f` and green `#0f0`, or only black and white. Every other colour becomes a pattern of dots, also grey, orange and the CSS word `green`. The edges of letters stay sharp.

## Scripts

Most plugins need none. This is the script that draws; one that [asks a web service](#scripts-that-ask) is a thing of its own. Take a script to calculate with more than the days until a date, to sort or join data in a way that the template cannot, or to remember something. This one remembers when each plant got water.

**`plants/plugin.toml`**

```toml
id = "plants"
api = 1
name = "t:name"
about = "t:about"
looks = ["calendar", "colour", "board"]
script = "main.js"
update = "1d"

[[settings]]
key = "plants"
label = "t:label.plants"
type = "text"
default = "Monstera, Cactus, Basil"

[[action]]
id = "done"
label = "t:done"
repeat = false
```

**`plants/main.js`**

```js
const DAY = 24 * 60 * 60 * 1000;
const midnight = (time) => new Date(time).setHours(0, 0, 0, 0);

export function run(event, ctx) {
  const watered = ctx.state.watered ?? {};
  if (event.type === "action" && event.id === "done" && event.item) {
    watered[event.item] = ctx.now;
  }
  const names = ctx.settings.plants.split(",").map((name) => name.trim()).filter(Boolean);
  const plants = names.map((name) => ({
    name,
    days: watered[name] ? Math.round((midnight(ctx.now) - midnight(watered[name])) / DAY) : null,
  }));
  plants.sort((a, b) => (b.days ?? 1e6) - (a.days ?? 1e6)); // the one that waits longest first
  return {
    view: { plants },
    state: { watered },
    items: { done: plants[0]?.name ?? null },
  };
}
```

**`plants/template.html`**

```html
{%- macro ago(days) -%}
{%- if days is none %}{{ t("never") }}{% elif days == 0 %}{{ t("today") }}{% else %}{{ t("days", count=days) }}{% endif -%}
{%- endmacro -%}
{%- set plants = result.plants -%}
{%- if plants -%}
<!doctype html>
<html>
<head>
<style>
{% include "parts.css" %}
.row { flex: 1; max-height: 9rem; }
</style>
</head>
<body>
<header class="header"><b>{{ t("name") }}</b><span>{{ now|date("short") }}</span></header>
<div class="headline">{{ plants[0].name }}: {{ ago(plants[0].days) }}</div>
<section class="sheet">
  {%- for plant in plants[1:6] %}
  <div class="row"><span>{{ plant.name }}</span><em>{{ ago(plant.days) }}</em></div>
  {%- endfor %}
</section>
</body>
</html>
{%- endif -%}
```

**`plants/locales/en.json`**

```json
{
  "name": "Plants",
  "about": "Which plant has waited longest for water.",
  "label": { "plants": "Plants, with commas" },
  "done": "Watered",
  "never": "not watered yet",
  "today": "today",
  "days_one": "{{count}} day ago",
  "days_other": "{{count}} days ago"
}
```

**`plants/samples/example.json`**

```json
{
  "now": "2026-12-29T07:15:00Z",
  "time_zone": "Europe/Berlin",
  "data": {},
  "settings": { "plants": "Monstera, Cactus, Basil" },
  "state": {
    "watered": { "Monstera": "2026-12-22T09:00:00Z", "Cactus": "2026-12-28T18:00:00Z" }
  }
}
```

The file is a module that exports `run(event, ctx)`. It runs once for each picture. After a press of an action without `does`, `event` names the action, and the picture shows the result.

| `event` | |
|---|---|
| `{ type: "draw" }` | the page is drawn |
| `{ type: "action", id, item }` | someone chose the action `id`; `item` is what `items` said for it when the picture on the panel was made |

`ctx` has `data`, `settings`, `state`, `now`, `view` and `panel` as in the page. Language, units and place are in [`panel`](#the-settings-of-the-panel).

It returns an object. All three parts are optional:

- `view`: the page sees it as `result`.
- `state`: what to keep for the next time. A plugin that was added twice has one each time. Without it, the old one stays.
- `items`: for each action, what it refers to in this picture. "Watered" then always means the plant that the user saw, even if the order has changed since.

**Limits**

- `script = "main.py"` takes one in Python, with `def run(event, ctx)`, where both are dicts and it returns a dict. What Python has is said [below](#in-python), but without `fetch`, and nobody sees what `print` writes.
- Otherwise plain JavaScript on [QuickJS-ng](https://github.com/quickjs-ng/quickjs). There is no `fetch`, `require`, `import`, `console`, `setTimeout`, `Intl`, `URL` and no file. `run` cannot be `async`. Data comes only from the sources in the manifest, and no secret is in `settings`.
- To look at a value while you work, put it into `state`, which the `dev` page shows, or `throw new Error(value)`.
- The clock stands still at `ctx.now`, in the time zone of the user. `Math.random()` gives the same numbers for the same time, so that a picture can be repeated.
- `toLocaleString()` always writes the American way. Give numbers and times to the page as they are and format them there.
- 16 MiB of memory of its own, and 5 seconds together with the drawing. `state` has at most 64 KB, and everything that `run` returns 256 KB.
- Change `state` only after an action. Every change is written to the memory card.
- If the script fails, the old picture and the old state stay, and the light blinks three times. After three failures in a row the plugin is skipped for half an hour.
- The program for the old Zero W has no scripts: such a plugin does not work there.

`check` runs the script only to draw. Press the actions on the `dev` page.

## Scripts that ask

A source with `load` has a script that gets its data from web services. The ending of its name tells the language, `.js` or `.py`. What follows is written for JavaScript and holds for both; [In Python](#in-python) says what is different. [Ask a web service](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md) has examples and says how to try them.

```toml
sites = ["api.example.com"]

[[sources]]
name = "news"
load = "load.js"
every = "1h"
```

```js
export async function load(ctx) {
  const answer = await fetch("https://api.example.com/latest", {
    headers: { authorization: `Bearer ${ctx.settings.token}` },
  });
  if (!answer.ok) throw new Error(`the service answered ${answer.status}`);
  return answer.json();
}
```

The file is a module that exports `load(ctx)`. What it returns is `data.news` in the page and in `run`: anything that JSON can hold. Return only what the page needs. If it throws, the last good data stay, and the program tries again, as with a `url`. Several sources can name the same file, and `ctx.source` says which one it is for. The same file can also be the `script`, with `run` beside `load`.

| `ctx` | |
|---|---|
| `source` | the name of the source |
| `now` | the time as text, as in the page |
| `settings` | the settings with their secrets and addresses, without those of the type `calendar` |
| `panel` | `width`, `height`, `color`, `language`, `units`, `region`, `time_zone` and `first_weekday`, as in [the settings of the panel](#the-settings-of-the-panel) |

It does not get what could tell a site more than the service needs: the place, unless the user leaves it in a setting with [`prefill`](#settings), calendars, photos, `state` and what people have written.

**How it runs.** No script waits for the network. As soon as it can go no further without an answer, it is ended, and the program sends its requests. Then the script runs again from the start, with all answers so far, until `load` returns. A request that has its answer is not sent again. So

- a script must ask the same each time. The clock stands still and `Math.random()` repeats itself, as in `run`, so this comes by itself,
- nothing can be kept between two runs, and `console.log` counts only from the last one,
- `Promise.all` for requests that do not depend on each other saves runs; Python has nothing like it, and runs once more for each request. They are still sent one after the other. If one gets no answer, the rest are sent only if the script goes on, as with `Promise.allSettled`.

### Requests

`fetch(url, { method, headers, body })` takes every method but `CONNECT` and `TRACE`. A `body` is a text, bytes or `URLSearchParams`; for JSON write `JSON.stringify(…)` and the header `content-type`. The program itself sets `Host`, `Content-Length`, `Connection`, `Keep-Alive`, `Transfer-Encoding`, `TE`, `Trailer`, `Upgrade`, `Expect`, `Accept-Encoding`, `Via` and all that begin with `Proxy-`, and refuses a request that has one of them.

| The answer has | |
|---|---|
| `ok`, `status` | a status such as 404 is an answer and no error: look at `ok` |
| `url` | the address after all redirects |
| `headers` | `get`, `has`, `forEach`, `entries` |
| `await text()`, `json()` | the text in UTF-8, or in Latin-1 if the answer says so |
| `await arrayBuffer()`, `bytes()` | what is not text |
| `await picture()` | a JPEG or PNG, see [Pictures](#pictures) |

If nobody answers, or the plugin may not ask this site, `fetch` throws an error, which the script can catch.

Beside `fetch` there are `Headers`, `URL`, `URLSearchParams`, `TextEncoder`, `TextDecoder`, `btoa`, `atob` and `console`, as far as a plugin needs them. There is no `import`, `require`, `setTimeout`, `Intl`, `crypto`, `DOMParser`, `FormData` or `AbortController`, and no cookies are kept.

### In Python

```python
def load(ctx):
    answer = fetch("https://api.example.com/search", json={"limit": 5}, headers={"x-key": ctx["settings"]["token"]})
    if not answer.ok:
        raise ValueError(f"the service answered {answer.status}")
    return answer.json()
```

`fetch(url, method=, headers=, params=, json=, data=)` waits by itself. `params` is a dict for the address. `json` is sent as JSON, a dict in `data` as a form, and a text or bytes in `data` as they are; with one of them it is a POST, unless `method` says otherwise. An answer has `status`, `ok`, `url`, `text`, `content` for the bytes, `headers`, which is read like a dict in any case of letters, and the functions `json()` and `picture()`. If nobody answers, `fetch` raises an `OSError`.

| | |
|---|---|
| the language | functions, classes, generators, `match`, f-strings, decorators, `with`, `try`, `@dataclass` |
| modules | among others `base64`, `collections`, `csv`, `datetime`, `decimal`, `functools`, `hashlib`, `hmac`, `html.parser`, `itertools`, `json`, `math`, `random`, `re`, `statistics`, `time`, and of `urllib` only `urllib.parse` |
| not there | `requests` and every other package, `abc`, `calendar`, `contextlib`, `email`, `enum`, `secrets`, `uuid`, `xml`, `zoneinfo`, `dataclasses.asdict`; files, processes and environment variables |
| not possible | `async def load`, exception classes of your own, and `fetch`, `.text` or `.json()` of an answer within a `key=` or a generator for `sum`, `any`, `join` and the like: put them into a list first |

- `datetime.now()` is the local time of the panel, without a zone. For the page write `datetime.now(timezone.utc).isoformat()`: its filters want a time with a zone, and a `datetime` itself cannot be returned.
- The interpreter is [Monty](https://github.com/pydantic/monty) and not the usual Python, and is still a beta. So try a script with `inkberry load`, not with `python`.
- Lines below `if __name__ == "__main__":` do not run here, so they can stay in the file.
- Return a long number that is a name, such as an id, as a text: from 2⁶⁴ on it loses its last digits.

### Whom it may ask

- The hosts of `sites`, only with `https`, and none at home.
- The host and port of each setting of the type `address`, with any path. It can be at home, and only there `http` is possible: another site is then asked with `https`, or refused if the address names a port. The board itself is refused.
- A device at home may have a certificate that it has made itself, if its address is a private one or a name for home, such as `nas` or `nas.local`. The user compares its fingerprint on the page of the plugin and trusts it there; until then your script does not go on, and the device gets nothing. `inkberry load` tells the fingerprint and takes it with `--trust 192.168.1.20:8006=AB:CD:…`. Say in the label that such an address begins with `https://`.
- A redirect leads only to the same ones. From an address that the user has typed, it also leads to the same host with or without `www.`, and from `http` to `https`. When the host or port changes, only `accept`, `accept-language`, `content-type` and `user-agent` of your headers go along, so a key does not. A body never goes along: a 307 or 308 to another host is refused then. After a 301, 302 or 303 a POST goes on as a GET without its body, as in a browser.

People see the whole list before they install the plugin, and that each site may learn all of the settings. So name the hosts one by one and avoid `*.` where you can.

### Pictures

```js
const file = await fetch(day.url);
return { title: day.title, picture: await file.picture() };
```

```html
<img src="{{ data.news.picture }}">
```

`picture()` gives a name, like `picture:0f3a…`. Put it into the data and into `<img src>`; the picture itself stays with the program. It is turned upright and made smaller, and drawn in the colours of the panel like a [photo](#photos), while text beside it and over it stays sharp. For a page that is one picture, give `body` the `height: 100vh` and `img` a `min-height: 0`.

- Only JPEG and PNG, whatever the type in the answer says. A picture has only `picture()`, not `text()` or `bytes()`.
- All pictures of a plugin have 2 million pixels together, in equal parts for each source with `load` and each of its pictures. Larger ones are made smaller. Two kinds cannot be, and are refused: a large PNG that is interlaced, and a progressive JPEG with more than about 6 megapixels, or 3 if it stores its colours in full (4:4:4). Take the smaller version if the service has several.
- Those that are not in what `load` returns are thrown away.

### Limits

| At most | |
|---|---|
| requests in one `load` | 20, 60 seconds together, 20 for each |
| an answer | 1 MiB, and 4 MiB for all together |
| a picture | 10 MiB, and 20 MiB for all together, also those that the page does not show |
| a request | 8 KB for the address, 16 KB for all headers, 64 KB for the body |
| what `load` returns | 1 MiB, and 30,000 values together with the other sources of the plugin |
| each run of the script | 5 seconds, 15 for all runs together, and 16 MiB of memory. Waiting for answers does not count |
| what it prints with `console.log` or `print` | 100 lines of 1000 letters; the rest is left out |

### Secrets

Some services repeat a key in their answer. So the program takes the secrets out of all that a source brings, of what a script prints and of its errors, and writes "…" in their place. In the data it finds them only whole, as they are or as they are written in an address, a form or JSON, also as a number; in messages also the beginning of one. Secrets with fewer than 6 letters are not searched for. So do not return or print a key, whole or in parts.

## Not there yet

- A date in the `url` of a source, for which a script is needed.
- Signing in to a service on its own page, as with OAuth. A plugin can only use a key that the user can copy.
- Links to other hosts and to private repositories. Such a plugin goes to the board as a file.
