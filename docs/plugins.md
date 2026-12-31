# Write a plugin

A plugin is a folder. It says what data it needs and how its page looks; Inkberry fetches the data, draws the page and handles the buttons. Most plugins are HTML and CSS with a small manifest and no code. You need a Mac or Linux, but no Raspberry Pi and no panel.

This page describes format 1, `api = 1`. What comes later does not break a plugin that follows it, and [Not there yet](#not-there-yet) lists what is missing.

- [Your first plugin](#your-first-plugin)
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
- [Design for e-ink](#design-for-e-ink)
- [What check finds, and what it does not](#what-check-finds-and-what-it-does-not)
- [Put it on the board](#put-it-on-the-board)
- [Give it to others](#give-it-to-others)
- [Not there yet](#not-there-yet)

Two finished plugins to look at or to begin with are in [examples](../examples/): [countdown](../examples/countdown/) without data, and [launches](../examples/launches/) with a source and two views. If an AI assistant shall write the plugin, [plugins-for-assistants.md](plugins-for-assistants.md) says what it needs.

## Your first plugin

The download of a release is only for the boards, so build the program for your computer. You need [rustup](https://rustup.rs/) and a C compiler: `xcode-select --install` on a Mac, `sudo apt install build-essential` on Debian or Ubuntu. Then, which takes some minutes:

```sh
rustup toolchain install 1.101.0 --profile minimal
cargo +1.101.0 install --locked --git https://github.com/v-murygin/inkberry --tag v0.1.0 inkberry
```

From a copy of this repository, `cargo build -p inkberry` and `alias inkberry="$PWD/target/debug/inkberry"` do the same, the second in every terminal that you use for this. Windows has not been tried.

Go to a folder of your own, outside the repository, and make the plugin:

```sh
inkberry new rates
inkberry dev rates     # runs until you press Ctrl-C
```

`new` makes a folder with a small plugin that works. The name of the folder is the id of the plugin: 1 to 32 of `a-z`, `0-9`, `-` and `_`. `dev` prints an address, <http://localhost:8080> unless you add `--port 8090`. Open it in a browser. It shows a virtual panel, and a file that you save is drawn again within about a second. Mistakes stand above the picture.

Now turn it into a page with exchange rates. Replace these four files; until you have saved the last one, the page names mistakes.

**`rates/plugin.toml`** says what the plugin needs:

```toml
id = "rates"
api = 1
name = "t:name"
about = "t:about"
another = "t:another"
looks = ["calendar", "colour", "board"]
update = "6h"

[[settings]]
key = "base"
label = "t:label.base"
type = "choice"
options = ["eur", "usd", "gbp"]
default = "eur"

[[settings]]
key = "quotes"
label = "t:label.quotes"
type = "text"
default = "USD,GBP,JPY,CHF"

[[sources]]
name = "rates"
url = "https://api.frankfurter.dev/v2/rates?base={{base}}&quotes={{quotes}}"
format = "json"
every = "6h"

[credit]
name = "Frankfurter"
url = "https://frankfurter.dev/"
```

**`rates/samples/example.json`** is a recorded answer, so that you can work without the network and always see the same:

```json
{
  "now": "2026-12-30T09:15:00Z",
  "time_zone": "Europe/Berlin",
  "settings": { "base": "eur", "quotes": "USD,GBP,JPY,CHF" },
  "data": {
    "rates": [
      { "date": "2026-12-30", "base": "EUR", "quote": "CHF", "rate": 0.92415 },
      { "date": "2026-12-30", "base": "EUR", "quote": "GBP", "rate": 0.83534 },
      { "date": "2026-12-30", "base": "EUR", "quote": "JPY", "rate": 173.69 },
      { "date": "2026-12-30", "base": "EUR", "quote": "USD", "rate": 1.0674 }
    ]
  }
}
```

**`rates/locales/en.json`** holds every word that people read:

```json
{
  "name": "Rates",
  "about": "What your money costs in other currencies.",
  "another": "Other rates",
  "answer": "{{quote}} for 1 {{base}}",
  "label": { "base": "One unit of", "quotes": "Costs in, with commas" },
  "base": { "eur": "Euro", "usd": "US dollar", "gbp": "Pound sterling" }
}
```

**`rates/template.html`** is the page:

```html
{#- The first currency that the user named is the main fact, the others are rows. -#}
{%- set main = settings.quotes[:3]|upper -%}
{%- set rates = data.rates|default([]) -%}
{%- set first = rates|selectattr("quote", "eq", main)|first|default(rates|first) -%}
{%- if first -%}
<!doctype html>
<html>
<head>
<style>
{% include "parts.css" %}
.number { font-size: 12rem; }
.headline { margin-top: 2.8rem; } /* room for the comma, which hangs below the number */
.row { flex: 1; max-height: 9rem; }
</style>
</head>
<body>
<header class="header"><b>{{ t("name") }}</b><span>{{ first.date|date("short") }}</span></header>
<div class="number">{{ first.rate|number(2) }}</div>
<div class="headline">{{ t("answer", quote=first.quote, base=first.base) }}</div>
<section class="sheet">
  {%- for rate in (rates|rejectattr("quote", "eq", first.quote)|list)[:4] %}
  <div class="row"><b>{{ rate.quote }}</b><span></span><b>{{ rate.rate|number(3) }}</b></div>
  {%- endfor %}
</section>
</body>
</html>
{%- endif -%}
```

In the browser, try the switches: the three themes, 480×800, black and white, another language. Set **Data** to **Live** to fetch the real rates. The settings are those of the sample: change them there to try others.

Then let the program look for mistakes, in a second terminal or after Ctrl-C, and look at the pictures yourself:

```sh
inkberry check rates    # draws every picture and lists what is wrong
inkberry render rates   # writes the pictures to the folder pictures/
```

`check` ends with `rates: 18 pictures, no problems`: one sample in 3 themes, 3 sizes and 2 palettes. A plugin has as many for each of its languages and views.

At last, see it as its user does: on a panel, and with the page on the phone that Inkberry makes from the manifest. Stop `dev` first, because both use port 8080. The settings are kept in a new folder `home`:

```sh
mkdir -p home/plugins
cp -R rates home/plugins/
inkberry run home --virtual     # runs until you press Ctrl-C
```

1. Open the panel, <http://localhost:8081>. It draws in three seconds, with `--slow` as long as a real one, and then shows a code of eight digits.
2. Open the pages in another window, <http://127.0.0.1:8080>, type the code and answer the questions of the setup.
3. Under **Plugins, You can add** press "Add" beside Rates, choose how it looks, and press "Add" again.
4. "Show it for 10 minutes" brings it to the panel.

A change in `rates` does not come here by itself: copy the folder again and restart.

| Command | Options |
|---|---|
| `inkberry new <folder>` | |
| `inkberry dev <plugin or list.toml>` | `--port 8090` |
| `inkberry check <plugin>` | `--publish` to give it to others, `--json` for programs |
| `inkberry check <link>` | `--publish`; the same for a plugin on GitHub, GitLab or Codeberg |
| `inkberry render <plugin>` | `--theme board` for one theme, `--out folder` |
| `inkberry run <folder> --virtual` | `--port 9000`; the panel is one port higher. `--slow` for the time that a real panel takes |

`<plugin>` is the path of a folder, or the name of a built-in plugin such as `weather`. `check` ends with status 1 if it has found something.

## The files

| File | What it is |
|---|---|
| `plugin.toml` | the manifest, required |
| `template.html` | the page, required |
| `samples/*.json` | recorded data to draw from, at least one for `check` and `render` |
| `locales/en.json`, `locales/ru.json`, … | texts, one file for each language; English is the one that the others fall back to |
| `themes/colour.html`, `themes/calendar.html`, `themes/board.html` | take the place of `template.html` in one theme |
| `summary.txt` | one or two lines for Home, the overview, see [themes.md](themes.md#a-line-on-home). `dev` notices a change of it only when you save another file too |
| `main.js` | a script, if the manifest names it |

Other files are not read, and the page cannot show a picture that lies in the folder. A file that is a link to another one is refused.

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
inkberry = "0.1.0"      # the oldest Inkberry that can use it; needed only with keys that came later
looks = ["calendar", "board"]   # the themes that it is made for
update = "1h"           # how often the page is drawn again
uses = ["weather"]      # shared data: "weather", "calendars", "place", "photos"
labels = false          # no line with the names of the buttons, for a page that is one picture
views = ["days", "hours"]
later = { view = "hours", from = "18:00" }   # from then until midnight, this view comes first
script = "main.js"      # leave it out if there is no script

[credit]                # whom the licence of the data wants to be named
name = "Example"
url = "https://example.com/"
licence = "CC BY 4.0"   # this line and the next only for a licence with a name
licence_url = "https://creativecommons.org/licenses/by/4.0/"
```

`id`, `api`, `name` and `update` are required. All lines without a table, such as `looks`, stand above the first `[…]`. A time is a whole number with `m`, `h` or `d`, from `1m` to `7d`.

`update` counts from midnight: a page with `6h` changes at 0, 6, 12 and 18 o'clock. New data waits for the next such moment, except the first time and after "Refresh". So `update` need not be shorter than the `every` of your sources. A new day always draws the page again, so more than `1d` changes nothing.

- **`category`:** one of these words, so that people find the plugin in the list: `calendar`, `weather`, `news`, `work`, `finance`, `travel`, `sport`, `entertainment`, `photos`, `home` for a smart home, and `other`. Without the line it is `other`. The pages show the word in the language of the phone.
- **`version`, `author`, `licence`, `homepage`, `inkberry`** are for a plugin that you [give to others](#give-it-to-others).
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
```

`default` is required, and is never translated. There is no type for numbers: offer a choice, or take a text and turn it into a number in the page with `settings.count|int`, which stops the page if someone types a word. A value that does not fit its type is replaced by the default. A date has a calendar on the phone; the page counts to it with `settings.day|days_until`.

### Sources

What Inkberry fetches for the plugin. The page sees each as `data.<name>`.

```toml
[[sources]]
name = "rates"            # not weather, calendars, photos or place
url = "https://api.example.com/latest?in={{city}}"
format = "json"           # or "text", or "calendar" for an iCal file
every = "6h"
```

### Actions

What a button does while the page is on the panel, the most important first. A plugin never names a button, because panels have different ones.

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

A script gets the same `state` and gives back what is kept. It never meets an unfinished change from the phone: that waits until the script has ended and is then applied to its result. Do not count on the place of a line, only on its `id`. `items` says what each button is about; a press brings that `id` back as `event.item`, even if the list has changed since the picture was drawn. [Tasks](../plugins/tasks/main.js) is the example, with comments.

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

On the pages, in `dev` and in what `render` writes, photos have the colours of the panel's inks. Everything else has the pure colours in `dev` and `render`.

`data.photos` is the photo that is due: `name`, `number` of `count`, `width` and `height` in pixels, `fit`, and `frame`. The page shows it with `<img src="photo">`, and nothing else on the page is dithered.

`frame` is where the photo lies on the panel, in pixels, as it was chosen on the phone: `left`, `top`, `width` and `height`. A photo that fills the panel is mostly larger than it, so `left` or `top` can be below 0:

```html
{% set frame = data.photos.frame %}
<img src="photo" style="position: absolute; left: {{ frame.left }}px; top: {{ frame.top }}px; width: {{ frame.width }}px; height: {{ frame.height }}px">
```

A plugin that shows the photo in a part of its page uses `fit` instead: `fill`, `whole`, or `{"hand": {"x": 0.5, "y": 0.4, "size": 1.2}}`, the point of the photo in the middle and the size relative to one that fills. On a page with a photo, `check` does not report an empty box or the photo when it reaches over the edge, only text.

A sample names a picture beside it: `"photo": "wide.png"`.

## Its page on the phone

You write no page for the phone. Inkberry makes one from the manifest, the same for every author, and asks there for the name and the hours too. [The rules for it](pages.md) are the program's business, not yours.

| In the manifest | On the page |
|---|---|
| `name`, `about` | how it is offered under "You can add", with a picture of its first sample |
| `another` | the name that is proposed for a second one. Without it: the name with a number |
| `author` | "by Mila Brandt" under the name |
| `looks`, two or more | "How it looks", with a picture for each |
| `views`, two or more | "What to show first". The names are the texts `first.<name>`, or `views.<name>` if there are none |
| a setting | a field, a date, a box, a choice in words or, with `pictures`, in pictures. `label` stands above it |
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
| a setting that stands in an address is empty | skips the plugin and leads the user to that setting |
| no calendar is connected, or no place is chosen for the weather. For a plugin that uses both, one is enough | leaves the plugin out of the day. Its page says so and shows your sample |
| the folder of the plugin has a mistake | leaves the plugin out |

## Data

**Sources**

- A plugin has at most eight sources.
- The address begins with `https://`. `http://` is only for devices in the home network: a private address such as `192.168.1.20`, a name without a dot, or one that ends in `.local`, `.lan`, `.home`, `.home.arpa` or `.internal`. The computer on which Inkberry runs is refused, and so is an `https://` site whose name leads to a device at home, unless a person has entered this host.
- An address has at most 300 letters, all of them visible ones of ASCII: people see it as you have written it. Write others with `%`, like `%C3%A9` for é.
- `{{key}}` in an address stands for a setting, and `{{panel.language}}` and `{{panel.units}}` for [those of the panel](#the-settings-of-the-panel). After the host, signs like `,` or a space are escaped for you. A setting of the type `calendar` cannot stand in an address.
- A host is written out, or it is one setting as a whole, with or without a port: `http://{{host}}/status`, `http://{{host}}:8080/status`. This setting is a `text` with an empty `default` and without `needs`, because only the person at home may name a device. Put an example into its label.
- Inkberry sends a plain GET. You cannot add headers or a body, so a service works only if it needs no key or takes the key in the address.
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

Conditions always have `time`, `code`, `is_day` and `temperature`. They can have `feels_like`, `humidity`, `wind_kmh`, `wind_from`, `rain_chance` and `rain_mm`, but the hours mostly have only the last two. A day always has `date`, `code`, `high` and `low`, and can have `rain_chance`, `rain_mm`, `sunrise` and `sunset`. What is missing is `none`. `code` is a WMO weather code: [themes.md](themes.md#the-sky-in-words) lists the filters for it.

`data.place` has `name`, `latitude`, `longitude` and `time_zone`. It cannot be used in the address of a source.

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

[themes.md](themes.md#events-in-words) has more on `event_day` and `event_time`, and [the plugin Calendar](../plugins/calendar/) uses all of it. The `dev` page has the calendars of your samples; for real ones make a list with `[[calendars]]`, as [the one that comes with Inkberry](../crates/inkberry/starter/list.toml) explains.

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

To record one, set **Data** to **Live** on the `dev` page and copy what stands under **Data**. Make several: an ordinary one, the longest texts, an empty list, missing values. Take out what is private, because samples are published with the plugin.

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
| `now\|time` | 10:15 |
| `now\|date("full")` | Wednesday 30 December; also `"long"`, `"short"`, `"day_month"`, `"month_year"`, `"long_year"`, `"weekday"`, `"weekday_long"`, `"day"`, `"month"`, `"iso"` |
| `"2027-06-19"\|days_until` | 171, the days from today; 0 is today, below 0 is over, and `none` stands for a missing or empty date |
| `1.0674\|number(2)` | 1.07, or 1,07 in Russian |
| `7.4\|degrees` | 7°, from Celsius; 45° for a user of °F |
| `19\|speed` | 19 km/h, from km/h; or 12 mph |
| `259\|compass` | W, from degrees |
| `["A", "B"]\|listed` | A, B |
| `"diş"\|upper` | DİŞ in Turkish, DIŞ elsewhere; also `lower` and `capitalize` |

Choose the style of a date for what it says and leave its parts together: Chinese and German order them in another way. `date("day")` and `date("month")` are for a page that sets the parts in different sizes.

`time` wants a text with a zone, like `2026-12-30T09:15:00Z` or `…+01:00`; `date` also takes `2026-12-30`. Many services leave the zone out. If their time is UTC, add it: `(value ~ "Z")|time`. If it is already the local time, cut it out: `value[11:16]`. A number in quotation marks has to become one first: `value|float|number(2)`. Only a script can read seconds since 1970, or add days to a date other than today.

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

`count` chooses the plural form. English has `_one` and `_other`. Russian also needs `_few` and `_many`: 1 день, 2 дня, 5 дней. [translating.md](translating.md#plural-forms) lists the forms of each language. `count` must be a whole number.

Build no sentences from pieces: other languages have another order. Leave room, because the same text is often a third longer in another language. Chinese writes no spaces, and has no capital, slanted or spaced letters.

## The settings of the panel

The user says once where the panel hangs and how it counts. Templates, `summary.txt` and scripts read it in `panel`, scripts as `ctx.panel`:

| | |
|---|---|
| `panel.language` | the language of the panel, such as `"en"`, `"pt-BR"` or `"zh-Hans"` |
| `panel.page_language` | the language in which this plugin appears |
| `panel.units` | `"metric"` or `"imperial"` |
| `panel.place` | `name`, `latitude`, `longitude`, `time_zone`; only with `"place"` or `"weather"` in `uses`, and empty as long as nobody has chosen a place |
| `panel.region` | the country as `"DE"`, if it is known |
| `panel.time_zone` | such as `"Europe/Berlin"` |
| `panel.first_weekday` | 1 for Monday to 7 for Sunday, by the region |
| `panel.width`, `panel.height`, `panel.color` | the page, as above; `summary.txt` has no page and does not see them |

If a copy of the plugin has a place or units of its own, `panel` has those. The clock always has 24 hours: there is no setting for it. Nothing else is handed out: no links of calendars, and nothing of other plugins.

You rarely need this, because the filters follow it by themselves. It is for a service that has texts or units of its own. An address may contain `{{panel.language}}` and `{{panel.units}}`; the data are then fetched again when the user chooses others. The place goes to nobody but the weather service.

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
- `panel.height > panel.width` tells a template that it stands upright. In CSS it is `@media (max-aspect-ratio: 1/1)`.
- Let rows share the height, `.row { flex: 1; max-height: 9rem; }`, and choose how many you show: `items[:9 if panel.height > panel.width else 7]`.
- A row cuts a long text in its `span` and ends it with "…". For several lines use `display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden`.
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
| PNG, JPEG and SVG written into the page as `data:` addresses | pictures from the network or from the folder |
| Inter and the fonts of the three themes, for Latin, Cyrillic and Greek; a font for simplified Chinese | other fonts, `@font-face`, emoji, Japanese, Korean, Arabic, Hebrew |
| | `<script>`, stylesheets by `<link>`, frames, automatic hyphens |

- `check` names CSS that is ignored, fonts, pictures and characters that are missing. It cannot name an embedded picture that is damaged, or a `foreignObject`: they are simply not there.
- A sign that no font has, such as an emoji, is left out; a word becomes "…". So a title from the network never shows empty boxes. Written as an escape like `&#128512;` it stops the picture.
- For symbols, use the icons of [themes.md](themes.md#parts) or draw an SVG.
- One picture has 5 seconds and 32 MiB, with the page and the data. Keep embedded pictures small.

**Colours.** The panel has black `#000`, white `#fff`, yellow `#ff0`, red `#f00`, blue `#00f` and green `#0f0`, or only black and white. Every other colour becomes a pattern of dots, also grey, orange and the CSS word `green`. The edges of letters stay sharp.

## Scripts

Most plugins need none. Take a script to calculate with more than the days until a date, to sort or join data in a way that the template cannot, or to remember something. This one remembers when each plant got water.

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

- Plain JavaScript on [QuickJS-ng](https://github.com/quickjs-ng/quickjs). There is no `fetch`, `require`, `import`, `console`, `setTimeout`, `Intl`, `URL` and no file. `run` cannot be `async`. Data comes only from the sources in the manifest.
- To look at a value while you work, put it into `state`, which the `dev` page shows, or `throw new Error(value)`.
- The clock stands still at `ctx.now`, in the time zone of the user. `Math.random()` gives the same numbers for the same time, so that a picture can be repeated.
- `toLocaleString()` always writes the American way. Give numbers and times to the page as they are and format them there.
- 16 MiB of memory of its own, and 5 seconds together with the drawing. `state` has at most 64 KB, and everything that `run` returns 256 KB.
- Change `state` only after an action. Every change is written to the memory card.
- If the script fails, the old picture and the old state stay, and the light blinks three times. After three failures in a row the plugin is skipped for half an hour.
- The program for the old Zero W has no scripts: such a plugin does not work there.

`check` runs the script only to draw. Press the actions on the `dev` page.

## Design for e-ink

The panel hangs on a wall, takes 10 to 20 seconds for a picture and flashes meanwhile.

**Say it in one look**

- The answer first, in words or as one large number: "Rain from 12:00 to 20:00". Then what stands behind it. Say nothing twice.
- People read it from two metres. On a panel 480 px high: the main fact at least 6 rem (60 px), what one needs every day at least 2.4 rem, nothing under 1.6 rem.
- Few things, large. Two buttons and a second view are better than small print.

**Colours**

- Use only the pure ones, best by their meaning: `var(--mark)`, `var(--rain)` and [the others](themes.md#colours). A field of dots looks dirty.
- On the panel, blue and green are dark and white is a light grey. On blue, green, red and black write in white or yellow; on yellow and white in black.
- No meaning by colour alone: some panels have none, and some people cannot see it. Add a word, a sign or a place.
- No thin grey lines, shadows or transparency. Lines have at least 2 px.

**Refresh rarely**

- The panel refreshes only when the picture has changed. So show nothing that changes for no use: no clock, no seconds, no "updated at", no "5 minutes ago", no random quote each hour.
- Round what trembles: 7° and not 7.3°.
- Take the longest `update` and `every` that are still useful: `1h` for most things, `1d` for what belongs to a day. The makers of the panels ask for at least three minutes between two refreshes. It is also kind to the free services that you use.

**Try the ugly case first:** the longest title, a word of 40 letters, −12, 173.69, one entry, none, a missing value, a long language such as German or Russian.

## What check finds, and what it does not

| Message | What to do |
|---|---|
| `runs off the page by 40 px on the right` | shorter text, smaller size, `min-width: 0` on what may shrink |
| `ignored CSS: writing-mode` | the engine does not know it; find another way |
| `no character in the font: …` | leave the sign out or draw it; in data from the network it does no harm |
| `missing picture`, `missing font` | see [the engine](#what-the-drawing-engine-can-do) |
| `missing text: label.base` | add the key to `locales/en.json` |
| ``sample `day`: there is no setting `bse` `` | correct the name in the sample or in the manifest |
| ``setting `title`: a default is not translated, …`` | write the text itself, or leave it empty and let the page choose one with `t()` |
| ``looks: no theme is called `dark`, only …`` | take one of the three |
| ``themes/board.html: `looks` does not name `board` `` | add it to `looks`, or delete the layout that nobody can choose |
| `template.html, line 4: …` | a mistake in the template |
| `took longer than 5 s`, `needed too much memory`, `the template does too much work` | do less |
| ``source `rates`: the host is a setting, …`` | give this setting the type `text` and an empty `default`, and take `needs` away |
| `this build cannot run scripts` | `./verify lint` leaves such a program in `target/debug`: repeat `cargo build -p inkberry` |

Lines that begin with `hint:` are no mistakes: `check` still ends with success. They name what the page on the phone lacks: `about`, `looks`, a `[credit]` for data of your own sources, and names that the page will cut. They also name plural forms that a language needs and your texts do not have. With `--publish`, lines that begin with `for others:` and `for the list:` say what is missing before you can [give it to others](#give-it-to-others).

Lines that begin with `Home,` show what [summary.txt](themes.md#a-line-on-home) makes of each sample.

It does **not** notice texts that were cut with "…", parts that lie over each other, colours that become dots, letters that are too small, a text that exists in English only, or sources that do not answer. So always look at the pictures of `render`, at least these: each theme at 800×480 in colour and at 480×800 in black and white, in every language that the plugin has.

## Put it on the board

1. Pack the folder of the plugin as a ZIP file. If it lies on GitHub, GitLab or Codeberg, its link is enough.
2. On the phone or the computer, open **Plugins** and go to **From a link or a file**. Paste the link, or choose the file.
3. The page shows a picture of your first sample and what the plugin may do. A mistake in the plugin stands there too, with the message for you.
4. Press **Install**, then choose its look and its hours and add it.

A new version goes the same way. What the user has set stays, as long as the keys are the same.

**By hand.** Inkberry reads plugins from the folder `plugins/` beside its settings: in the folder that you name in `inkberry run`, or in `/var/lib/inkberry` if [the installer](install.md) has set it up as a service. So you can also copy one there:

1. Copy the folder of the plugin to the board, for example with `scp -r rates me@inkberry.local:`.
2. On the board, put it into `plugins/`, keep its name, and start Inkberry anew:

   ```sh
   sudo mkdir -p /var/lib/inkberry/plugins
   sudo cp -R rates /var/lib/inkberry/plugins/
   sudo chown -R _inkberry: /var/lib/inkberry/plugins
   sudo systemctl restart inkberry     # waits for the end of a refresh, up to two minutes
   ```

3. On the phone, open **Plugins** and add it.

Delete the old folder first if a new version has fewer files. A plugin with the name of a built-in one, with a broken manifest or in a folder with another name is refused. It then stands under "You can add" with a mark that says why, and "Check again" there reads the folder once more.

**What a plugin can do.** Everything that the page names before installing, and no more: it asks only the sites and devices in its `[[sources]]`, sees calendars, a place and photos only if `uses` names them, and its page and script reach no file, no network and no other program. That last limit is set by the kernel, on a Raspberry Pi with a 64-bit system. On your own computer it is missing, so try there only what you trust. What is copied by hand counts as allowed, so read the `[[sources]]` of a stranger's plugin first.

What the limits do not change: a site learns when it is asked, the internet address of the home and the settings in the address. A picture can say what is not true. Keys that you type into a setting are kept as they are in the settings on the board, and whoever is signed in can read them.

**Several plugins on your computer.** Put a list into a file beside the folders of the plugins and run `inkberry dev list.toml`:

```toml
[[screens]]
id = "rates"          # any name, once in the list
plugin = "rates"
theme = "board"       # optional
settings = { base = "usd", quotes = "EUR,GBP" }
```

[The one that comes with Inkberry](../crates/inkberry/starter/list.toml) shows what else belongs in it, such as the `[place]` for the weather and the time zone, and calendars. The page also names settings that do not fit.

## Give it to others

Others install a plugin by the link of its Git repository or as a ZIP file. Nothing has to be built or released.

1. In `plugin.toml`, add `version`, `author`, `licence`, `category` and, if there are sources, `[credit]`.
2. Put the text of the licence into a file `LICENSE`, and write a `README.md` with a picture and with what the plugin asks.
3. Take an id that nobody else will take, such as `rates-frankfurter` and not `rates`: people can have only one plugin with an id.
4. Let the program say what is missing:

   ```sh
   inkberry check rates-frankfurter --publish
   ```

   Lines with `for others:` name what every plugin needs, and `check` then ends with status 1. Lines with `for the list:` name what the list of plugins wants as well.
5. Look through all files for keys, private addresses and names. Then commit and push them to a public repository on GitHub, GitLab or Codeberg.
6. Check the link and not only the folder:

   ```sh
   inkberry check https://github.com/OWNER/REPOSITORY --publish
   ```

   It fetches the plugin as a board does and prints what people will read about it. So it finds a repository that is private, or a file that was not committed.

| A link works if | |
|---|---|
| the repository | is public and has at most 20 MB packed, 100 MB unpacked |
| `plugin.toml` | lies at its top or at most three folders deep |
| several plugins in one repository | are at most 20, together 4 MB. A link to the folder of one leads to this one |
| `inkberry check` | finds no problems |

A board keeps at most 40 plugins by others, together 8 MB.

**What people see before they install it** is read from your manifest, so you declare nothing: each site and each device at home with what it learns, and whether the plugin reads calendars, knows the place, shows photos, keeps what people write or has a script. A device at home needs a tick of its own. Leave out what the plugin can do without: a shorter list is installed more easily.

**A new version.** Raise `version`, commit and push. Boards look about once a day, when somebody opens **Plugins**, and offer an update only if the number is higher, so your work in between bothers nobody. Nothing updates by itself. If the new version asks for more than the old one, that stands first, and people have to allow it. Keep the id and the keys of the settings, because what people have entered lies under them. A link to a tag always leads to that version; give the link of the repository, so that updates arrive.

**If you use a key that came with a later Inkberry**, name that version in `inkberry`. An older program then says that it needs a newer one, instead of calling your plugin mistaken. `check --publish` tells you when that is so. No key needs it yet.

**The list "More plugins"**, which everybody sees on the page **Plugins**, is kept in this repository. To get your plugin into it, `check LINK --publish` must have nothing to say any more. Then open an issue with the form for plugins at <https://github.com/v-murygin/inkberry/issues/new/choose> and give the link of the folder that has `plugin.toml`; the name of its branch must not have a `/`. The makers of Inkberry read the plugin first, and they do so again for each new version: tell them with the same form. Until then people can install it by its link. The entry is made from your files, so its place among the categories follows from `category`, and its words and its picture from your texts and your first sample.

## Not there yet

- A place or a date in the address of a source, and headers for a service that wants its key there.
- Links to other hosts and to private repositories. Such a plugin goes to the board as a file.
