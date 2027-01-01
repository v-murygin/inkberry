# Themes

A theme is a font, colours by meaning and the look of the parts below. It is chosen for each plugin by itself, on its page on the phone under "How it looks", or with `theme = "board"` in its `[[screens]]` entry of the settings. Home and notices look like the first plugin in the list. The themes are `calendar`, which it is without a choice, `colour` and `board`.

A plugin names those that it is made for, like `looks = ["calendar", "board"]` in its `plugin.toml`, and only these can be chosen. With one or none there is nothing to choose, and without that line it is always drawn in `calendar`. A theme that the program does not know is passed over, so a plugin for a newer version still runs; `check` calls it a problem.

A page built from the parts is right in every theme, on every panel. A page without them looks the same in all.

```html
{%- from "parts.html" import icon -%}
<!doctype html>
<html>
<head>
<style>{% include "parts.css" %}</style>
</head>
<body class="rain">
<header class="header"><b>Garden</b>{{ icon("rain") }}<span>{{ now|date("full") }}</span></header>
<div class="number">{{ 7|degrees }}</div>
<div class="headline">Rain until 15:00</div>
<div class="facts"><div>Wind<b>{{ 19|speed }}</b></div><div>Humidity<b>82%</b></div></div>
<section class="sheet">
  <div class="row on"><b>10:00</b><span>Water the lemon tree</span><em>5 min</em></div>
  <div class="row"><b>18:30</b><span>Close the greenhouse</span></div>
</section>
</body>
</html>
```

## Parts

`body` is a column, one part under the other. Leave out what a page does not need, and the elements within a part too.

| Class | What it is |
|---|---|
| `header` | the first line: a title that is cut if it is long, then what stands at the right |
| `number` | the main fact |
| `headline` | the answer in words |
| `facts` | names with their values |
| `sheet` | the rest of the page: white in `colour`, where the page itself is a field of colour |
| `row` | a line of a list: `b`, `span` for the text that is cut if it is long, `em` for a note |
| `tiles`, `tile` | things side by side |
| `chart` | columns; `--value`, from 0 to 100, is the height of the bar |
| `on` | on a row, a tile or a column of a chart: this one matters now |
| `rain`, `sun` | on `body`: what the page is about |

The parts stand below each other with space between them, and a page that wants columns arranges them itself. The markup of a chart and of tiles:

```html
<div class="chart">
  <div><span style="--value: 55">55%</span><b>7°</b>12:00</div>
  <div><span style="--value: 20">20%</span><b>8°</b>15:00</div>
</div>
<div class="tiles">
  <div class="tile on">Calendar<b>3</b>events</div>
  <div class="tile">Tasks<b>5</b>left</div>
</div>
```

`icon(name)` draws `sun`, `moon`, `partly`, `partly-night`, `cloud`, `fog`, `rain`, `snow` or `storm`, as large as 4 rem or as `.icon` says.

One `rem` is 10 px on a panel of 800x480 or 480x800 and grows with the panel. `--side` is the space beside the parts.

## Colours

Name a colour by what it means, so that it changes with the theme and becomes black or white on a panel without colours.

| Variable | For |
|---|---|
| `--paper`, `--ink` | the ground on which something stands, and the text on it |
| `--field`, `--on-field` | the large area that says what the page is about, and the text on it. Set them on `body` for a colour of your own |
| `--mark`, `--on-mark` | what matters now, and the text on it |
| `--rain`, `--sun` | drops and bars, the sun and the moon |
| `--warm`, `--cold` | temperatures, on the ground of the sheet |

Set variables on `html` or `body`, not on `:root`: every drawing in the page takes that for itself.

## Units

`degrees` takes °C and `speed` km/h. Both write what the user has chosen, at home or for this plugin alone: the page of every plugin with `uses = ["weather"]` offers that choice by itself. `speed` can also take a unit, as Weather does with its own setting: `speed("ms")`.

`rain` takes mm, `distance` km and `pressure` hPa, and they become inches, miles and inches of mercury with °F: "7 mm" or "0.28″", "14 km" or "8.7 mi", "1009 hPa" or "29.80 inHg".

## The date in parts

`now|date("full")` is "Tuesday 29 December" and `now|date("short")` is "Tue 29 December", which leaves more room for the title of a header in portrait. For a page that sets it in several sizes, `date` also gives `"weekday"` ("Tue"), `"weekday_long"` ("Tuesday"), `"day"` ("29") and `"month"` as it stands after the day ("December", "декабря"). Where the parts stand on one line, take a style that has them all: other languages have another order, "12月29日".

`"long"` is "29 December", `"day_month"` is "29 Dec", `"month_year"` is "December 2026" for a heading, `"long_year"` is "29 December 2026", and `"iso"` is `2026-12-29`, the form of all dates in the data. A time gives its date at the user's place in every style.

## Days and months

`day(n)` is the date `n` days from today, at the user's place and in the form `2026-12-29`; `day(0)` is today. Dates in this form can be compared: `event.first <= day(1)`. The other way round, `date|days_until` is the number of days from today to a date: 0 is today, and `none` stands for a missing or empty date.

`month(n)` is the month `n` months from this one: `first` is its first day, and `weeks` are lists of seven dates. A week begins on the day that is usual in the user's region, and the first and the last one also have days of the months beside.

```jinja
{% set month = month(0) %}
<header class="header"><b>{{ month.first|date("month_year") }}</b></header>
{% for week in month.weeks %}
  {% set events = data.calendars.events|selectattr("first", "le", week[6])|selectattr("last", "ge", week[0]) %}
  {% for day in week %}
    <div>{{ day|date("day") }}
      {% for event in events|selectattr("first", "le", day)|selectattr("last", "ge", day) %}{{ event.title }}{% endfor %}
    </div>
  {% endfor %}
{% endfor %}
```

Pick the events of a week first and those of a day from them: a page may do only a limited amount of work, and there can be a thousand events.

## Several pages

`paged(list, size)` divides a list into pages of `size` rows. It gives `rows`, those of the page that is shown, `page`, its number from 1, and `pages`, how many there are. When the list has become shorter than the page that was shown, that is the last page; an empty list is one page without rows.

```jinja
{% set list = paged(data.calendars.events, 8) %}
{% for event in list.rows %}<div class="row"><span>{{ event.title }}</span></div>{% endfor %}
{% if list.pages > 1 %}{{ list.page }}/{{ list.pages }}{% endif %}
```

The actions `next-page` and `previous-page` turn the pages. A template can call `paged` only once, and a `summary.txt` not at all.

## Events in words

For a plugin with `uses = ["calendars"]`. `data.calendars|only(settings.calendar)` gives the calendars that a setting of the type `calendar` chooses: their `names`, those that are `missing`, and `events`. An event that is in several of them stands there once. Without the setting, `data.calendars|only` does the same with all.

Both other filters speak from today on, at the user's place:

| Filter | Gives |
|---|---|
| `event\|event_day` | "Today", also for an event that has begun earlier, "Tomorrow" or "Wed 30 Dec" |
| `event\|event_time` | "09:00–10:00", "22:00–06:00", "10:00–2 Jan" when it lasts longer than a day, "until 09:30", "until 2 Jan" or "all day" |

With a clock of 12 hours both ends are complete: "9 AM–10:30 AM". Leave room for that, or let it shrink with `text-fit`.

On a page about another day, `event|event_time(day(1))` gives the time as seen on that day.

A source of the plugin's own with `format = "calendar"` is a list of such events, sorted and without those that are over.

## The sky in words

For a plugin with `uses = ["weather"]`:

| Filter | Gives |
|---|---|
| `data.weather\|headline` | "Rain from 12:00 to 20:00", "Snow until 15:00", "No rain today", in frost "No snow today" |
| `data.weather\|icon_today` | the icon that goes with it: `rain`, `snow` or `storm`, otherwise that of the present sky |
| `data.weather\|low_tonight` | the lowest temperature of the coming night, up to 08:00; `none` before sunset |
| `code\|sky` | the name of a weather code: "Overcast" |
| `code\|sky_icon(is_day)` | the name of its icon |
| `wind_kmh\|wind_word` | the wind in words: "Light wind" |
| `uv\|uv_word` | what a UV index means: "very high" |

`now|moon` needs no weather: `lit` is the part of the moon that is lit, from 0 to 1, and `grows` says whether it becomes more. North of the equator a growing moon is lit on the right, south of it on the left: `data.place.latitude` tells which.

## A layout for one theme

`themes/board.html` in the folder of a plugin takes the place of its `template.html` in the theme `board`. `theme` holds the name of the theme in every template.

## A line on Home

`summary.txt` in the folder of a plugin fills its field on Home. It is a template like the page, but its result is plain text: the first line is the main fact, as short as possible, and the second the rest. Without the file, or while it gives nothing, only the name of the screen stands there.

```jinja
{% if data.weather -%}
{{ data.weather.now.temperature|degrees }}
{{ data.weather|headline }}
{%- endif %}
```

It sees `data`, `settings`, `state` and `now` of its screen, the filters, `day()`, `month()` and `t()`. Before the first data has arrived, there is no `data.weather`, and `data.calendars` has only names, all of them in `missing`. `inkberry check` fills it with every sample.

## Names of views

The label `t:views` of an action that switches the view is the text `views.<name>` of the view that comes next, so a button says where it leads.

## Another theme

Write `themes/<name>.css`, put its font into `fonts/` with its licence, and add one line to `crates/inkberry/src/themes.rs`. `inkberry check` then draws every plugin in it. To see all parts together:

```sh
inkberry render crates/inkberry/tests/parts --theme board
```
