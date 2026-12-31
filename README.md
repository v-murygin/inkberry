# Inkberry

A light dashboard for e-ink panels on a Raspberry Pi. One program on the board fetches the data, draws the picture, drives the panel and serves the pages on which you set it up from a phone.

![Ten pictures for a panel, each lying and below it upright: the day in the morning, the day in the evening, the weather in Berlin, a list of events, a month, two notes, a list of tasks and two photos](docs/plugins.png)

The program has drawn these pictures itself, from its samples. `tools/pictures update` makes the file anew. The photos have the colours of the inks as others have measured them; the rest has pure colours, which are softer on a real panel.

**Status:** early development, not released yet. You can already [try it in a browser](#try-it-without-a-board) or [on a board](docs/install.md#before-the-first-release).

## What it does

- **Today, Weather and Calendar:** the rest of the day, the next hours and days, a list or a month of events. Calendars come from the iCal links of Google, Apple, Outlook and others.
- **Photos, Tasks and Note:** photos from the phone, which you can move and scale in a frame with the shape of the panel; a list to tick off, on the phone or with a button; and a message that is on the panel at once.
- **Plugins by other people:** paste a link to GitHub, GitLab or Codeberg, take a ZIP file, or choose one from the list. You see what a plugin may do before you install it, and update or delete it in the same place.
- **Three looks and eleven languages**, on a panel that hangs lying or upright.
- **Set up from a phone:** open the code on the panel, then choose plugins, their order and their hours. No account and no app.
- **Buttons:** the first one goes on to the next plugin, the others do what the plugin offers, such as "Tomorrow". The light answers at once. Without buttons, the phone has them all.
- **Light enough for a small board:** a Raspberry Pi Zero 2 W prepares a picture in about 0.2 seconds. The panel itself then needs 10 to 19 seconds to show it.
- **Keeps going:** without the internet the last data stay, and a plugin that hangs or fails does not stop the others.

## Boards and panels

| Board | |
|---|---|
| Raspberry Pi Zero 2 W, 64-bit system | tried |
| Newer boards | should work, not tried |
| The old Zero W | not tried; plugins with code do not run on it |

| Panel | Buttons | |
|---|---|---|
| Inky Impression 7.3", Spectra 6 | 4 | tried; it is found by itself |
| Waveshare 7.3" E, Spectra 6 | none | not tried |
| Waveshare 7.5" V2, black and white | none | not tried |

The Waveshare panels follow the maker's own driver, but nobody has tried them on a real one yet. If you have one, or another board, please open an issue "Report on a panel" and say how it went.

## Install

[docs/install.md](docs/install.md) goes from an empty memory card to the first picture. The installer is ready but **not released yet**; the same page says how to try it before.

## Try it without a board

On a Mac or Linux with [rustup](https://rustup.rs/) and a C compiler:

```sh
cargo run -p inkberry -- dev crates/inkberry/starter/list.toml   # then open http://localhost:8080
```

The page shows a virtual panel with its buttons, and switches for its size, colours, look, language, time and data. For your own calendars, copy the list and the folder `card` beside it to a place outside this repository and add their iCal links, as the comment in the list shows. Whoever has such a link can read the calendar.

## Write a plugin

A plugin is a folder with a `plugin.toml` and a template in HTML and CSS; a script in JavaScript is optional. With `inkberry` for `cargo run -p inkberry --`:

```sh
inkberry new rates      # makes the folder of a small plugin that works
inkberry dev rates      # shows it in the browser; a saved file is redrawn within about a second
inkberry check rates    # draws it in its looks, in every size, palette and language, and lists what is wrong
inkberry render rates   # writes the same pictures to pictures/
```

[docs/plugins.md](docs/plugins.md) goes from the first plugin to scripts and to the board, and [docs/themes.md](docs/themes.md) lists the parts that follow the look the user has chosen. The folder [examples](examples/) has two finished ones. For AI assistants there is a skill that ends with a plugin that others can install: [docs/plugins-for-assistants.md](docs/plugins-for-assistants.md) says how to get it.

Others install your plugin by the link of its Git repository, and [it can get into the list](docs/plugins.md#give-it-to-others) that every Inkberry shows. A plugin can do only what its page says before it is installed; [SECURITY.md](SECURITY.md) says what this holds back and what not.

## Languages

English, German, Spanish, French, Italian, Dutch, Polish, Portuguese (Brazil), Russian, Turkish and Chinese (simplified), on the panel and on the phone. All but English and Russian are new and have not been read by somebody who speaks them every day, so corrections are very welcome. [docs/translating.md](docs/translating.md) says how to improve a text or add a language; you need no Rust.

## Privacy

What you enter stays on the board: there is no account, no server of ours and no statistics. The board asks only the services that you use, such as Open-Meteo for the weather or GitHub for a plugin, and [docs/phone.md](docs/phone.md#whom-the-board-asks) lists them all with what each one learns.

## Contribute

[CONTRIBUTING.md](CONTRIBUTING.md) says how to set up, test and send a change, add a language or a panel. Report a security hole privately, as [SECURITY.md](SECURITY.md) says. How the program works, and why, stands in [docs/design.md](docs/design.md), and how a release is made in [docs/release.md](docs/release.md).

## Licence

[MIT](LICENSE). The parts below keep their own licences.

## Third-party parts

- The font [Inter](https://rsms.me/inter/) 4.001 is part of the program, under the SIL Open Font License 1.1: see [fonts/OFL.txt](fonts/OFL.txt).
- The fonts [Rubik](https://github.com/googlefonts/rubik) 2.300, [Bitter](https://github.com/solmatas/BitterPro) 3.021 and [Sofia Sans Extra Condensed](https://github.com/lettersoup/Sofia-Sans) 4.101, one for each theme, under the same licence: see [OFL-Rubik.txt](fonts/OFL-Rubik.txt), [OFL-Bitter.txt](fonts/OFL-Bitter.txt) and [OFL-SofiaSansExtraCondensed.txt](fonts/OFL-SofiaSansExtraCondensed.txt).
- The font [Noto Sans SC](https://github.com/notofonts/noto-cjk) 2.004, cut down to simplified Chinese, under the same licence: see [OFL-NotoSansSC.txt](fonts/OFL-NotoSansSC.txt).
- The fonts [Onest](https://github.com/googlefonts/onest) and [Sofia Sans](https://github.com/lettersoup/Sofia-Sans) for the phone pages, cut down to Latin and Cyrillic, under the same licence: see [onest-license.txt](crates/inkberry/pages/fonts/onest-license.txt) and [sofia-license.txt](crates/inkberry/pages/fonts/sofia-license.txt).
- Weather data by [Open-Meteo.com](https://open-meteo.com/), also in the recorded sample. Its search for places, and the recorded answer in the tests, use names of [GeoNames](https://www.geonames.org/). Both are under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Only when someone presses "Find my place", the board asks [GeoJS](https://www.geojs.io/) where its address in the internet is. This product includes GeoLite Data created by MaxMind, available from https://www.maxmind.com.
- The commands in [panels/inky-impression-7.3-e673.toml](panels/inky-impression-7.3-e673.toml), their order, the traces of this panel in [tests/traces/](tests/traces/) and the colours for the photo profile "Light, pale" come from Pimoroni's [inky](https://github.com/pimoroni/inky) 2.8.0, MIT licence, copyright (c) 2018 Pimoroni Ltd.
- The measured colours of the Spectra 6 panels are the mean of measurements by others, all under the MIT licence: two from OpenDisplay's [epaper-dithering](https://github.com/OpenDisplay/epaper-dithering), copyright (c) 2026 OpenDisplay.org, and one from [esp32-photoframe](https://github.com/aitjcize/esp32-photoframe), copyright (c) 2025 Wei-Ning Huang (AZ). See [epaper-dithering.txt](packaging/licences/epaper-dithering.txt) and [esp32-photoframe.txt](packaging/licences/esp32-photoframe.txt).
- The commands for the two Waveshare panels, their order and their traces come from the Python drivers in Waveshare's [e-Paper](https://github.com/waveshareteam/e-Paper), by the Waveshare team, with the text of the MIT licence in the files: see [waveshare.txt](packaging/licences/waveshare.txt).
- The names that Windows gives to time zones, and the day on which a week begins in each region, come from [Unicode CLDR](https://cldr.unicode.org/) 48, under the Unicode licence: see [unicode.txt](packaging/licences/unicode.txt).
- The [IANA time zone database](https://www.iana.org/time-zones), in the public domain, is part of the program through the crate `jiff-tzdb`.
- The two sample photos of the plugin Photos, both in the public domain and made smaller: [Grand Prismatic Spring](https://www.flickr.com/photos/yellowstonenps/55461797223/) by the National Park Service, Jacob W. Frank, and a part of [Hot Air Balloon Jubilee Festival, Decatur, Alabama](https://www.loc.gov/item/2010640756/) from Carol M. Highsmith's America, Library of Congress. See [sources.txt](plugins/photos/samples/sources.txt).
- The Rust crates in `Cargo.lock`. `tools/release` writes the list of those in the program, with their licences, into `THIRD-PARTY.txt` of each release.
