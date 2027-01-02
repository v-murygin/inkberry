# Changes

## 0.3.0

AI assistants can control the panel. Still a beta.

**Ask your assistant**

- Claude Code, Codex, Cursor and others that can run commands now do what you say: "Write on the panel: back at six", "We have milk", "The weather only from 6 to 10 at weekends", "Show the football table". Install the skill with `npx skills add v-murygin/inkberry --skill inkberry-panel -g`. It needs Python 3.9 and the home network of the panel
- The first time, the assistant asks you for the 8 digits on the panel, as a phone does. Your computer then stands among the phones with "(AI)" behind its name, and you remove it there
- It can do nearly everything that the pages on the phone can: show plugins and press their buttons, notes, tasks and photos, hours and settings, the store, calendars of every kind, and update, restart or switch off the board
- It never gets saved keys, links or passwords of calendars, the list of phones or the sign-in code. It asks you before it installs or deletes something, or switches the board off
- So that the panel does not flash all the time, assistants can change it five times in a row, then once in three minutes
- For scripts and Home Assistant, [docs/control.md](https://github.com/v-murygin/inkberry/blob/main/docs/control.md) names all addresses and answers

**The list of plugins**

- The cards are shorter: what a plugin may do and whether it needs a key opens at a press on "What it may do"

**Repaired**

- The page with the sign-in code could stay on the panel for good if the board got a new address while a plugin failed

Tried on a Raspberry Pi Zero 2 W with an Inky Impression 7.3" (Spectra 6): signing in, plugins and their buttons, notes, tasks, a photo, a plugin from the store, holidays, a calendar from a file, restarting the board, and the update of a trial build to this version. Claude Code and Codex were tried with a virtual panel. **Not tried yet:** switching the board off and calendars with a password by an assistant, Cursor, and a computer with Windows. Please tell how it went.

To install or update, follow [docs/install.md](https://github.com/v-murygin/inkberry/blob/main/docs/install.md).

## 0.2.1

Weather and Calendar can do much more by themselves, the store has fewer plugins that do the same, and setting one up takes less typing. Still a beta.

**Weather and Calendar**

- Weather has two more pages: the air, with the index for the next 24 hours, UV and pollen, and the wind, with gusts, pressure, humidity, visibility, sun and moon. Button B goes through all four. Pollen is there only for Europe
- The days in Weather show how much it rains, and the hours show the wind
- Calendar takes calendars with a name and a password (iCloud, Nextcloud, Fastmail, Synology, Radicale), calendars from an `.ics` file, and public and school holidays. There can be 20 instead of 10

**The store of plugins**

- New: Pollen, with your own allergies, today and the next days. For Europe it needs no key. With a free key of Atmospore it works all over the world, with one of Google in more than 65 countries
- Six plugins that many people want stand first
- Public transport has live times from local services in Norway, London, Vienna, Hong Kong and Denver, in Stockholm if you have a free account at Trafiklab, and no longer takes a stop from another town
- Quotes, facts and jokes are one plugin, and so are the pictures of the day from NASA and Wikimedia Commons
- Gone, because others do the same now: facts, jokes, from space, departures in Norway, calendars with a password, and air quality

**Setting up a plugin**

- The town of the panel already stands in the field where a plugin asks for one. A town that you type is the largest of its name, not any place that is called like it
- Settings that do not belong to the chosen service are hidden
- Above the field for a key stand what it costs, a button to the right site and the steps, as far as the service describes them

Tried on a Raspberry Pi Zero 2 W with an Inky Impression 7.3" (Spectra 6): the update from 0.2.0, and that Today is drawn with the settings from before. Pollen was tried with real keys of Google and Atmospore. **Not tried yet:** the new pages and the store on a real board; calendars of real iCloud, Nextcloud, Fastmail and Synology accounts; most other plugins with a real key. No native speaker has read the new translations. Please tell how it went.

To install or update, follow [docs/install.md](https://github.com/v-murygin/inkberry/blob/main/docs/install.md).

## 0.2.0

A store of plugins on the phone, plugins that can ask any web service, many more panels, and more that can be done from the phone. Still a beta.

**The store of plugins**

- **More plugins** on the phone shows all of them with a picture, what they may do and whether they need a key. One press on **Install** brings one to your panel. Only a device at home or an address of yours still needs a tick first
- All of them live in a repository of their own, [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins), with a gallery. Authors bring theirs by a pull request or only by its link, and a check answers by itself
- What is in it:
  - Calendar: calendars with a password (Nextcloud, iCloud), countdown, public and school holidays, name days, prayer times, a timetable, the school menu, days without, progress of the year
  - Weather and nature: warnings, your own weather station, air quality, moon, the sky tonight, tides, rivers, surf
  - News and reading: news from a feed, front pages, Hacker News, on this day, word of the day, quotes, facts, jokes, Bible verses, xkcd
  - Travel: public transport worldwide, departures in Norway, airports, aircraft overhead, world clock
  - Money: stocks, crypto, exchange rates, the price of electricity
  - Sport: football, teams of the USA, Formula 1, tennis
  - Pictures: your photos from Immich, a picture from any address, works of museums, wallpapers, the picture of the day, from space, films, and pictures made by AI
  - Home: Home Assistant, sensors, solar power, a 3D printer and its filament, UPS, Proxmox, Pi-hole and AdGuard Home, Plex, Jellyfin and Navidrome, the guest Wi-Fi as a code, messages from other programs
  - Work: Todoist, GitHub, YouTube, a table from Google Sheets, the state of a computer, the use of AI services, texts by AI, rocket launches, and your own values from any JSON
- For those who make plugins: `inkberry catalog` draws the picture for the list and checks a plugin as the store does. The guides and the skill for AI assistants have moved there, too: `npx skills add v-murygin/inkberry-plugins`

**Everything else**

- Settings, About updates Inkberry with a button. If the new version does not keep running, the one before comes back by itself. **This one update still needs the line in the terminal**, because 0.1.0 does not have the button yet
- Switch the board off or restart it under Settings
- If the panel sits loose, the phone pages stay open for phones that are signed in, and say what to do
- A panel without buttons shows the address and the code by itself when the board is switched on
- Space for a mat, in millimetres on each side, and the setup asks how the frame hangs
- A clock of 12 or 24 hours, for the panel and the phone pages, and the wind in km/h, mph or m/s in Weather
- Plugins can connect any web service: a small script in JavaScript or Python asks with a key, with POST or several times in a row, and Inkberry sends the requests, only to the sites that the plugin names. [How to write one](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md)
- Plugins can show pictures from the network, and ask an address that you enter, also at home
- Keys and passwords for services: entered on the page of the plugin and never shown again
- Devices at home that have made their certificate themselves, such as Proxmox: the page of the plugin shows its fingerprint, and you trust this one device with a button
- `inkberry load` tries the requests of a plugin and records a sample
- Python for these scripts is a beta and has only a part of the language. The old Zero W runs no scripts
- The commands of 123 panels by Pimoroni and Waveshare, from 1" to 13.3". Only the Inky Impression 7.3" (Spectra 6) has been tried, the others are **untested**
- Four new sets of colours: black and white with red, with yellow or with both, and seven colours
- The installer asks for the size of the panel first
- Weather is whole on upright panels that are shorter than 480×800, such as 4.2" and 13.3"
- [Panels, cases and frames](https://github.com/v-murygin/inkberry/blob/main/docs/hardware/README.md): where to buy each panel, what to print and which ready-made frame takes it

Tried on a Raspberry Pi Zero 2 W with an Inky Impression 7.3" (Spectra 6): the update from 0.1.0, Home Assistant, and on the same board, with a virtual panel, the plugins for space, a feed and departures. **Not tried yet:** the store and its other plugins on a real board, many of them also with a real key or device (each says so on its page), every other panel and board, the button for the update on a real board, switching off and restarting from the phone, a loose panel, a mat, and entering a key on a real phone. Please tell how it went.

To install or update, follow [docs/install.md](https://github.com/v-murygin/inkberry/blob/main/docs/install.md).

## 0.1.0

The first version for others, a beta.

- Six plugins: Today, Weather, Calendar, Photos, Tasks and Note, in three looks
- Pages for phone and computer in 11 languages: the panel live, plugins, schedule and settings
- The buttons on the frame: next, tomorrow, tick off a task
- Plugins by other people from the list, from a link or from a ZIP file, shut in while they run
- A virtual panel in the browser, for trying it and for writing plugins

Tried every day on a Raspberry Pi Zero 2 W with an Inky Impression 7.3" (Spectra 6). **Not tried yet:** Raspberry Pi 3, 4, 5 and Zero W, the two panels by Waveshare, and an Android phone. Please tell how it went.

To install or update, follow [docs/install.md](https://github.com/v-murygin/inkberry/blob/main/docs/install.md).
