# Plugins, written by an AI assistant

Give the text below the line to any AI assistant and say what you want to see on the panel, for example: "Read this, then write a plugin that shows the next three departures from my stop. The data is at this address: …"

- An assistant that can run commands on your computer needs the program `inkberry`. It then checks its work itself.
- With an assistant in a chat window you save the files, run the commands that it names, and send back what they print, together with two or three pictures.

Look at the sources in `plugin.toml` before you use the result: these are the sites that it reads. How it all works, for people: [plugins.md](plugins.md).

---

# Task: write a plugin for Inkberry

Inkberry is a dashboard for e-ink panels on a Raspberry Pi. A plugin is a folder with a manifest, a page in HTML and CSS, texts and sample data. Inkberry fetches the data, fills in the page, draws one still picture from it, handles the buttons and makes the page on the phone where the user sets the plugin up. There is no browser and no page JavaScript.

This text is complete. Use only what it describes. Do not guess keys, filters, parts or commands. Tell the user if the wish cannot be fulfilled with it.

## How to work

1. **Clarify.** You need: what is the one fact to see first; the address of the data, which answers a plain GET with JSON or text without special headers; what the user wants to choose. Ask if something is missing. Never invent an address or the shape of an answer: fetch it once, or ask the user for a real answer.
2. **Write** all files. If you cannot write files yourself, give each file completely, with its path above it.
3. **Check:** `inkberry check NAME`. Repeat until it says `no problems` and gives no line with `hint:`. `--json` gives the same as JSON: `plugin`, `ok`, `pictures`, `problems` with `picture` and `text`, and `hints`.
4. **Render:** `inkberry render NAME --out pictures`. The files are called `NAME-SAMPLE-THEME-SIZE-COLOURS-LANGUAGE.png`, with `-VIEW` at the end if there are views.
5. **Look** at the pictures, at least for each theme: 800x480 in colour and English, 480x800 mono in Russian, and every view. If you cannot see pictures, ask the user to send them or to describe them. Ask yourself: Is the main fact the largest thing? Is anything cut, crowded, or lost in a large empty space? Is every text easy to read from two metres? Do both languages fit?
6. **Correct** and go back to 3. End when check has no problems **and** you have found nothing to improve in the pictures. Say plainly what you could not try, such as the live data or the buttons.

The user tries it with `inkberry dev NAME` at <http://localhost:8080>: buttons, themes, languages, and live data with the switch Data. The settings there are those of the sample.

`NAME` is the path of the folder. In a copy of the source code, `inkberry` is `cargo run -p inkberry --`.

## The files

```
NAME/plugin.toml            required
NAME/template.html          required, the page
NAME/samples/*.json         at least one: recorded data
NAME/locales/en.json        English texts
NAME/locales/ru.json        Russian texts, the only other language so far
NAME/summary.txt            optional, one or two lines for Home, the overview
NAME/themes/THEME.html      optional, takes the place of template.html in one theme
NAME/main.js                optional, a script
```

The name of the folder is the id. Names of plugins, settings, options, sources, views and actions have 1 to 32 characters of `a-z`, `0-9`, `-`, `_`. Not allowed as a plugin: `today`, `weather`, `calendar`, `home`, `notice`; better avoid `photos`, `tasks` and `note` too, which are to come. Other files are not read.

## plugin.toml

Every key there is. An unknown one is an error.

```toml
# Lines without a table come first, before any [table].
id = "example"            # required, the name of the folder
api = 0                   # required, always 0
name = "t:name"           # required, at most 40 letters; "t:key" is a text from locales/, anything else is the text itself
about = "t:about"         # wanted: one sentence that says what it shows, at most 160 letters
another = "t:another"     # optional: the name that is proposed for a second one, like "Other rates"
looks = ["calendar", "colour", "board"]  # wanted: the themes that it is made for; all three if the page is made of the parts
update = "1h"             # required; draws again in steps from midnight; 1m to 7d, units m, h, d
uses = ["weather"]        # optional shared data: "weather", "calendars", "place"
views = ["days", "hours"] # optional; the first one is shown first
later = { view = "hours", from = "18:00" }  # optional: from then until midnight this view comes first
                          # setting = "evening" in it: only while this setting, a bool, is true
script = "main.js"        # optional

[credit]                  # wanted with [[sources]]: whom the licence of the data wants to be named
name = "Example"          # required in it
url = "https://example.com/"  # required in it, https only
licence = "CC BY 4.0"     # optional, like licence_url = "https://…"

[[settings]]              # what the user can choose
key = "city"              # required
label = "t:label.city"    # wanted; without it the user reads the key
type = "text"             # required: "text", "bool", "choice" or "calendar"; there is no number
default = "Berlin"        # required, of that type; always [] for a calendar
# options = ["a", "b"]    # required for a choice only; their names are the texts KEY.OPTION
# pictures = true         # optional, for a choice only: the user sees each option as a picture of the page
# needs = "color"         # optional: only for panels with colours

[[sources]]               # what Inkberry fetches
name = "rates"            # required; the page sees data.rates; not weather, calendars, photos, place
url = "https://api.example.com/latest?in={{city}}"  # {{key}} is a setting, escaped for you
format = "json"           # required: "json", "text", or "calendar" for an iCal file
every = "6h"              # required, a time as in update

[[action]]                # for the buttons, the most important first
id = "switch"             # required
label = "t:views"         # required
does = "switch-view"      # "switch-view", "next-page", "previous-page", "refresh", or left out: then the script gets it
repeat = true             # required; false for what must not happen twice
```

- `switch-view` needs two views or more. Its label `t:views` stands for the text `views.NAME` of the view that comes next. On the phone, the same texts name the views where the user chooses the first one.
- `next-page` and `previous-page` turn the pages of `paged`, see below.
- Most panels show one or two actions on buttons. The page must make sense without them. Never write the name of a button into the page.
- Addresses: `https://`, or `http://` for a device at home. Only GET, no headers, 1 MiB, 20 seconds. The answer must say that it is JSON or text. Only settings can stand in an address: no date, no place.
- The user can add the plugin more than once, each with settings of its own. The page on the phone comes from the manifest: write nothing for it. Problems, such as a source that does not answer, are told there by Inkberry: write no page for them either.
- What the user types on the phone apart from settings, photos and messages that interrupt are not there yet. Say so if the wish needs them.
- The page is drawn only after every source has answered once.
- `update` need not be shorter than the shortest `every`. Take the longest times that are still useful.

## samples/*.json

```json
{
  "now": "2026-12-30T09:15:00Z",
  "time_zone": "Europe/Berlin",
  "settings": { "city": "Berlin" },
  "data": { "rates": { "the answer": "as the source gives it" } },
  "state": {}
}
```

`now`, `time_zone` and `data` are required. `data` has one entry for each source, and for `weather`, `calendars` and `place` if they are used. Make one ordinary sample with the longest realistic texts and some missing values, and one that is empty. Put nothing private into them.

## template.html

MiniJinja, almost the same as Jinja2. The page sees `data`, `settings`, `state`, `result` (the `view` of the script), `view` (the name of the active view), `now`, `theme` (`"calendar"`, `"colour"`, `"board"`), and `panel.width`, `panel.height`, `panel.color` (true or false).

**A page of only white space means "nothing to show"**, and the plugin is skipped. Wrap the page in an `{%- if … -%}` for that.

| Write | Get |
|---|---|
| `t("key")`, `t("a.b")`, `t("key", name="Ada")`, `t("key", count=3)` | a text; values take the place of `{{name}}` in it; `count`, a whole number, chooses the plural form |
| `x\|time` | 10:15, from a time with a zone like `2026-12-30T09:15:00Z` |
| `x\|date("full")` | Wednesday 30 December; also `"short"` (Wed 30 December), `"weekday"` (Wed), `"weekday_long"`, `"day"` (30), `"month"`, `"day_month"` (30 Dec), `"month_year"` (December 2026), `"iso"` (2026-12-30); from such a time or from `2026-12-30` |
| `x\|number(2)` | 1.07, with the comma or point of the language |
| `x\|degrees` | 7°, from Celsius |
| `x\|speed`, `x\|compass` | 19 km/h, from km/h; W, from degrees |

- These filters write "–" for a missing value. They refuse text: `"1.5"|float|number(1)`. Only a script can read seconds since 1970 or calculate with dates.
- `time` refuses a time without a zone, like `2026-12-30T09:15`. If it is UTC, write `(x ~ "Z")|time`; if it is already the local time, `x[11:16]`. `now` is UTC: compare it only with UTC.
- Available filters: `abs batch bool chain default first float format groupby int items join last length lines list lower map max min reject rejectattr replace reverse round select selectattr slice sort split string sum title trim unique upper zip`, and `|safe`, which is not for data from the network. Two lists side by side: `{% for a, b in x|zip(y) %}`. Functions besides `t`: `range`, `dict`, `namespace`, and `day`, `month` and `paged`:
- `day(n)`: the date n days from today, like `2026-12-31`. Such dates can be compared. `month(n)`: the month n months from this one, with `first`, a date, and `weeks`, lists of seven dates.
- `paged(list, 8)`: a page of a long list, with `rows`, `page` from 1, and `pages`. Only once in a template.
- Text is joined with `~`.
- Values have no methods: `x|split(",")`, not `x.split(",")`; `x|items`, not `x.items()`. No `break`, `truncate`, `striptags`, `tojson`, `urlencode`.
- `data.a.b` fails if `data.a` is missing. Test `{% if data.a %}` first. A missing number: `{% if x is number %}`.
- For loops that keep a value: `{% set ns = namespace(sum=0) %}`, then `{% set ns.sum = ns.sum + 1 %}`.

**Weather**, with `uses = ["weather"]`: `data.weather` has `place`, `credit` (must be shown), `now`, `hours` (up to 48, the first is now) and `days` (up to 7, the first is today). `now` and each hour: `time`, `code`, `is_day`, `temperature`, and perhaps `feels_like`, `humidity`, `wind_kmh`, `wind_from`, `rain_chance`, `rain_mm`. Each day: `date`, `code`, `high`, `low`, and perhaps `rain_chance`, `rain_mm`, `sunrise`, `sunset`. Filters: `data.weather|headline` ("Rain from 12:00 to 20:00"), `data.weather|icon_today`, `code|sky` ("Overcast"), `code|sky_icon(is_day)` (the name of an icon). The credit of the provider stands on the page on the phone by itself, too.

**Calendars**, with `uses = ["calendars"]`: the user has connected them for all plugins. Add a setting of the type `calendar`, here `calendar`, and begin with `{% set calendars = data.calendars|only(settings.calendar) %}`. It has `names`, `missing` (the names of those without current data: show them) and `events`: what is not over, sorted, repeats expanded, up to 100 days ahead. An event has `calendar`, `title` (can be empty), `location` or `none`, `first` and `last` (the days that it touches, `2026-12-30`), `start` and `end` (times with a zone, or `none`: all day). Filters: `event|event_day` ("Today", "Tomorrow", "Wed 30 Dec"), `event|event_time` ("09:00–10:00", "all day"), and `event|event_time(day(1))` on a page about tomorrow. Events of one day: `events|selectattr("first", "le", day(0))|selectattr("last", "ge", day(0))`. In a sample: `"calendars": {"names": ["Family"], "missing": [], "events": [{"calendar": "Family", "title": "Dentist", "location": null, "first": "2026-12-30", "last": "2026-12-30", "start": "2026-12-30T10:00:00Z", "end": "2026-12-30T10:45:00Z"}]}`, always with all these keys. A source with `format = "calendar"` is a list of such events, without `only`.

**Place**, with `uses = ["place"]`: `data.place.name`, `latitude`, `longitude`, `time_zone`.

## Parts and themes

The user chooses one of the looks that the manifest names. A page made of these parts is right in all three: `calendar` (white paper, coloured header, ruled lines), `colour` (the page is a field of strong colour, `.sheet` on it is white), `board` (black, narrow letters).

```html
{%- from "parts.html" import icon -%}
<!doctype html>
<html>
<head>
<style>
{% include "parts.css" %}
/* your own rules come after it */
</style>
</head>
<body>
<header class="header"><b>Title</b><span>right side</span></header>
<div class="number">7°</div>
<div class="headline">The answer in words</div>
<div class="facts"><div>Wind<b>19 km/h</b></div><div>Humidity<b>82%</b></div></div>
<section class="sheet">
  <div class="row on"><b>10:00</b><span>Text that is cut if it is long</span><em>note</em></div>
  <div class="row"><b>18:30</b><span>Another line</span></div>
</section>
</body>
</html>
```

The sheet can also hold tiles, things side by side, and a chart:

```html
<section class="sheet">
  <div class="tiles">
    <div class="tile on">Name<b>3</b>unit</div>
    <div class="tile">Name<b>5</b>unit</div>
  </div>
  <div class="chart">
    <div><span style="--value: 55">55%</span><b>7°</b>12:00</div>
    <div><span style="--value: 20">20%</span><b>8°</b>15:00</div>
  </div>
</section>
```

- `body` is a flex column, one part under the other. Leave out what you do not need: at 800×480 all parts together have 45rem. With their margins they take about: `header` 5, `number` 13, `headline` 6 for each line, `facts` 7, a `row` 5, `tiles` 14, `chart` 13. So below a number and a headline there is room for tiles **or** a chart.
- `facts` are for short values such as "19 km/h": they are neither cut nor wrapped, so a name or a title runs off the page. Put those into the `span` of a `row`, which is cut with "…".
- A comma hangs below the `number` in Russian. If the number has decimals, give what follows `margin-top: 2.8rem`.
- `on` marks what matters now. `class="rain"` or `class="sun"` on `body` gives the page the colour of rain or sun. `--value` goes from 0 to 100.
- `{{ icon("rain") }}`: `sun`, `moon`, `partly`, `partly-night`, `cloud`, `fog`, `rain`, `snow`, `storm`. Any other symbol: draw an SVG.
- Letters: `number` 14 to 17rem, `headline` 3.4 to 5.6rem, `row` 2.6 to 3.6rem, depending on the theme.
- Colours: `var(--paper)` and `var(--ink)` for ground and text, `var(--field)` and `var(--on-field)` for the large area, `var(--mark)` and `var(--on-mark)` for what matters now, `var(--rain)`, `var(--sun)`, `var(--warm)`, `var(--cold)`. Set variables on `html` or `body`, never on `:root`. The space at the sides is `var(--side)`.
- A small difference for one theme: `{% if theme == "board" %}…{% endif %}` in the style.

## Sizes

The page must work at 800×480 **and** 480×800, in colour and in black and white; 1600×1200 is drawn as well. A line with button labels takes a sixteenth of the shorter side at the bottom; `panel.height` is without it.

- Use `rem` only: 1rem is 10 px at 800×480 and 480×800, and grows with the panel. So the page has 80 × 45 rem at 800×480 and 48 × 77 rem at 480×800.
- Upright: `panel.height > panel.width` in the template, `@media (max-aspect-ratio: 1/1)` in CSS.
- Rows that fill the height: `.row { flex: 1; max-height: 9rem; }`. Show up to 7 of them at 800×480 and 9 upright, fewer below a large number.
- Several lines of text, then "…": `display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden`. Long words: `overflow-wrap: anywhere`. One line that must fit: `white-space: nowrap; text-fit: shrink`.

## The drawing engine

**Works:** flexbox, grid, tables, lists, `position: absolute`, variables, `calc()`, `clamp()`, `@media`, `::before`, borders, rounded corners, gradients, `transform`, SVG inside the page, pictures as `data:` addresses in PNG, JPEG or SVG.

**Does not work:** `<script>`, animations, transitions, `writing-mode`, `columns`, web fonts, `@font-face`, `<link>`, pictures from the network or the folder, `foreignObject`, automatic hyphens.

**Characters:** Latin, Cyrillic, Greek and common signs such as ← → ↑ ↓ ° · – — … № €. No emoji, no Chinese, Japanese, Korean, Arabic or Hebrew. In data they are left out or become "…"; in your own files use none.

**Colours:** only `#000`, `#fff`, `#ff0`, `#f00`, `#00f`, `#0f0`, or only black and white. All others become dots: use no grey, no shadow, no transparency.

## Design

1. The answer first: one large number or a short sentence. Then a few facts. Nothing twice.
2. Main fact at least 6rem, daily facts at least 2.4rem, nothing under 1.6rem.
3. White or yellow on blue, green, red and black; black on yellow and white. No meaning by colour alone.
4. A refresh takes 10 to 20 seconds and flashes. It happens only if the picture changes, so show no clock, no "updated at", no "5 minutes ago", nothing random. Round values that tremble.
5. All words come from `locales/`, never from the page. Russian texts are longer.
6. It must hold with the longest text, a word of 40 letters, a negative number, one entry, no entry and a missing value.

## locales/en.json and locales/ru.json

JSON with any nesting; `t("label.city")` reads `{"label": {"city": "City"}}`. Both files have the same keys, apart from the plural forms: English `key_one`, `key_other`; Russian `key_one`, `key_few`, `key_many`, `key_other`. Every `t:` in the manifest, every option of a choice (`KEY.OPTION`) and every view named by `t:views` (`views.NAME`) needs a text.

## summary.txt

For Home, the overview: a template like the page, but its result is plain text. First line: the main fact, as short as possible. Second line: the rest. `data` can be empty here, so begin with an `if`. It does not see `view`, `panel`, `theme` or `result`.

## main.js, only if the template cannot do it

```js
export function run(event, ctx) {
  // event: { type: "draw" } or { type: "action", id: "done", item: … }
  // ctx: data, settings, state, now, view, panel, locale { lang, region, time_zone, imperial }
  const state = { count: ctx.state.count ?? 0 };
  if (event.type === "action" && event.id === "more") state.count += 1;
  return { view: { count: state.count }, state, items: {} };
}
```

- `view` is `result` in the page. `state` is kept for the next time. `items` holds, for each action, the item that it means in this picture; it comes back as `event.item` when the button is pressed. All three are optional.
- `run` is not `async`. There is no `fetch`, `import`, `require`, `console`, `setTimeout`, `Intl` or `URL`. Data comes only from the sources.
- The clock stands still at `ctx.now`, in the user's time zone. Format numbers and dates in the page, not here.
- Change `state` only after an action. Limits: 5 seconds, 16 MiB.
- `check` does not press actions: ask the user to try them with `inkberry dev`.

## A complete example

The folder `news`: stories from Hacker News in two views. It passes `inkberry check`.

**`news/plugin.toml`**

```toml
id = "news"
api = 0
name = "t:name"
about = "t:about"
another = "t:another"
looks = ["calendar", "colour", "board"]
update = "1h"
views = ["top", "list"]

[credit]
name = "Hacker News, through Algolia"
url = "https://hn.algolia.com/"

[[settings]]
key = "kind"
label = "t:label.kind"
type = "choice"
options = ["front_page", "show_hn", "ask_hn"]
default = "front_page"

[[settings]]
key = "comments"
label = "t:label.comments"
type = "bool"
default = true

[[sources]]
name = "stories"
url = "https://hn.algolia.com/api/v1/search?tags={{kind}}&hitsPerPage=9"
format = "json"
every = "1h"

[[action]]
id = "switch"
label = "t:views"
does = "switch-view"
repeat = true

[[action]]
id = "refresh"
label = "t:refresh"
does = "refresh"
repeat = true
```

**`news/template.html`**

```html
{#- Two views: `top` shows one story in large letters, `list` shows several in rows. -#}
{%- set stories = data.stories.hits -%}
{%- set is_portrait = panel.height > panel.width -%}
{%- if stories -%}
{%- set top = stories[0] -%}
<!doctype html>
<html>
<head>
<style>
{% include "parts.css" %}
.story { flex: 1; min-height: 0; }
.story div { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: {{ 8 if is_portrait else 4 }}; overflow: hidden; margin: 2rem var(--side) 0; font-size: 6rem; font-weight: 700; line-height: 1.1; overflow-wrap: anywhere; }
.facts { margin-bottom: 2rem; font-size: 2.6rem; }
.sheet { margin-top: 0; }
.row { flex: 1; max-height: 9rem; }
</style>
</head>
<body>
<header class="header"><b>{{ t("name") }}</b><span>{{ now|date("short") }}</span></header>
{%- if view == "list" %}
<section class="sheet">
  {%- for story in stories[:9 if is_portrait else 7] %}
  <div class="row"><b>{{ story.points|number(0) }}</b><span>{{ story.title }}</span>
    {%- if settings.comments and not is_portrait and story.num_comments is number %}<em>{{ t("comments", count=story.num_comments) }}</em>{% endif -%}
  </div>
  {%- endfor %}
</section>
{%- else %}
<section class="story"><div>{{ top.title }}</div></section>
<div class="facts">
  {% if top.points is number %}<div>{{ t("points", count=top.points) }}</div>{% endif %}
  {%- if settings.comments and top.num_comments is number %}<div>{{ t("comments", count=top.num_comments) }}</div>{% endif %}
</div>
{%- endif %}
</body>
</html>
{%- endif -%}
```

**`news/locales/en.json`**

```json
{
  "name": "Hacker News",
  "about": "What programmers read and discuss today.",
  "another": "Other stories",
  "views": { "top": "Top story", "list": "List" },
  "refresh": "Refresh",
  "points_one": "{{count}} point",
  "points_other": "{{count}} points",
  "comments_one": "{{count}} comment",
  "comments_other": "{{count}} comments",
  "label": { "kind": "Stories", "comments": "Show the number of comments" },
  "kind": { "front_page": "Front page", "show_hn": "Show HN", "ask_hn": "Ask HN" }
}
```

**`news/locales/ru.json`**

```json
{
  "name": "Hacker News",
  "about": "Что сегодня читают и обсуждают программисты.",
  "another": "Другие истории",
  "views": { "top": "Главное", "list": "Список" },
  "refresh": "Обновить",
  "points_one": "{{count}} балл",
  "points_few": "{{count}} балла",
  "points_many": "{{count}} баллов",
  "points_other": "{{count}} балла",
  "comments_one": "{{count}} комментарий",
  "comments_few": "{{count}} комментария",
  "comments_many": "{{count}} комментариев",
  "comments_other": "{{count}} комментария",
  "label": { "kind": "Истории", "comments": "Показывать число комментариев" },
  "kind": { "front_page": "Главная страница", "show_hn": "Show HN", "ask_hn": "Ask HN" }
}
```

**`news/samples/day.json`**

```json
{
  "now": "2026-12-29T17:20:00Z",
  "time_zone": "Europe/Berlin",
  "settings": { "kind": "front_page", "comments": true },
  "data": {
    "stories": {
      "hits": [
        { "title": "A small dashboard that runs for a year on one battery, and what we learned about sleep", "points": 1532, "num_comments": 761 },
        { "title": "Why old maps are wrong", "points": 412, "num_comments": 88 },
        { "title": "Show HN: I drew every bridge in my town", "points": 301, "num_comments": 1 },
        { "title": "The keyboard shortcut that nobody remembers adding", "points": 254, "num_comments": 140 },
        { "title": "Tea", "points": 1, "num_comments": 0 },
        { "title": "How long does paper last?", "points": 97, "num_comments": null }
      ]
    }
  }
}
```

**`news/samples/empty.json`**

```json
{
  "now": "2026-12-29T17:20:00Z",
  "time_zone": "Europe/Berlin",
  "data": { "stories": { "hits": [] } }
}
```

**`news/summary.txt`**

```jinja
{% set top = data.stories.hits|first if data.stories else none -%}
{% if top -%}
{{ t("points", count=top.points|default(0, true)) }}
{{ top.title }}
{%- endif %}
```
