# From InkyPi

- [Where everything is](#where-everything-is)
- [On another board](#on-another-board)
- [Plugins that come with InkyPi](#plugins-that-come-with-inkypi)
- [Plugins by others](#plugins-by-others)

## Where everything is

`OLD` is the folder that this prints:

```sh
ssh BOARD 'dirname "$(readlink -f /usr/local/inkypi/src)"'
```

| In `OLD` | What it is |
|---|---|
| `src/config/device.json` | the playlists, with the settings of each plugin in them. InkyPi saves no others |
| `.env` | the keys |
| `src/plugins/ID/` | a plugin: the Python files say which service it asks and what it does with the answer, `render/` how the page looks, `settings.html` what people can choose |

**Switch it off,** if it still has the panel, and then install Inkberry or start it again: `sudo systemctl disable --now inkypi`.

**The way back:** `sudo systemctl disable --now inkberry`, then `sudo systemctl enable --now inkypi`.

## On another board

If Inkberry runs on another board, bring the settings, keys and plugins of InkyPi there, into a folder that only the user can read. `inkypi` is then `OLD`. Delete it at the end:

```sh
ssh FIRST 'sudo tar -C OLD --exclude=__pycache__ -c src/config/device.json src/plugins $(sudo test -f OLD/.env && echo .env)' | ssh BOARD 'mkdir -m 700 inkypi && tar -C inkypi -x'
```

## Plugins that come with InkyPi

Settings that are not named here have no place in Inkberry, such as the size of letters, colours and frames: the looks and the panel decide them. Keys and options can change, so compare them with `plugin.toml`; if the two differ, that file is right.

| InkyPi | Inkberry | Settings |
|---|---|---|
| `calendar` | `calendar`, built in | each of `calendarURLs[]` goes into `calendars` of the plan. Ask the user for their names, because InkyPi has none. `settings.calendar` is the list of these names. `viewMode`: `dayGridMonth` and `dayGrid` become `show = "month"`, the others `"list"` |
| `weather` | `weather`, built in | `latitude` and `longitude` become `place`, with the name of the town and its time zone. `units`: `imperial` becomes `imperial = true`. Without a key, also if InkyPi had one |
| `todo_list` | `tasks`, built in | a screen for each list: `list-title[]` is its `name`, and each line of the same entry in `list[]` one of its `tasks`. Cut none off: one with more than 80 letters becomes two, and the user hears of it |
| `image_upload`, `image_folder` | `photos`, built in | the pictures are in `imageFiles[]` or in `folder_path` on the board. Copy them to the computer of the user, who adds them on the phone page of Photos, at most 50 |
| `countdown` | `countdown` | `title`, `date` |
| `year_progress` | `progress` | none |
| `rss` | `feed` | `feedUrl` becomes `address`. `title` becomes the `name` of the screen |
| `image_url` | `image-address` | `url` becomes `address` |
| `image_album` | `immich` | `url` becomes `address`, `album` stays, the key `IMMICH_KEY` becomes `key` |
| `newspaper` | `front-page` | `newspaperSlug` in small letters becomes `paper`, if it is one of the options. If not, ask the user for another paper |
| `github`, `githubType` is `contributions` | `github` | `githubUsername` becomes `user`, the key `GITHUB_SECRET` becomes `token` |
| `github` with `stars` or `sponsors` | none | make it |
| `comic`, `comic` is `XKCD` | `xkcd` | none |
| `comic` with another one | none | make it. The address of its feed is in `comic_parser.py` |
| `apod` | `picture-of-the-day` | `from = "nasa"`, if the plugin has this setting. Without a key |
| `wpotd` | `picture-of-the-day` | `from = "commons"`. If the plugin does not have this setting, make it |
| `unsplash` | `wallpaper` | `search_query` becomes the nearest `theme`. If none is near, make it |
| `ai_image` | `ai-image` | `textPrompt` becomes `words`, `service = "openai"`, the key `OPEN_AI_SECRET` becomes the secret for OpenAI. Leave `model` out: the old ones are switched off |
| `ai_text` | `ai-text` | `textPrompt` becomes `words` with `what = "own"`, `service = "openai"`, the key `OPEN_AI_SECRET` becomes the secret for OpenAI. `title` becomes the `name` of the screen |
| `clock` | none | a page that changes each minute would flash all day. Offer `world-clock` if the user wants the time of other towns |
| `screenshot` | none | the board has no browser. If another computer can draw the page as a picture, `image-address` shows it |

## Plugins by others

From the [list of InkyPi](https://github.com/fatihak/InkyPi/wiki/3rd-Party-Plugins), by the id, which is the name of the folder. Somebody may have changed a plugin since, so look at the settings that `show` prints. "Make it" means: no plugin shows the same yet, but look in the store once more.

| InkyPi | Inkberry | Settings |
|---|---|---|
| `adguard_home` | `dns-blocker` | `service = "adguard"`, `host` becomes `address`, `username` becomes `user`, `password` stays |
| `pihole` | `dns-blocker` | `service = "pi-hole"`, `piholeUrl` becomes `address`, the key `PIHOLE_PASSWORD` becomes `password` |
| `immich` | `immich` | `url` becomes `address`, `album` stays, `showCaptions` becomes `caption`, the key `IMMICH_KEY` becomes `key` |
| `inky_gallery` | `photos`, built in | like `image_folder` above |
| `now_playing` | `media-server` | `server = "navidrome"`, `playing = true`, `url` becomes `address`, the keys `SUBSONIC_USER` and `SUBSONIC_PASS` become `user` and `password` |
| `stock_tracker`, `stocktracker`, `stock_carousel` | `stocks` | `symbols` or `tickers` become `symbols`. It needs a key that InkyPi did not need: tell the user where to get it, by `help` in its `plugin.toml` |
| `stock_heatmap` | none | make it. It shows the user's own account at Trading 212 |
| `live_tennis` | `tennis` | `api_key` becomes `key`, `tour` the nearest `tour`, `player_filter` becomes `player-1` and `player-2` |
| `subway_departures`, `lta_bus_arrival` | `transit` | ask for the name of the stop: InkyPi has only its number. If `transit` does not find the stop, make it |
| `mini_weather`, `duo_weather` | `weather`, built in | like `weather` above |
| `simple_calendar`, `duo_calendar`, `today` | `calendar`, built in | `show = "month"`. Without calendars it is a plain month |
| `seniorDashboard_allDay` | `today`, built in | `calendarURLs[]` like `calendar` above, `latitude` and `longitude` like `weather`, `temperatureUnit` becomes `imperial` |
| `flow_progress` | `progress` | none |
| `days_without_bugs` | `days-without` | `title` and `startDate` become `title` and `date`, if the user enters the day. If it comes from YouTrack or Jira, make it |
| `inky_message` | `note`, built in | `message`, without its formatting, becomes `message` of the plan |
| `nasa_apod` | `picture-of-the-day` | like `apod` above |
| `ai_image_multiverse`, `clipcloud_image` | `ai-image` | `textPrompt`, `prompt` or `promptList` become `words`. Take the `service` for which the user has a key; if there is none, tell the user where to get one |
| `node-red`, `noderedpush` | `own-json`, `inbox` or `image-address` | look at what Node-RED sends: values, messages or a picture. The user has to change the flow there |
| `pc_stats` | `computer` | the other computer needs Glances in place of the program from this plugin |
| `sensor_quote` | `sensors`, or make it | look at where the values come from |
| `briefing`, `news_briefing` | `image-address` | if the service gives the page as a picture; its address is in the Python file. If not, make it |
| `trello_list` | none | make it. `trelloListID`, the keys `TRELLO_API_KEY` and `TRELLO_API_TOKEN` |
| `steam_charts`, `emoji_mood`, `newspaper_poster`, `isolarcloud`, `synology_photos`, `blood_sugar` | none | make it, if the service can be asked as `inkberry-plugin` describes |
| `literature_clock` | none | a page that changes each minute would flash all day. Offer `quotes` |
| `strava_summary`, `netatmo` | none | they sign in to an account on a page of the service, which Inkberry cannot do. With Netatmo, the forecast is in `weather` |
| `hardwarebuttons` | none needed | Inkberry has the buttons of the panel. Their roles are under **Settings** on the phone |
| `pluginmanager` | none needed | **Plugins**, **More plugins** on the phone |
