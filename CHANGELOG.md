# Changes

## 0.2.0

A store of plugins on the phone, plugins that can ask any web service, and many more panels. Still a beta.

**The store of plugins**

- **More plugins** on the phone shows all of them with a picture, what they may do and whether they need a key. One press on **Install** brings one to your panel. Only a device at home or an address of yours still needs a tick first
- All of them live in a repository of their own, [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins), with a gallery. Authors bring theirs by a pull request or only by its link, and a check answers by itself
- What is in it:
  - Calendar and time: countdown, progress of the year, on this day, moon
  - News and reading: news from a feed, rocket launches, word of the day, quotes, xkcd
  - Travel: departures in Norway
  - Money: stocks, crypto, exchange rates, the price of electricity
  - Sport: football
  - Pictures: from space, the picture of the day, your photos from Immich, a picture from any address
  - Home and work: Home Assistant, Pi-hole and AdGuard Home, air quality, Todoist, GitHub
- For those who make plugins: `inkberry catalog` draws the picture for the list and checks a plugin as the store does. The guides and the skill for AI assistants have moved there, too: `npx skills add v-murygin/inkberry-plugins`

**Everything else**

- Plugins can connect any web service: a small script in JavaScript or Python asks with a key, with POST or several times in a row, and Inkberry sends the requests, only to the sites that the plugin names. [How to write one](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md)
- Plugins can show pictures from the network, and ask an address that you enter, also at home
- Keys and passwords for services: entered on the page of the plugin and never shown again
- `inkberry load` tries the requests of a plugin and records a sample
- Python for these scripts is a beta and has only a part of the language. The old Zero W runs no scripts
- The commands of 123 panels by Pimoroni and Waveshare, from 1" to 13.3". Only the Inky Impression 7.3" (Spectra 6) has been tried, the others are **untested**
- Four new sets of colours: black and white with red, with yellow or with both, and seven colours
- The installer asks for the size of the panel first
- Weather is whole on upright panels that are shorter than 480×800, such as 4.2" and 13.3"
- [Panels, cases and frames](https://github.com/v-murygin/inkberry/blob/main/docs/hardware/README.md): where to buy each panel, what to print and which ready-made frame takes it

Tried on a Raspberry Pi Zero 2 W with an Inky Impression 7.3" (Spectra 6): the update from 0.1.0, and on the same board, with a virtual panel, the plugins for space, a feed and departures. **Not tried yet:** the store and the other new plugins on a real board, every other panel and board, Home Assistant from a real board, and entering a key on a real phone. Please tell how it went.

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
