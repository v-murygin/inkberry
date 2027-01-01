# Panels, cases and frames

Which e-ink panels Inkberry draws on, where to buy them, what to print for them and which picture frame takes them.

> [!IMPORTANT]
> **Only the Inky Impression 7.3" with six colours has been tried with Inkberry.** For all other panels the commands are compared with the maker's own driver, but nobody has seen them on glass yet. Cases and frames are listed by what their authors write, we have not printed them. If you try something, please [tell us](https://github.com/v-murygin/inkberry/issues/new/choose), also if all went well.

## All sizes

Choose your size. Its page has the name for `--panel`, the shop, the dimensions and the cases. Picture frames for all sizes, with inserts to print, are in [Picture frames](frames.md).

| Size | Maker | Pixels | Colours on sale |
|---|---|---|---|
| [13.3"](panels-8-to-13-inch.md#133) | Inky, Waveshare | 1600×1200, 960×680 | six colours, black and white |
| [10.85"](panels-8-to-13-inch.md#1085) | Waveshare | 1360×480 | black and white, with yellow and red |
| [10.2"](panels-8-to-13-inch.md#102) | Waveshare | 960×640 | with yellow and red |
| [9.7"](panels-8-to-13-inch.md#97) | Waveshare | 1120×784 | six colours |
| [8.14"](panels-8-to-13-inch.md#814) | Waveshare | 1024×576 | six colours |
| [7.5"](panels-7-inch.md#75) | Waveshare | 1024×600, 880×528, 800×480, 640×384 | black and white, with red, with yellow and red, six colours |
| [7.3"](panels-7-inch.md#73) | **Inky**, Waveshare, PhotoPainter | 800×480 | six colours |
| [7.09"](panels-7-inch.md#709) | Waveshare | 1600×1200 | six colours |
| [5.83"](panels-4-to-6-inch.md#583) | Waveshare | 648×480, 600×448 | black and white, with yellow and red |
| [5.79"](panels-4-to-6-inch.md#579) | Waveshare | 792×272 | black and white, with red, with yellow and red |
| [5.7"](panels-4-to-6-inch.md#57) | Inky | 600×448 | no longer made |
| [5.65"](panels-4-to-6-inch.md#565) | Waveshare | 600×448 | no longer made |
| [5"](panels-4-to-6-inch.md#5) | Waveshare | 960×552 | sold out |
| [4.37"](panels-4-to-6-inch.md#437) | Waveshare | 512×368 | sold out |
| [4.26"](panels-4-to-6-inch.md#426) | Waveshare | 800×480 | black and white, with yellow and red |
| [4.2"](panels-4-to-6-inch.md#42) | Waveshare, Inky | 400×300 | black and white, with red, with yellow and red |
| [4.01"](panels-4-to-6-inch.md#401) | Waveshare | 640×400 | no longer made |
| [4"](panels-4-to-6-inch.md#4) | Inky, Waveshare | 640×400, 600×400 | six colours |

Smaller ones work too, but **most are too small for the pages of Inkberry**:

| Size | Maker | Pixels | Colours on sale |
|---|---|---|---|
| [3.97"](panels-under-4-inch.md#397) | Waveshare | 800×480 | black and white, with yellow and red |
| [3.7"](panels-under-4-inch.md#37) | Waveshare | 480×280, 416×240 | black and white |
| [3.6"](panels-under-4-inch.md#36) | Waveshare | 600×400 | six colours |
| [3.52"](panels-under-4-inch.md#352) | Waveshare | 360×240 | black and white, with red |
| [3.5"](panels-under-4-inch.md#35) | Waveshare | 384×184 | with yellow and red |
| [3"](panels-under-4-inch.md#3) | Waveshare | 400×168 | sold out |
| [2.9"](panels-under-4-inch.md#29) | Waveshare | 296×128 | black and white, with red, with yellow and red |
| [2.7"](panels-under-4-inch.md#27) | Waveshare | 264×176 | black and white |
| [2.66"](panels-under-4-inch.md#266) | Waveshare | 360×184, 296×152 | black and white, with red, with yellow and red |
| [2.36"](panels-under-4-inch.md#236) | Waveshare | 296×168 | with yellow and red |
| [2.15"](panels-under-4-inch.md#215) | Waveshare | 296×160 | with red, with yellow and red |
| [2.13"](panels-under-4-inch.md#213) | Waveshare, Inky | 250×122, 212×104 | black and white, with red, with yellow and red |
| [1.64"](panels-under-4-inch.md#164) | Waveshare | 168×168 | with yellow and red |
| [1.54"](panels-under-4-inch.md#154) | Waveshare | 240×240, 200×200, 152×152 | black and white, with red, with yellow and red, six colours |
| [1.22"](panels-under-4-inch.md#122) | Waveshare | 192×176 | black and white |
| [1.02"](panels-under-4-inch.md#102) | Waveshare | 128×80 | no longer made |

"With red" means black, white and red. What is on sale was looked up at the end of December 2026.

An Inky usually says itself which panel it is. For any other, and for some of the first pHAT and wHAT boards, the [installer](../install.md) asks for the size and shows these names.

## Which panel to buy

- **The safe choice** is the [Inky Impression 7.3"](panels-7-inch.md#inky-impression-73): the only one that has been tried, with six colours, four buttons and no wiring.
- **800×480 or larger.** The pages are made for that. Expect them to stay readable down to about 400×300.
- **Colours cost time.** Black and white takes 2 to 5 seconds on most panels, colours 12 to 40, and the panel flashes meanwhile. Photos need six or seven colours.
- **HAT or module, not "raw".** Waveshare also sells the bare glass. It does not work without a driver board, such as the [e-Paper Driver HAT](https://www.waveshare.com/wiki/e-Paper_Driver_HAT).

## Which Raspberry Pi

| Board | With Inkberry |
|---|---|
| [Zero 2 W](https://www.raspberrypi.com/products/raspberry-pi-zero-2-w/) | Recommended, and most cases are made for it. Buy it **with header pins** (Zero 2 WH), or you have to solder them. |
| [3 A+](https://www.raspberrypi.com/products/raspberry-pi-3-model-a-plus/), [3 B+](https://www.raspberrypi.com/products/raspberry-pi-3-model-b-plus/), [4 B](https://www.raspberrypi.com/products/raspberry-pi-4-model-b/), [5](https://www.raspberrypi.com/products/raspberry-pi-5/) | Should work, not tried. They are thicker, so look whether the case is made for them. |
| [Zero W](https://www.raspberrypi.com/products/raspberry-pi-zero-w/), the first one | Should work, not tried. Plugins with a script do not run on it. |
| Pico, ESP32 | No. Inkberry is a program for Linux. |

## Set it up without harm

- **Connect it without power.** Push a HAT firmly onto all 40 pins. Do not press on the glass, it is thin.
- **The flat cable breaks easily.** Do not bend it sharply, and leave room for it in a case.
- **The switch for the bus,** called BS or "Interface Config", must stand on **4-line SPI**. On most boards that is "0" or "4-line", on the Driver HAT (B) it is "B". Where it is the other way round, the page of the size says so.
- **"Display Config"** is a second switch, only on the e-Paper Driver HAT without (B). The page of the size says whether A or B.
- **VCC goes to 3.3 volts, never to 5,** even where a manual by Waveshare says 5.
- **Six-colour Inky:** peel the brown film off the four mounting points before you screw in the standoffs.
- **Do not cut the power while the panel flashes.**
- **Indoors only,** and not in direct sunlight. Most panels work from 0 to 40 °C, and cold makes them slow.
- **Show something that changes daily.** Waveshare asks for a new picture at least every 24 hours and for at least 180 seconds between two. Inkberry keeps the second by itself, except for a press or a changed setting.
- **Before you put it away,** let it draw a white page.

### Panels with a cable instead of a HAT

Connect the cable to these pins, without power. [pinout.xyz](https://pinout.xyz) shows where they are.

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

Do not change `config.txt` as some manuals ask: the installer of Inkberry sets what it needs.

## Before you print

- **"Probably"** in a table means that the sizes match, but the author does not name this panel. Print a thin first layer and try it on.
- **Same inches, other size.** The Inky Impression 7.3" with six colours has a larger board than the one with seven, and since November 2025 its buttons are on the back. A Waveshare 7.3" has the same glass, but no board around it.
- **Screws** that are too long or too tight break the glass.
- **Batteries:** check plus and minus of a LiPo cell with a meter before you plug it in. Not every maker uses the same order.

### Case Maker

Some cases come from the [FrameOS Case Maker](https://cases.frameos.net/), which makes the file in your browser. Choose the file that the table names in the list at the top left, press **Render** and then **Download STL**.

## Nothing fits?

- **Take a [picture frame](frames.md)** with a mat.
- **Make an insert:** a flat plate as large as the frame's glass, with an opening as large as the picture. The page of your size has the numbers, but measure your panel first.
- **Change a case** for a panel with the same glass. Both Inky 7.3" and the 7.3" and 7.5" by Waveshare have glass of 170.2 × 111.2 mm.

## What does not work

| Panel | Why |
|---|---|
| Waveshare boards with an IT8951 controller, such as 6", 7.8", 10.3", and black and white in 9.7" and 13.3" (the 13.3" K works) | They speak another language and need a voltage that is printed on each single panel. |
| Waveshare 12.48" | It is four panels in one, each with its own controller and pins. |
| Good Display GDEM075F52 | No driver was found to compare with, and it needs an adapter board. |
| SpotPear 7.5" | Which panel it holds is not said. |
| Spectra 6 of 25.3" and 28.5" | They need a driver board of their own. |
| Inky Frame, and frames with an ESP32 | They have no Linux. |

Your panel is not here? [Add it](../../CONTRIBUTING.md#add-a-panel) or [ask for it](https://github.com/v-murygin/inkberry/issues/new/choose).
