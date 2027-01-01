# Panels from 7 to 7.5 inches

Back to [all sizes](README.md#all-sizes). Picture frames for these panels are in [Picture frames](frames.md).

On the Waveshare panels of this page the driver board is a separate one of 65 × 30.5 mm that lies behind the glass. The exceptions are the PhotoPainter and the 7.5" E.

## 7.5"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare V2, black and white | `waveshare-7.5-v2` | 800×480 | 4 s, fast 1.5 s, partial 0.4 s | [shop](https://www.waveshare.com/7.5inch-e-paper-hat.htm) |
| Waveshare B V2, black, white and red | `waveshare-7.5-b-v2` | 800×480 | 26 s, fast 16 s | [shop](https://www.waveshare.com/7.5inch-e-paper-hat-b.htm) |
| Waveshare H V2, black, white, yellow and red | `waveshare-7.5-h-v2` | 800×480 | 22 s | [shop](https://www.waveshare.com/7.5inch-e-paper-hat-h.htm) |
| Waveshare H V1, black, white, yellow and red | `waveshare-7.5-h` | 800×480 | 22 s | [shop](https://www.waveshare.com/7.5inch-e-paper-hat-h.htm) |
| Waveshare E, six colours | `waveshare-7.5-e` | 1024×600 | 23 s | [shop](https://www.waveshare.com/7.5inch-e-paper-e.htm) |
| Waveshare B V2, older driver, black, white and red | `waveshare-7.5-b-v2-old` | 800×480 | 20 s | older version |
| Waveshare V2, older, black and white | `waveshare-7.5-v2-old` | 800×480 | 4 s | no longer made |
| Waveshare V1, black and white | `waveshare-7.5` | 640×384 | 4 s | no longer made |
| Waveshare B V1, black, white and red | `waveshare-7.5-b` | 640×384 | 16 s | no longer made |
| Waveshare C, black, white and yellow | `waveshare-7.5-c` | 640×384 | 16 s | no longer made |
| Waveshare HD, black and white | `waveshare-7.5-hd` | 880×528 | 5 s | no longer made |
| Waveshare HD B, black, white and red | `waveshare-7.5-b-hd` | 880×528 | 21 s | no longer made |

- **Which one is it:** look at the colours, then at the pixels and the label on the back. Old and new ones were sold under the same name.

  | Colours | Pixels | Then it is |
  |---|---|---|
  | Black and white | 800×480 | V2 if bought after September 2023, before that the older V2 |
  | Black and white | 640×384 | V1 |
  | With red | 800×480, label V2 or V3 | B V2. If that draws nothing, try the older driver. |
  | With red | 640×384 | B V1 |
  | With yellow | 640×384 | C |
  | With yellow and red | 800×480 | H. Nothing tells V1 from V2. |
  | Black and white, or with red | 880×528 | HD, or HD B |
  | Six | 1024×600 | E |
- **Sizes in mm:** glass 170.2 × 111.2, picture 163.2 × 97.9, on E 163.8 × 97.2.
- **Switch:** black and white and B: "Display Config" on B (0.47R). H on the Driver HAT (B): BS on B.
- **Watch out:** E is not a HAT. It comes with a [cable](README.md#panels-with-a-cable-instead-of-a-hat) and uses both chip selects (CE0 and CE1).
- **Manual:** [V2](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_Manual), [B V2](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_(B)_Manual), [H](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_(H)_Manual), [E](https://docs.waveshare.com/7.5inch_e-Paper_E), [V1](https://files.waveshare.com/upload/b/b6/7.5inch-e-paper-specification.pdf), [B V1 and C](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_(C)), [HD](https://www.waveshare.com/wiki/7.5inch_HD_e-Paper_HAT), [HD B](https://www.waveshare.com/wiki/7.5inch_HD_e-Paper_HAT_(B))

| Case or stand | For | Good to know |
|---|---|---|
| [Frame with a stand](https://makerworld.com/en/models/2285672-weather-e-ink-7-5inch-display) | V2 | For a Zero with header pins. The panel slides in from the top: take care of the flat cable. |
| [Mid-century case](https://makerworld.com/en/models/3409295-mid-century-7-5-e-paper-display-case-waveshare) | V2 | For a Zero W or 2 W. Stands. Needs a print bed of 256 mm. Do not overtighten the screws over the glass. |
| [Wall frame](https://www.hackster.io/ripplequbits/pipaper-frame-e-ink-wall-dashboard-photo-frame-58423b) | V2 | For a Zero 2 W. Four M3×10 screws. |
| [Photo frame](https://www.thingiverse.com/thing:6948295) | Probably V2 | For a Zero 2 W. Two parts, four M2.5 screws and nuts. |
| [Case for a Pi 5](https://makerworld.com/en/models/3330843-7-5inch-e-ink-display-for-raspberry-pi-5) | Probably V2 | With room for an NVMe HAT and the Active Cooler. Very tight. |
| [Front with M2 inserts](https://www.thingiverse.com/thing:4807262) | Probably V2 | The electronics behind it stay open. |
| [Case Maker](README.md#case-maker): `waveshare.7in5.scad` | Probably V2 | For the bare panel. Stands or hangs. The mounts for a Pi are turned off in the file. |
| [Case with a PiSugar battery](https://makerworld.com/en/models/622553-inkycal-pisugar-case) | Probably B V2 | For a Zero W without header pins. The driver board must be flatter than 1 cm. |
| [Frame with a stand for H](https://www.printables.com/model/1558397-e-ink-frame-for-waveshare-75inch-e-paper-hat-h) | H | Upright or lying, M3 bolts. Only the changed parts of a frame by DIY Machines. |
| [Case for a Zero W](https://www.printables.com/model/391336-rasperry-pi-zero-75-eink-waveshare-framecase) | Probably V1 | Stands. |
| [Simple housing](https://www.thingiverse.com/thing:3119634) | V1 | Page in German. |
| [Plastic case by Waveshare](https://www.waveshare.com/7.5inch-e-paper-case.htm), to buy | C, HD B, probably B and V2 | For the bare panel, with room for a board of your own. |

## 7.3"

### Inky Impression 7.3"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Inky Impression, six colours | `inky-impression-7.3-e673` | 800×480 | 19 s, fast 9.5 s | [shop](https://shop.pimoroni.com/products/inky-impression?variant=55186435244411) |
| Inky Impression, seven colours | `inky-impression-7.3-ac073tc1a` | 800×480 | 40 s | no longer made |

- **Which one is it:** the six-colour one reads `7.3" SPECTRA` on the back. Its buttons are on the back since November 2025, before that on the side. The seven-colour one reads `170x111mm overall`.
- **Sizes in mm:** glass 170.2 × 111.2, picture 160 × 96.
  - Six colours: board 174.2 × 123.2. The picture is not in the middle: 10.7 to the top edge, 16.5 to the bottom.
  - Seven colours: board 170.2 × 111.2.
- **Watch out:** a case for one of the two does not fit the other, and a case for side buttons does not reach those on the back.
- **Manual:** [Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

| Case or stand | For | Good to know |
|---|---|---|
| [Case, version 2026](https://makerworld.com/en/models/2835207-pimoroni-inky-impression-7-3-v2026-case) | Six colours, buttons on the back | Does not say for which Pi. |
| [Case Maker](README.md#case-maker): `pimoroni.7in3.spectra.12mm.rear-buttons.scad` | Six colours, buttons on the back | For a Zero. Stands. Print the part with the buttons first and try it. |
| [Frame with buttons](https://makerworld.com/en/models/3648780-inky-impression-7-3-frame-with-buttons) | Six colours, buttons on the side | For a Zero 2 W with header pins. Stands or hangs. |
| [Frame for 2025](https://makerworld.com/en/models/1482862-inky-impression-2025-edition-7-3-frame) | Six colours, buttons on the side | |
| [Case, version 2025](https://makerworld.com/en/models/2835228-pimoroni-inky-impression-7-3-v2025-case) | Six colours, buttons on the side | Does not say for which Pi. |
| [Frame with a battery](https://makerworld.com/en/models/1393454-inky-impression-7-3-2025-frame) | Six colours, buttons on the side | For a Zero 2 WH and the Waveshare UPS HAT (C). Hangs. [Check plus and minus](README.md#before-you-print) of the battery. |
| [Case Maker](README.md#case-maker): `pimoroni.7in3.spectra.12mm.scad` | Six colours, buttons on the side | For a Zero. Stands. |
| [Front by Pimoroni](https://www.printables.com/model/1727444-inky-impression-bezels) | Six colours | Only the front, without back or stand. M2 screws. |
| [Frame with M2 inserts](https://www.thingiverse.com/thing:7019711) | Seven colours | Lay a little foam behind the panel. |
| [Standing frame](https://makerworld.com/en/models/955273-inky-impression-7-3-frame) | Probably seven colours | |
| [Case with side buttons](https://www.printables.com/model/725292-pimoroni-inky-impression-73-display-frame) | Probably seven colours | |
| [Picture frame that stands](https://www.printables.com/model/1227797-pimoroni-inky-impression-picture-frame) | Probably seven colours | |
| [Case with a stand](https://www.thingiverse.com/thing:6866839) | Probably seven colours | With printed buttons. |

### Waveshare 7.3"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare E, six colours | `waveshare-7.3-e` | 800×480 | 25 s | [shop](https://www.waveshare.com/7.3inch-e-paper-hat-e.htm) |
| Waveshare F, seven colours | `waveshare-7.3-f` | 800×480 | 35 s | no longer made |
| Waveshare G, black, white, yellow and red | `waveshare-7.3-g` | 800×480 | 16 s | no longer made |

- **Which one is it:** E has six colours, F seven, G black, white, yellow and red.
- **Sizes in mm:** glass 170.2 × 111.2, picture 160 × 96. E also has an adapter board.
- **Watch out:** F works only from 15 to 35 °C.
- **Manual:** [E](https://www.waveshare.com/wiki/7.3inch_e-Paper_HAT_(E)_Manual), [F](https://www.waveshare.com/wiki/7.3inch_e-Paper_HAT_(F)_Manual), [G](https://www.waveshare.com/wiki/7.3inch_e-Paper_HAT_(G)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Wall frame for a Zero 2 W](https://makerworld.com/en/models/1924771-waveshare-7-3-display-frame-pi-zero-2-esp32) | E | Holds panel, HAT and adapter. Too tight corner screws crack the panel. Do not take the thinnest version, it is not tested. |
| [Frame for a Zero 2 W](https://makerworld.com/en/models/1710103-7-3-inch-e-ink-paper-frame) | E | For the bare panel. |
| [Deep case with a battery](https://makerworld.com/en/models/2694168-waveshare-7-3inch-e-ink-frame-for-pi-zero) | E | For a Zero 2 WH, the UPS HAT (C) and a clock. Stands. |
| [Case Maker](README.md#case-maker): `waveshare.7in3e.scad` | E | For the bare panel. Holds a Zero. Stands or hangs. |
| [Wall frame](https://makerworld.com/en/models/2628826) | F | For a Zero 2 W. |
| [Frame with a stand](https://www.printables.com/model/929518-frame-for-waveshare-73inch-acep-7-color-e-paper-e) | F | Room for a Zero. Print the top with supports. |

### PhotoPainter

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| PhotoPainter, six colours | `waveshare-photopainter-7.3-e` | 800×480 | 12 s | [shop](https://www.waveshare.com/rpi-zero-photopainter-acce.htm) |

A photo frame by Waveshare, 214 × 154 × 32 mm, with the same picture of 160 × 96 mm. It needs no other case.

- **Watch out:**
  - It comes without a Raspberry Pi: buy a Zero 2 WHC too.
  - There is also a PhotoPainter with an ESP32. Inkberry does not run on that one.
- **Manual:** [PhotoPainter](https://www.waveshare.com/wiki/RPi_Zero_PhotoPainter)

## 7.09"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare E, six colours | `waveshare-7.09-e` | 1600×1200 | 34 s | [shop](https://www.waveshare.com/7.09inch-e-Paper-E.htm) |

- **Sizes in mm:** glass 157.7 × 117, picture 144 × 108.
- **Watch out:** it uses both chip selects (CE0 and CE1).
- **Manual:** [E](https://docs.waveshare.com/7.09inch_e-Paper_E)

**Cases:** none found. [Make one](README.md#nothing-fits).
