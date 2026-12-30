# Write a plugin

A plugin is a folder. It says what data it needs and how its page looks; Inkberry fetches the data, draws the page and handles the buttons. Most plugins are HTML and CSS with a small manifest and no code. You need a Mac or Linux, but no Raspberry Pi and no panel.

The format is new and can still change: that is what `api = 0` means. This page describes what works today, and [Not there yet](#not-there-yet) lists what does not.

- [Your first plugin](#your-first-plugin)
- [The files](#the-files)
- [The manifest](#the-manifest)
- [Its page on the phone](#its-page-on-the-phone)
- [Data](#data)
- [The page](#the-page)
- [Texts in several languages](#texts-in-several-languages)
- [Themes and sizes](#themes-and-sizes)
- [What the drawing engine can do](#what-the-drawing-engine-can-do)
- [Scripts](#scripts)
- [Design for e-ink](#design-for-e-ink)
- [What check finds, and what it does not](#what-check-finds-and-what-it-does-not)
- [Put it on the board](#put-it-on-the-board)
- [Not there yet](#not-there-yet)

If an AI assistant shall write the plugin, give it [plugins-for-assistants.md](plugins-for-assistants.md).

## Your first plugin

There is no download yet, so build the program. [CONTRIBUTING.md](../CONTRIBUTING.md#set-up) says what you need for that. Then, in the folder of this repository:

```sh
cargo build -p inkberry
alias inkberry="$PWD/target/debug/inkberry"   # in every terminal that you use for this
```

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
api = 0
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

In the browser, try the switches: the three themes, 480×800, black and white, the other language. Set **Data** to **Live** to fetch the real rates. The settings are those of the sample: change them there to try others.

Then let the program look for mistakes, in a second terminal or after Ctrl-C, and look at the pictures yourself:

```sh
inkberry check rates    # draws every picture and lists what is wrong
inkberry render rates   # writes the pictures to the folder pictures/
```

`check` ends with `rates: 36 pictures, no problems`: one sample in 3 themes, 3 sizes, 2 palettes and 2 languages. A plugin with views has as many for each of them.

At last, see it as its user does: on a panel, and with the page on the phone that Inkberry makes from the manifest. Stop `dev` first, because both use port 8080. The settings are kept in a new folder `home`:

```sh
mkdir -p home/plugins
cp -R rates home/plugins/
inkberry run home --virtual     # runs until you press Ctrl-C
```

1. Open the panel, <http://localhost:8081>. It is as slow as a real one: after about 20 seconds it shows a code of eight digits.
2. Open the pages in another window, <http://127.0.0.1:8080>, type the code and answer the questions of the setup.
3. Under **Plugins, You can add** press "Add" beside Rates, choose how it looks, and press "Add" again.
4. "Show it for 10 minutes" brings it to the panel.

A change in `rates` does not come here by itself: copy the folder again and restart.

| Command | Options |
|---|---|
| `inkberry new <folder>` | |
| `inkberry dev <plugin or list.toml>` | `--port 8090` |
| `inkberry check <plugin>` | `--json` for programs |
| `inkberry render <plugin>` | `--theme board` for one theme, `--out folder` |
| `inkberry run <folder> --virtual` | `--port 9000`; the panel is one port higher |

`<plugin>` is the path of a folder, or the name of a built-in plugin such as `weather`. `check` ends with status 1 if it has found something.

## The files

| File | What it is |
|---|---|
| `plugin.toml` | the manifest, required |
| `template.html` | the page, required |
| `samples/*.json` | recorded data to draw from, at least one for `check` and `render` |
| `locales/en.json`, `locales/ru.json`, … | texts, one file for each language; English is the one that others fall back to |
| `themes/colour.html`, `themes/calendar.html`, `themes/board.html` | take the place of `template.html` in one theme |
| `summary.txt` | one or two lines for Home, the overview, see [themes.md](themes.md#a-line-on-home). `dev` notices a change of it only when you save another file too |
| `main.js` | a script, if the manifest names it |

Other files are not read, and none may be larger than 4 MB. The page cannot show a picture that lies in the folder.

## The manifest

An unknown key is a mistake, and the message names the line.

```toml
id = "example"          # like the folder
api = 0                 # always 0
name = "t:name"         # `t:` looks the text up in locales/; without it, the text itself
about = "t:about"       # one sentence: what it shows
another = "t:another"   # the name that is proposed for a second one
looks = ["calendar", "board"]   # the themes that it is made for
update = "1h"           # how often the page is drawn again
uses = ["weather"]      # shared data: "weather", "calendars", "place"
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
key = "calendar"
type = "calendar"         # some of the user's calendars, see Data
default = []              # always empty, which means all
```

`default` is required. There is no type for numbers: offer a choice, or take a text and turn it into a number in the page with `settings.count|int`, which stops the page if someone types a word. A value that does not fit its type is replaced by the default.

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

## Its page on the phone

You write no page for the phone. Inkberry makes one from the manifest, the same for every author, and asks there for the name and the hours too. [The rules for it](pages.md) are the program's business, not yours.

| In the manifest | On the page |
|---|---|
| `name`, `about` | how it is offered under "You can add", with a picture of its first sample |
| `another` | the name that is proposed for a second one. Without it: the name with a number |
| `looks`, two or more | "How it looks", with a picture for each |
| `views`, two or more | "What to show first". The names are the texts `first.<name>`, or `views.<name>` if there are none |
| a setting | a field, a box, a choice in words or, with `pictures`, in pictures. `label` stands above it |
| a setting of the type `calendar` | the user's calendars, and the way to connect one |
| `uses` with `"weather"` or `"place"` | a place of its own for this copy |
| `[credit]` | a line at the foot. Shared weather names its source there by itself |

A name is cut after 40 letters and `about` after 160.

**Everybody can add your plugin more than once,** with other settings, another name and other hours. Each copy has data and a state of its own.

**Problems.** If something fails, a mark appears on the picture of the plugin. Behind it stands in the user's language what has happened, what the panel shows meanwhile and what to do, and for you, in English, the message of the program. The same stands under **Settings, Problems**. The program finds and explains it all, and you write nothing for it:

| What happens | What the panel does |
|---|---|
| the page or the script fails, takes too long or needs too much memory | keeps the old picture, tries again, and after three failures in a row skips the plugin for half an hour |
| a source does not answer, refuses, or sends something else | keeps the last good data. Before the first answer it skips the plugin |
| a setting that stands in an address is empty | skips the plugin and leads the user to that setting |
| the folder of the plugin has a mistake | leaves the plugin out |

## Data

**Sources**

- The address begins with `https://`. `http://` is only for devices in the home network. The computer on which Inkberry runs is refused.
- `{{key}}` in an address stands for a setting. After the host, signs like `,` or a space are escaped for you. In the place of the host, only a host name with or without a port is allowed: `http://{{host}}/status`.
- Inkberry sends a plain GET. You cannot add headers or a body, so a service works only if it needs no key or takes the key in the address.
- The answer is at most 1 MiB, comes within 20 seconds and says a type that fits: JSON or `text/plain` for `json`, text or JSON for `text`. A redirect may only lead to a site that is also the site of one of your sources.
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
| `state` | optional, for scripts |

To record one, set **Data** to **Live** on the `dev` page and copy what stands under **Data**. Make several: an ordinary one, the longest texts, an empty list, missing values. Take out what is private, because samples are published with the plugin.

## The page

`template.html` is HTML with CSS and SVG, filled in by [MiniJinja](https://docs.rs/minijinja/), which works like Jinja2. The page sees:

| Name | |
|---|---|
| `data`, `settings`, `state` | see above; `state` is what a script keeps |
| `result` | what the script gives as `view` |
| `view` | the name of the active view |
| `now` | the time as text; format it with `time` or `date` |
| `panel` | `width` and `height` in pixels without the line of button labels, and `color`: true or false |
| `theme` | `"colour"`, `"calendar"` or `"board"` |
| `t("key")` | a text |

Besides `t` there are three functions of Inkberry:

| Function | Gives |
|---|---|
| `day(1)` | tomorrow as `2026-12-31`, `day(0)` is today. Such dates can be compared: `event.first <= day(1)` |
| `month(0)` | this month: `first`, its first day, and `weeks`, lists of seven dates. [themes.md](themes.md#days-and-months) has an example |
| `paged(list, 8)` | one page of a long list: `rows`, `page`, `pages`. The actions `next-page` and `previous-page` turn it. Only once in a template |

**A page that holds only white space means that there is nothing to show.** The plugin is then skipped. Do this for an empty list instead of drawing "No data".

These filters write values in the language, time zone and units of the user. A missing value becomes "–".

| Filter | For example |
|---|---|
| `now\|time` | 10:15 |
| `now\|date("full")` | Wednesday 30 December; also `"short"`, `"day_month"`, `"month_year"`, `"weekday"`, `"weekday_long"`, `"day"`, `"month"`, `"iso"` |
| `1.0674\|number(2)` | 1.07, or 1,07 in Russian |
| `7.4\|degrees` | 7°, from Celsius |
| `19\|speed` | 19 km/h, from km/h |
| `259\|compass` | W, from degrees |

`time` wants a text with a zone, like `2026-12-30T09:15:00Z` or `…+01:00`; `date` also takes `2026-12-30`. Many services leave the zone out. If their time is UTC, add it: `(value ~ "Z")|time`. If it is already the local time, cut it out: `value[11:16]`. A number in quotation marks has to become one first: `value|float|number(2)`. Seconds since 1970 can only be read by a script.

What is different from Jinja2 in Python:

- Values have no methods. Write `text|split(",")`, not `text.split(",")`, and `map|items`, not `map.items()`.
- There is no `break`, `striptags`, `truncate`, `tojson` or `urlencode`.
- `data.a.b` is a mistake if there is no `data.a`; `data.a` alone is only empty. Write `{% if data.a %}` first.
- A page may do a limited amount of work. A loop over some thousand entries is fine, a loop within such a loop is not.

Values are escaped, so a `<` in a title stays a `<`. Leave out `|safe` for anything that comes from the network.

## Texts in several languages

Put no words into the page. `locales/en.json` holds them, other languages have the same keys, and what is missing there appears in English. The program itself speaks English and Russian so far, and `check` draws both, so a third language in a plugin is not used yet.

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

`count` chooses the plural form. English has `_one` and `_other`. Russian also needs `_few` and `_many`: 1 день, 2 дня, 5 дней. `count` must be a whole number.

Build no sentences from pieces: other languages have another order. Leave room, because the same text is often a third longer in another language.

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
| Inter and the fonts of the three themes, for Latin, Cyrillic and Greek | other fonts, `@font-face`, emoji, Chinese, Japanese, Korean, Arabic, Hebrew |
| | `<script>`, stylesheets by `<link>`, frames, automatic hyphens |

- `check` names CSS that is ignored, fonts, pictures and characters that are missing. It cannot name an embedded picture that is damaged, or a `foreignObject`: they are simply not there.
- A sign that no font has, such as an emoji, is left out; a word becomes "…". So a title from the network never shows empty boxes. Written as an escape like `&#128512;` it stops the picture.
- For symbols, use the icons of [themes.md](themes.md#parts) or draw an SVG.
- One picture has 5 seconds and 32 MiB, with the page and the data. Keep embedded pictures small.

**Colours.** The panel has black `#000`, white `#fff`, yellow `#ff0`, red `#f00`, blue `#00f` and green `#0f0`, or only black and white. Every other colour becomes a pattern of dots, also grey, orange and the CSS word `green`. The edges of letters stay sharp.

## Scripts

Most plugins need none. Take a script to calculate with dates, to sort or join data in a way that the template cannot, or to remember something. This one remembers when each plant got water.

**`plants/plugin.toml`**

```toml
id = "plants"
api = 0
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

`ctx` has `data`, `settings`, `state`, `now`, `view`, `panel` as in the page, and `locale` with `lang`, `region`, `time_zone` and `imperial`.

It returns an object. All three parts are optional:

- `view`: the page sees it as `result`.
- `state`: what to keep for the next time. A plugin that was added twice has one each time. Without it, the old one stays.
- `items`: for each action, what it refers to in this picture. "Watered" then always means the plant that the user saw, even if the order has changed since.

**Limits**

- Plain JavaScript on [QuickJS-ng](https://github.com/quickjs-ng/quickjs). There is no `fetch`, `require`, `import`, `console`, `setTimeout`, `Intl`, `URL` and no file. `run` cannot be `async`. Data comes only from the sources in the manifest.
- To look at a value while you work, put it into `state`, which the `dev` page shows, or `throw new Error(value)`.
- The clock stands still at `ctx.now`, in the time zone of the user. `Math.random()` gives the same numbers for the same time, so that a picture can be repeated.
- `toLocaleString()` always writes the American way. Give numbers and times to the page as they are and format them there.
- 16 MiB of memory of its own, and 5 seconds together with the drawing.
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

**Try the ugly case first:** the longest title, a word of 40 letters, −12, 173.69, one entry, none, a missing value, Russian.

## What check finds, and what it does not

| Message | What to do |
|---|---|
| `runs off the page by 40 px on the right` | shorter text, smaller size, `min-width: 0` on what may shrink |
| `ignored CSS: writing-mode` | the engine does not know it; find another way |
| `no character in the font: …` | leave the sign out or draw it; in data from the network it does no harm |
| `missing picture`, `missing font` | see [the engine](#what-the-drawing-engine-can-do) |
| `missing text: label.base` | add the key to `locales/en.json` |
| ``looks: no theme is called `dark`, only …`` | take one of the three |
| ``themes/board.html: `looks` does not name `board` `` | add it to `looks`, or delete the layout that nobody can choose |
| `template.html, line 4: …` | a mistake in the template |
| `took longer than 5 s`, `needed too much memory`, `the template does too much work` | do less |
| `this build cannot run scripts` | `./verify` leaves such a program in `target/debug`: repeat `cargo build -p inkberry` |

Lines that begin with `hint:` are no mistakes: `check` still ends with success. They name what the page on the phone lacks: `about`, `looks`, a `[credit]` for data of your own sources, and names that the page will cut.

It does **not** notice texts that were cut with "…", parts that lie over each other, colours that become dots, letters that are too small, a text that exists in English only, or sources that do not answer. So always look at the pictures of `render`, at least these: each theme at 800×480 in colour and at 480×800 in black and white, in both languages.

## Put it on the board

Inkberry reads plugins from the folder `plugins/` beside its settings: in the folder that you name in `inkberry run`, or in `/var/lib/inkberry` if [the installer](install.md) has set it up as a service. There:

1. Copy the folder of the plugin to the board, for example with `scp -r rates me@inkberry.local:`.
2. On the board, put it into `plugins/`, keep its name, and start Inkberry anew:

   ```sh
   sudo mkdir -p /var/lib/inkberry/plugins
   sudo cp -R rates /var/lib/inkberry/plugins/
   sudo chown -R _inkberry: /var/lib/inkberry/plugins
   sudo systemctl restart inkberry     # waits for the end of a refresh, up to two minutes
   ```

3. On the phone, open **Plugins** and add it. There it gets its settings, its look and its hours.

A new version goes the same way; what the user has set stays, as long as the keys are the same. Delete the old folder first if files have gone.

A plugin with the name of a built-in one, with a broken manifest or in a folder with another name is refused. It then stands under "You can add" with a mark that says why, and "Check again" there reads the folder once more.

**Copy only plugins that you trust.** They are not confined yet. A plugin can read the sites and the devices at home that its manifest names, so read the `[[sources]]` of a stranger's plugin first. Keys that you type into a setting are kept as they are in the settings on the board, and whoever is signed in can read them.

**Several plugins on your computer.** Put a list into a file beside the folders of the plugins and run `inkberry dev list.toml`:

```toml
[[screens]]
id = "rates"          # any name, once in the list
plugin = "rates"
theme = "board"       # optional
settings = { base = "usd", quotes = "EUR,GBP" }
```

[The one that comes with Inkberry](../crates/inkberry/starter/list.toml) shows what else belongs in it, such as the `[place]` for the weather and the time zone, and calendars. The page also names settings that do not fit.

## Not there yet

These parts are being built and come later:

- texts and lists that people type on the phone for a plugin, and an action that clears them;
- photos: `uses = ["photos"]` is accepted but gives no data;
- a plugin that takes over the panel for a while.

Later still: installing a plugin from an address, a limit on what strangers' plugins may do, and a place or a date in the address of a source.
