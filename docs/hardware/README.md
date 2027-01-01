# Hardware: panels, cases and frames

For everybody who has an e-ink panel or wants to buy one: what Inkberry draws on, where to get it, what to print and which frame takes it.

> [!IMPORTANT]
> **Only the Inky Impression 7.3" with six colours has been tried with Inkberry.** The commands of all other panels are compared with the maker's own driver, byte by byte, but nobody has seen them on glass yet. The models and frames come from what their authors and makers write; nobody has printed them for this page. If you try something, please [tell us](https://github.com/v-murygin/inkberry/issues/new/choose), also if all went well.

## In three steps

1. **The panel.** Do you have one? Find its size [below](#all-sizes) and compare the back with "Which one is it" on its page. Do you want to buy one? See [Which panel to buy](#which-panel-to-buy).
2. **The board.** See [Which Raspberry Pi](#which-raspberry-pi).
3. **The case or the frame.** The page of your panel lists models to print, with what fits what, and says which ready-made frame takes it. Read [Before you print](#before-you-print) and [frames.md](frames.md) first.

Then follow [Install Inkberry](../install.md). An Inky usually says itself which panel it is. For any other, and for some of the first pHAT and wHAT boards, the installer asks for its size and shows the names that you find here.

## Which panel to buy

- **The safe choice** is the [Inky Impression 7.3"](inky.md#73): the only panel that has been tried. It has six colours, four buttons and needs no wiring.
- **800×480 or larger.** The pages of Inkberry are made for 800×480, lying or upright, and 1600×1200. They shrink or grow for other sizes. **Expect them to stay readable down to about 400×300.** Below that the text of most pages becomes too small; such a panel is for your own [plugin](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/first-plugin.md) with few, large words.
- **Colours cost time.** By the makers' figures black and white takes 2 to 5 seconds on most panels, three and four colours 12 to 27, six colours 12 to 34, seven colours 30 to 40. A colour panel flashes while it draws. Photos need six or seven colours, or many greys, which Inkberry does not draw yet.
- **HAT or module, not "raw".** Waveshare sells most sizes twice: with a driver board, and as bare glass without one. You need the first, or a separate [e-Paper Driver HAT](https://www.waveshare.com/wiki/e-Paper_Driver_HAT).
- **Buttons** are on every Inky Impression and on the black and white Waveshare 2.7". All others are operated from the phone.

Shops change. "Sold" and "sold out" are what the maker's shop said at the end of December 2026.

## Which Raspberry Pi

| Board | With Inkberry |
|---|---|
| [Zero 2 W](https://www.raspberrypi.com/products/raspberry-pi-zero-2-w/) | Recommended: small, quick enough, and most cases are made for it. Buy it **with header pins** (Zero 2 WH), or you have to solder them. |
| [3 A+](https://www.raspberrypi.com/products/raspberry-pi-3-model-a-plus/), [3 B+](https://www.raspberrypi.com/products/raspberry-pi-3-model-b-plus/), [4 B](https://www.raspberrypi.com/products/raspberry-pi-4-model-b/), [5](https://www.raspberrypi.com/products/raspberry-pi-5/) | Should work, not tried. They are thicker, so look whether the case is made for them. |
| [Zero W](https://www.raspberrypi.com/products/raspberry-pi-zero-w/), the first one | Should work, not tried. Plugins with a script do not run on it. |
| Pico, ESP32 | No. Inkberry is a program for Linux. |

## All sizes

The size leads to the names for `--panel`, shop links, dimensions, cases and frames.

| Size | Maker | Pixels | Sold | No longer made or not in the shop |
|---|---|---|---|---|
| [13.3"](inky.md#133) | Inky | 1600×1200 | six colours | – |
| [13.3"](waveshare-large.md#133) | Waveshare | 1600×1200, 960×680 | black and white, six colours | with red |
| [10.85"](waveshare-large.md#1085) | Waveshare | 1360×480 | black and white, with yellow and red | – |
| [10.2"](waveshare-large.md#102) | Waveshare | 960×640 | with yellow and red | – |
| [9.7"](waveshare-large.md#97) | Waveshare | 1120×784 | six colours | – |
| [8.14"](waveshare-large.md#814) | Waveshare | 1024×576 | six colours | – |
| [7.5"](waveshare-large.md#75) | Waveshare | 1024×600, 880×528, 800×480, 640×384 | black and white, with red, with yellow and red, six colours | with yellow |
| [7.3"](inky.md#73) | Inky | 800×480 | six colours | seven colours |
| [7.3"](waveshare-large.md#photopainter) | PhotoPainter | 800×480 | six colours | – |
| [7.3"](waveshare-large.md#73) | Waveshare | 800×480 | six colours | with yellow and red, seven colours |
| [7.09"](waveshare-large.md#709) | Waveshare | 1600×1200 | six colours | – |
| [5.83"](waveshare-medium.md#583) | Waveshare | 648×480, 600×448 | black and white, with yellow and red | with red, with yellow |
| [5.79"](waveshare-medium.md#579) | Waveshare | 792×272 | black and white, with red, with yellow and red | – |
| [5.7"](inky.md#57) | Inky | 600×448 | – | seven colours |
| [5.65"](waveshare-medium.md#565) | Waveshare | 600×448 | – | seven colours |
| [5"](waveshare-medium.md#5) | Waveshare | 960×552 | black and white (sold out) | – |
| [4.37"](waveshare-medium.md#437) | Waveshare | 512×368 | with yellow and red (sold out) | – |
| [4.26"](waveshare-medium.md#426) | Waveshare | 800×480 | black and white, with yellow and red | – |
| [4.2"](inky.md#42-what) | Inky | 400×300 | with yellow and red (sold out) | black and white, with red, with yellow |
| [4.2"](waveshare-medium.md#42) | Waveshare | 400×300 | black and white, with red, with yellow and red | with yellow |
| [4.01"](waveshare-medium.md#401) | Waveshare | 640×400 | – | seven colours |
| [4"](inky.md#4) | Inky | 640×400, 600×400 | six colours | seven colours |
| [4"](waveshare-medium.md#4) | Waveshare | 600×400 | – | six colours |
| [3.97"](waveshare-medium.md#397) | Waveshare | 800×480 | black and white, with yellow and red | – |
| [3.7"](waveshare-medium.md#37) | Waveshare | 480×280, 416×240 | black and white; with yellow and red is sold out | – |
| [3.6"](waveshare-medium.md#36) | Waveshare | 600×400 | six colours | – |
| [3.52"](waveshare-medium.md#352) | Waveshare | 360×240 | black and white, with red | – |
| [3.5"](waveshare-medium.md#35) | Waveshare | 384×184 | with yellow and red | – |
| [3"](waveshare-small.md#3) | Waveshare | 400×168 | with yellow and red (sold out) | – |
| [2.9"](waveshare-small.md#29) | Waveshare | 296×128 | black and white, with red, with yellow and red | with yellow |
| [2.7"](waveshare-small.md#27) | Waveshare | 264×176 | black and white; with red is sold out | – |
| [2.66"](waveshare-small.md#266) | Waveshare | 360×184, 296×152 | black and white, with red, with yellow and red | – |
| [2.36"](waveshare-small.md#236) | Waveshare | 296×168 | with yellow and red | – |
| [2.15"](waveshare-small.md#215) | Waveshare | 296×160 | with red, with yellow and red | – |
| [2.13"](inky.md#213-phat) | Inky | 250×122, 212×104 | with yellow and red (sold out) | black and white, with red, with yellow |
| [2.13"](waveshare-small.md#213) | Waveshare | 250×122, 212×104 | black and white, with red, with yellow and red | with yellow |
| [1.64"](waveshare-small.md#164) | Waveshare | 168×168 | with yellow and red | – |
| [1.54"](waveshare-small.md#154) | Waveshare | 240×240, 200×200, 152×152 | black and white, with red, with yellow and red, six colours | with yellow |
| [1.22"](waveshare-small.md#122) | Waveshare | 192×176 | black and white | – |
| [1.02"](waveshare-small.md#102) | Waveshare | 128×80 | – | black and white |

## Set it up without harm

- **Connect it without power.** Push a HAT firmly onto all 40 pins. Do not press on the glass, it is thin.
- **The flat cable breaks easily.** Do not bend it sharply, not towards the picture and not again and again. Leave room for it in a case.
- **The switch for the bus** must stand on **4-line SPI**. Boards call it BS or "Interface Config". On most the position is marked "0" or "4-line", on the e-Paper Driver HAT (B) it is "B"; where it is the other way round, the page of the size says so.
- **"Display Config"** is a second switch, only on the e-Paper Driver HAT without (B). It must fit the panel: A or B, as the page of the size says.
- **VCC goes to 3.3 volts, never to 5.** If you connect a board with loose wires, take pin 1. The signal pins of a Raspberry Pi work with 3.3 volts only. Where a manual by Waveshare asks for 5 volts, it means other computers.
- **Do not cut the power while the panel flashes.** Inkberry switches the high voltage off after each picture, as the makers ask, and this has to run to its end.
- **Indoors only,** and not in direct sunlight.
- **Give it a rest.** Waveshare asks for at least 180 seconds between two pictures and for a new one at least every 24 hours. Inkberry keeps the first by itself, except for a press or a changed setting. For the second, show something that changes daily, such as Today or the weather, not only one note for weeks.
- **Before you put it away,** let it draw a white page. Keep it dry, dark and below 30 °C.
- **Cold makes it slow.** Most panels work from 0 to 40 or 50 °C.

### Panels with a cable instead of a HAT

A "module" by Waveshare comes with a cable of loose plugs. Connect it to these pins, without power. [pinout.xyz](https://pinout.xyz) shows where they are.

| Panel | Raspberry Pi | Pin on the header |
|---|---|---|
| VCC | 3.3 V | 1 |
| GND | GND | 6 |
| DIN | GPIO 10 | 19 |
| CLK | GPIO 11 | 23 |
| CS, or CS_M | GPIO 8 | 24 |
| CS_S, only on panels with two controllers | GPIO 7 | 26 |
| DC | GPIO 25 | 22 |
| RST | GPIO 17 | 11 |
| BUSY | GPIO 24 | 18 |
| PWR, if there is one | GPIO 18 | 12 |

Some manuals ask you to change `config.txt` or to switch SPI off for the maker's own example. Do not do that for Inkberry: its installer sets what it needs.

## Before you print

- **"HAT" or bare glass?** A case for one seldom takes the other. The tables say it if the author does.
- **Same inches, other size.** The Inky Impression 7.3" of 2025 has a larger board than the first one, 174 × 123 instead of 170 × 111 mm, and since November 2025 its buttons are on the back. A Waveshare 7.3" has the same glass as both, but no board behind it: its driver board is a separate one on a flat cable.
- **"Yes" in the tables** means that the author names this panel. **"Probably"** means that the sizes match, and **"Unclear"** that something important is not said. Look at the pictures and the comments, and print a thin first layer or the front alone to try it on.
- **Never force it.** Screws that are too long or too tight break the glass.
- **Batteries:** check plus and minus of a LiPo cell with a meter before you plug it in. Not every maker uses the same order.
- **Licence:** NC means that you must not sell prints, ND that you must not share changed versions.

## Nothing fits?

- **A picture frame** with a mat is the simplest case. See [frames.md](frames.md).
- **Make an insert:** a flat plate as large as the frame's glass, with an opening as large as the picture. The page of your panel has the sizes. Measure your panel before you cut: the edges beside the picture are seldom equal.
- **Change a model** for a panel of the same glass, if its licence allows it. The 7.3" and 7.5" by Waveshare and both Inky 7.3" have glass of 170.2 × 111.2 mm; the boards behind it differ.

## What does not work

| Panel | Why |
|---|---|
| Waveshare boards with an IT8951 controller, such as 6", 7.8", 10.3", and black and white in 9.7" and 13.3" (the 13.3" with a board named IT8951; the 13.3" K works) | They speak another language, keep the picture in a memory of their own and need a voltage that is printed on each single panel. |
| Waveshare 12.48" | It is four panels in one, each with its own controller and pins. |
| Good Display GDEM075F52 | No driver was found with which its commands could be compared, and it needs an adapter board. |
| SpotPear 7.5" | Which panel it holds is not said. It may be one by Waveshare. |
| Spectra 6 of 25.3" and 28.5" | They need a driver board of their own. |
| Inky Frame, and frames with an ESP32 | They have no Linux. |

Inkberry draws black and white on panels that also know four greys, and it refreshes the whole panel, not parts of it. Your panel is not here? [Add it](../../CONTRIBUTING.md#add-a-panel) or [ask for it](https://github.com/v-murygin/inkberry/issues/new/choose).
