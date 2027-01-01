# Panels from 4 to 5.83 inches

Back to [all sizes](README.md#all-sizes). Picture frames for these panels are in [Picture frames](frames.md).

A "module" has no plug for the 40 pins of the Raspberry Pi. It comes with a [cable](README.md#panels-with-a-cable-instead-of-a-hat).

## 5.83"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare V2, black and white | `waveshare-5.83-v2` | 648×480 | 5 s | [shop](https://www.waveshare.com/5.83inch-e-paper-hat.htm) |
| Waveshare G, black, white, yellow and red | `waveshare-5.83-g` | 648×480 | 20 s | [shop](https://www.waveshare.com/5.83inch-e-paper-g.htm) |
| Waveshare V1, black and white | `waveshare-5.83` | 600×448 | 3 s | older version |
| Waveshare B V2, black, white and red | `waveshare-5.83-b-v2` | 648×480 | 20 s | no longer made |
| Waveshare B V1, black, white and red | `waveshare-5.83-b` | 600×448 | 8 s | no longer made |
| Waveshare C, black, white and yellow | `waveshare-5.83-c` | 600×448 | – | no longer made |

- **Which one is it:** a V2 has a "V2" label on the back and 648×480 pixels. Without the label and with 600×448 pixels it is V1, with red the B V1, with yellow the C.
- **Sizes in mm:** glass 125.4 × 99.5, picture 119.2 × 88.3 on V2 and 118.8 × 88.3 on the others. The driver board is a separate one of 65 × 30.2 that lies behind the glass.
- **Switch:** all but G: "Display Config" on B (0.47R).
- **Manual:** [black and white](https://www.waveshare.com/wiki/5.83inch_e-Paper_HAT_Manual), [G](https://www.waveshare.com/wiki/5.83inch_e-Paper_HAT_(G)_Manual), [B V2](https://www.waveshare.com/wiki/5.83inch_e-Paper_HAT_(B)_Manual), [B V1 and C](https://www.waveshare.com/wiki/5.83inch_e-Paper_HAT_(C))

| Case or stand | For | Good to know |
|---|---|---|
| [Housing with magnets](https://www.myminifactory.com/object/121343) | Probably V1, B V1 and C | Hangs, also on a fridge. Made for a panel by Good Display of the same size. Four M2.5 screws, about thirty magnets of 5 × 1.5 mm. |
| [Mount for a 19" server rack](https://www.thingiverse.com/thing:5191123) | Probably V2 | With a Pi 3 B or B+. Needs a large print bed. |

## 5.79"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare, black and white | `waveshare-5.79` | 792×272 | 3.5 s | [shop](https://www.waveshare.com/5.79inch-e-paper-module.htm) |
| Waveshare B, black, white and red | `waveshare-5.79-b` | 792×272 | 24 s | [shop](https://www.waveshare.com/5.79inch-e-paper-module-b.htm) |
| Waveshare G, black, white, yellow and red | `waveshare-5.79-g` | 792×272 | 24 s | [shop](https://www.waveshare.com/5.79inch-e-paper-module-g.htm) |

- **Sizes in mm:** glass 150.9 × 56.9, board 152.5 × 58.5, picture 139 × 47.7.
- **Watch out:** it is a module with a cable.
- **Manual:** [black and white](https://www.waveshare.com/wiki/5.79inch_e-Paper_Module_Manual), [B](https://www.waveshare.com/wiki/5.79inch_e-Paper_Module_(B)_Manual), [G](https://www.waveshare.com/wiki/5.79inch_e-Paper_Module_(G)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Case Maker](README.md#case-maker): `waveshare.5in79.scad` | Black and white, G, probably B | Stands or hangs. Made for an ESP32, without a place for a Pi. The file counts with a panel of 161 mm, so compare first. |

## 5.7"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Inky Impression, seven colours | `inky-impression-5.7-uc8159` | 600×448 | 30 s | no longer made |

- **Sizes in mm:** board 125.4 × 99.5, picture 114.9 × 85.8.
- **Watch out:** longer screws than those that came with it can damage the panel.
- **Manual:** [Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

| Case or stand | For | Good to know |
|---|---|---|
| [Frame with buttons](https://www.printables.com/model/603008-inky-impression-57-frame-buttons) | Inky | For a Zero. Two M2 bolts. |
| [Simple frame](https://www.thingiverse.com/thing:5190148) | Inky | For a Zero, without screws. A larger Pi does not fit. |

## 5.65"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare F, seven colours | `waveshare-5.65-f` | 600×448 | up to 35 s | no longer made |

- **Sizes in mm:** glass 125.4 × 99.5, board 138.5 × 100.5, picture 114.9 × 85.8.
- **Watch out:** it works only from 15 to 35 °C. It is a module with a cable.
- **Manual:** [F](https://www.waveshare.com/wiki/5.65inch_e-Paper_Module_(F)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Wall frame for a Zero](https://www.printables.com/model/731200-waveshare-565-7-color-photo-frame-with-pi0) | F | One screw and double-sided tape. If long wires stick out at the back, make it deeper. |
| [Frame for a Zero](https://www.printables.com/model/985494-frame-for-waveshare-565-7-color-acep-display-rpi-z) | F | It does not say how to put it together. |
| [Frame](https://www.printables.com/model/632675-waveshare-565-colour-eink-frame) | F | No description, so look at the files first. |

## 5"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare, black and white | `waveshare-5.0` | 960×552 | 1.8 s | [shop](https://www.waveshare.com/5inch-e-paper-hat.htm), sold out |

- **Sizes in mm:** glass 126.4 × 71.2, picture 110.6 × 62.7. The driver board is a separate one of 65 × 30.5 that lies behind the glass.
- **Watch out:** the flat cable leaves the glass on a short side. Leave room for its bend.
- **Manual:** [5"](https://docs.waveshare.com/5inch_e-Paper)

**Cases:** none found. [Make one](README.md#nothing-fits).

## 4.37"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare G, black, white, yellow and red | `waveshare-4.37-g` | 512×368 | 14 s | [shop](https://www.waveshare.com/4.37inch-e-paper-module-g.htm), sold out |

- **Sizes in mm:** glass 99.5 × 79.5, board 101.5 × 81.5, picture 90.1 × 64.8.
- **Switch:** the other way round from most boards: 1 is 4-line SPI, which you need. Leave it as it came.
- **Watch out:** the manual asks for 5 volts. On a Raspberry Pi connect 3.3 volts. It is a module with a cable.
- **Manual:** [G](https://www.waveshare.com/wiki/4.37inch_e-Paper_Module_(G)_Manual)

**Cases:** none found. [Make one](README.md#nothing-fits).

## 4.26"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare, black and white | `waveshare-4.26` | 800×480 | 4 s, fast 1 s | [shop](https://www.waveshare.com/4.26inch-e-paper-hat.htm) |
| Waveshare G, black, white, yellow and red | `waveshare-4.26-g` | 800×480 | 20 s | [shop](https://www.waveshare.com/4.26inch-e-paper-hat-plus-g.htm) |

- **Sizes in mm:** board 107 × 64, picture 92.8 × 55.7. Glass of the G 105.3 × 62.4. For black and white the maker gives 129.3 × 62.4, which is longer than the board: measure it.
- **Manual:** [black and white](https://www.waveshare.com/wiki/4.26inch_e-Paper_HAT_Manual), [G](https://docs.waveshare.com/4.26inch_e-Paper_G)

| Case or stand | For | Good to know |
|---|---|---|
| [Case for the first Zero W](https://www.printables.com/model/1408332-e-ink-e-paper-digital-board-case) | Black and white | Two M3 screws and some soldering. |

## 4.2"

### Waveshare 4.2"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare V2, black and white | `waveshare-4.2-v2` | 400×300 | 5 s | [shop](https://www.waveshare.com/4.2inch-e-paper-module.htm) |
| Waveshare G, black, white, yellow and red | `waveshare-4.2-g` | 400×300 | 21 s | [shop](https://www.waveshare.com/4.2inch-e-paper-module-g.htm) |
| Waveshare B V2, black, white and red | `waveshare-4.2-b-v2` | 400×300 | 15 s | [shop](https://www.waveshare.com/4.2inch-e-paper-module-b.htm) |
| Waveshare B V2, older controller, black, white and red | `waveshare-4.2-b-v2-uc` | 400×300 | – | [shop](https://www.waveshare.com/4.2inch-e-paper-module-b.htm) |
| Waveshare B V2, older driver, black, white and red | `waveshare-4.2-b-v2-old` | 400×300 | – | older version |
| Waveshare V1, black and white | `waveshare-4.2` | 400×300 | 5 s | older version |
| Waveshare B V1, black, white and red | `waveshare-4.2-b` | 400×300 | – | no longer made |
| Waveshare C, black, white and yellow | `waveshare-4.2-c` | 400×300 | 25 s | no longer made |

- **Which one is it:**
  - A "V2" label on the back means V2, no label V1. With yellow it is the C, with yellow and red the G.
  - Nothing tells the kinds of the B V2 apart. Start with `waveshare-4.2-b-v2`. If it draws nothing, take `waveshare-4.2-b-v2-uc`, and if red and white change places there, `waveshare-4.2-b-v2-old`.
- **Sizes in mm:** board 103 × 78.5, picture 84.8 × 63.6. Glass 91 × 77 on B V2 and G, 90.1 × 77 on the others.
- **Watch out:** it is a module with a cable.
- **Manual:** [black and white](https://www.waveshare.com/wiki/4.2inch_e-Paper_Module_Manual), [G](https://www.waveshare.com/wiki/4.2inch_e-Paper_Module_(G)_Manual), [B V2](https://www.waveshare.com/wiki/4.2inch_e-Paper_Module_(B)_Manual), [B V1 and C](https://www.waveshare.com/wiki/4.2inch_e-Paper_Module_(C)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Bumper for the module](https://www.thingiverse.com/thing:3096174) | V1, B V1 and C | Four M3×8 screws and nuts. Without a place for a Pi. |
| [Insert for a case of your own](https://www.printables.com/model/445651-waveshare-42-inch-e-paper-module-frame) | Probably all but G | Holds the module. |
| [Stand](https://www.printables.com/model/495094-waveshare-42-e-paper-stand) | Probably all but G | You take some screws out of the board. Without a place for a Pi. |
| [Case on a Pi B+](https://www.thingiverse.com/thing:4576140) | Probably V1 | |
| [Plain frame](https://www.thingiverse.com/thing:3102072) | Probably V1 | For the module. |
| [Plastic case by Waveshare](https://www.waveshare.com/4.2inch-e-paper-case.htm), to buy | All but G | For the bare panel, not for the module. |

### Inky wHAT 4.2"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Inky wHAT, JD79668, black, white, yellow and red | `inky-what-jd79668` | 400×300 | 20 s | [shop](https://shop.pimoroni.com/products/inky-what), sold out |
| Inky wHAT, SSD2683, black, white, yellow and red | `inky-what-ssd2683` | 400×300 | 20 s | [shop](https://shop.pimoroni.com/products/inky-what), sold out |
| Inky wHAT, SSD1683, black and white | `inky-what-ssd1683-black` | 400×300 | 25 s | no longer made |
| Inky wHAT, SSD1683, black, white and red | `inky-what-ssd1683-red` | 400×300 | 25 s | no longer made |
| Inky wHAT, SSD1683, black, white and yellow | `inky-what-ssd1683-yellow` | 400×300 | 25 s | no longer made |
| Inky wHAT, first boards, black and white | `inky-what-black` | 400×300 | 25 s | no longer made |
| Inky wHAT, first boards, black, white and red | `inky-what-red` | 400×300 | 25 s | no longer made |
| Inky wHAT, first boards, black, white and red, high temperature | `inky-what-red-ht` | 400×300 | 25 s | no longer made |
| Inky wHAT, first boards, black, white and yellow | `inky-what-yellow` | 400×300 | 25 s | no longer made |

- **Which one is it:** only its memory chip tells, and Inkberry reads that by itself. Some of the first boards have none: take the name of the first boards with the colour of yours. A wrong colour gives the panel wrong voltages.
- **Sizes in mm:** board 91 × 77, picture 84.8 × 63.6.
- **Manual:** [Inky wHAT](https://learn.pimoroni.com/article/getting-started-with-inky-what)

| Case or stand | For | Good to know |
|---|---|---|
| [Spacious case for a Zero](https://www.printables.com/model/351021-spacious-enclosure-for-pimoroni-inky-what-epaperei) | Probably all but the four-colour ones | The first back covers are very thin. |
| [Stand for a Zero](https://makerworld.com/en/models/1820829-inky-what-frame-for-raspberry-pi-zero) | Does not say which | No screws and no glue. Bend the power cable so that it does not tip over. |

## 4.01"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare F, seven colours | `waveshare-4.01-f` | 640×400 | 30 s | no longer made |

- **Sizes in mm:** glass 96.8 × 68.7, board 98.5 × 70, picture 86.4 × 54.
- **Watch out:** it works only from 15 to 35 °C.
- **Manual:** [F](https://www.waveshare.com/wiki/4.01inch_e-Paper_HAT_(F)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Case Maker](README.md#case-maker): `waveshare.4in01f.desk.scad` | F | With a stand. Heat-set inserts and screws. |
| [Case for a Zero](https://www.printables.com/model/993754-shazampi-eink-waveshare-4-inch-case) | Probably F | The lid snaps on. |

## 4"

### Inky Impression 4"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Inky Impression, six colours | `inky-impression-4-e640` | 600×400 | 12 s | [shop](https://shop.pimoroni.com/products/inky-impression?variant=56039376912763) |
| Inky Impression, seven colours | `inky-impression-4-uc8159` | 640×400 | 30 s | no longer made |

- **Which one is it:** the six-colour one reads `4.0" SPECTRA` on the back and has its buttons there. The seven-colour one reads `640x400 pixels`, with buttons on the side.
- **Sizes in mm:**
  - Six colours: glass 99 × 66, board 103 × 78, picture 84.6 × 56.4, about 2 off the middle.
  - Seven colours: board 96.8 × 68.7, picture 86.4 × 54.
- **Watch out:** a case for one of the two does not fit the other. Longer screws than those that came with it can damage the panel.
- **Manual:** [Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

| Case or stand | For | Good to know |
|---|---|---|
| [Case for a Zero W](https://makerworld.com/en/models/2351279-inky-impression-4-case-2025-model) | Six colours | Its text also says "7 colour", so compare the size first. |
| [Front by Pimoroni](https://www.printables.com/model/1727444-inky-impression-bezels) | Six colours | Only the front, without back or stand. M2 screws. |
| [Stand, STL file](https://raw.githubusercontent.com/tlstommy/PiInk/main/STL/PiInk_stand_4_Inch.stl) | Seven colours | For a Zero. Uses the standoffs and screws of the panel. |
| [Desktop case](https://cults3d.com/en/3d-model/gadget/desktop-case-for-pimoroni-inky-impression-4-7-colour-epaper-eink-hat-and-raspberry-pi-zero-3-a), paid | Seven colours | For a Zero 2 W. |

### Waveshare 4"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare E, six colours | `waveshare-4.0-e` | 600×400 | 19 s | no longer made |

- **Sizes in mm:** glass 99 × 66, board 101 × 68, picture 84.6 × 56.4.
- **Manual:** [E](https://www.waveshare.com/wiki/4inch_e-Paper_HAT%2B_(E)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Case Maker](README.md#case-maker): `waveshare.4in0e.desk.scad` | E, the HAT+ | With a stand. Heat-set inserts and screws. |
| [Case with a kickstand](https://www.printables.com/model/1189483-waveshare-40e-6-color-e-ink-spectra-parametric-cas) | E | For a Zero. You must desolder the 40-pin connector of the HAT and use the cable. |
