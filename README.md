# Inkberry

[![Checks](https://github.com/v-murygin/inkberry/actions/workflows/verify.yml/badge.svg)](https://github.com/v-murygin/inkberry/actions/workflows/verify.yml)
[![MIT licence](https://img.shields.io/badge/licence-MIT-2b5fb8)](LICENSE)
[![Sponsor](https://img.shields.io/badge/sponsor-%E2%9D%A4-a32217)](https://github.com/sponsors/v-murygin)

![An e-ink panel in a dark frame on a wall. It shows the date, rain from 12:00 to 20:00, and the appointments of today and tomorrow](docs/images/today.png)

## About Inkberry

Inkberry turns an e-ink panel and a Raspberry Pi into a quiet picture on the wall: your day, the weather, the family calendar, photos. You set it up from your phone. It is open source, small and quick, and needs no account and no cloud.

**Features**

- **Easy on the eyes:** like paper, without a glow, a sound or a notification.
- **Set up from a phone:** point the camera at the code on the panel, then choose plugins and their hours. There is no app to install.
- **Buttons that answer:** go to the next plugin, look at tomorrow or tick off a task on the frame itself. A panel without buttons is operated from the phone.
- **Three looks and [11 languages](docs/translating.md),** on a panel that hangs lying or upright.
- **Quick:** a Raspberry Pi Zero 2 W prepares a picture in about 0.2 seconds. The panel then needs 10 to 20 seconds to show it.
- **Keeps going:** without the internet the last data stay, and one broken plugin does not stop the others.
- **Works with your AI assistant:** say "put the weather on the panel", "write: back at six". [One line installs the skill](docs/control.md#with-an-ai-assistant) for Claude Code, Codex, Cursor and others.
- **Private:** the board asks only [the services that you use](docs/phone.md#whom-the-board-asks). At every plugin by somebody else you see what it may do, before you install it.

## From any phone or computer

![Three phones side by side: the panel with its buttons, the settings of the weather, and the schedule of a day](docs/images/site-phones.jpg)

Inkberry has no app: its pages open in the browser of an iPhone, an Android phone, a tablet or a computer in your Wi-Fi. Several people can use it at the same time, and each phone signs in once.

| The panel, live and with its buttons | The plugins on their shelf |
|---|---|
| ![The start page: the panel in its frame, with the four buttons below it](docs/images/site-panel.jpg) | ![The page Plugins: pictures of Today, Weather and Calendar on a shelf](docs/images/site-plugins.jpg) |

## Plugins

- **Today:** the date, the weather until the evening and what comes next
- **Weather:** the temperature now, when rain comes, the next days, the air with pollen, and the wind
- **Calendar:** a list or a month, from Google, Apple, Outlook or any iCal link, from a service with a password such as iCloud or Nextcloud, from a file, and public and school holidays
- **Photos:** your own, moved and scaled on the phone until they fit the frame
- **Tasks:** a list that everybody at home can edit, ticked off with a button
- **Note:** a few words that are on the panel as soon as you send them

These six are always there. **Many more are one press away:** news, departures, launches of rockets, prices, sport, the smart home. On the phone, open **Plugins** and **More plugins**, find what you like and press **Install**. Each card shows a picture, and "What it may do" says what it asks for and whether it needs a key. You can also [look at all of them on GitHub](https://github.com/v-murygin/inkberry-plugins).

<details>
<summary><b>See the plugins</b> (scroll sideways)</summary>
<br>
<pre><img src="docs/images/evening.png" width="560" alt="Today in the evening, in the look Colour fields"> <img src="docs/images/weather.png" width="560" alt="The weather hour by hour, in the look Departure board"> <img src="docs/images/calendar.png" width="560" alt="A list of events, in the look Tear-off calendar"> <img src="docs/images/month.png" width="560" alt="A month with its events"> <img src="docs/images/photo.png" width="560" alt="A photo of a hot spring in the six colours of the panel"> <img src="docs/images/tasks.png" width="560" alt="A list of tasks, the first one written large"> <img src="docs/images/note.png" width="560" alt="A note: Soup is in the fridge. Back at eight!"></pre>
</details>

A plugin that is not in the list can be installed by a link to GitHub, GitLab or Codeberg, or from a ZIP file.

> [!TIP]
> **Inkberry is open to your plugins.** All you need is HTML and CSS, and you can try everything on a computer, without a panel.
>
> - [Write a plugin](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/first-plugin.md), step by step
> - [Let an AI assistant write it](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/assistants.md), with a ready skill: `npx skills add v-murygin/inkberry-plugins`
> - [Share it](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/share.md): bring it into the list that every Inkberry shows, or send its link

## Hardware

- **Raspberry Pi:** 5, 4, 3 or Zero 2 W, with the 64-bit Raspberry Pi OS. Inkberry is developed on a Zero 2 W.
- **E-ink panel:** [Inky Impression 7.3"](https://shop.pimoroni.com/products/inky-impression) by Pimoroni, with six colours (Spectra 6) and four buttons. This one is tried every day.
- **MicroSD card** of 8 GB or more
- A picture frame or a printed case, if you like

Inkberry also has the commands of **over 100 other panels** by Pimoroni and Waveshare, from 1" to 13.3". They follow the makers' own drivers, but nobody has tried them yet.

**[Panels, cases and frames](docs/hardware/README.md)** says for each of them where to buy it, which models there are to print, which ready-made frame takes it and what to look out for.

**Not tested yet**

- Raspberry Pi Zero W, the first one. Plugins with a script do not run on it.
- Raspberry Pi 3, 4 and 5
- All panels but the Inky Impression 7.3" with six colours. The pages are made for 800×480 and larger.
- The pages on a real Android phone

Do you have one of these? Please [tell us how it went](https://github.com/v-murygin/inkberry/issues/new/choose).

## Installation

> [!NOTE]
> Inkberry is a beta. It runs every day on the panel of its author, and you may be among the first to install it. Please [say](https://github.com/v-murygin/inkberry/issues/new/choose) what went well and what did not.

1. Write **Raspberry Pi OS Lite (64-bit)** to the card with [Raspberry Pi Imager](https://www.raspberrypi.com/software/). In its settings, enter your Wi-Fi and turn on SSH.
2. Connect to the board. Put your user name for `me` and the name of the board for `inkberry`:
    ```sh
    ssh me@inkberry.local
    ```
3. Install Inkberry:
    ```sh
    curl -fsSL https://github.com/v-murygin/inkberry/releases/latest/download/install.sh | sudo sh
    ```
4. Restart when it asks for it, then point the camera of your phone at the code on the panel.

**To update,** open Settings, About on the phone and press "Update", or repeat step 3: your settings stay. **To remove it,** see [docs/install.md](docs/install.md#remove), which also explains each step and helps when something fails.

**Without a Raspberry Pi** you can try it in a browser, with a virtual panel and its buttons:

```sh
cargo run -p inkberry -- dev crates/inkberry/starter/list.toml   # then open http://localhost:8080
```

## Documentation

- [Install](docs/install.md): the card, the installer, updates, problems
- [Move to Inkberry](docs/move.md): bring your plugins and settings from another program, such as InkyPi, with an AI assistant
- [Use it from the phone](docs/phone.md): plugins, hours, photos, privacy
- [Control it from a computer](docs/control.md): with an AI assistant, in a terminal or from your own program
- [Choose, write and share plugins](https://github.com/v-murygin/inkberry-plugins): a repository of their own, with guides
- [What a plugin can use](docs/plugins/): the reference and the looks
- [Translate](docs/translating.md): improve a text or add a language, without programming
- [How it works](docs/design.md): the parts of the program and why they are so

## Contributing

Ideas, corrections and translations are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how to begin. New plugins go to [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins). Please report a security hole privately, as [SECURITY.md](SECURITY.md) says.

## Sponsoring

Inkberry is free. If it hangs on your wall and you like it, please consider supporting its development:

[**Sponsor Inkberry on GitHub**](https://github.com/sponsors/v-murygin)

## Licence

[MIT](LICENSE). Fonts, sample photos and other parts by third parties have their own licences: see [Attribution](docs/attribution.md).
