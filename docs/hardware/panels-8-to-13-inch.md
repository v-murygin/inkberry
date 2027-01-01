# Panels from 8 to 13.3 inches

Back to [all sizes](README.md#all-sizes). Picture frames for these panels are in [Picture frames](frames.md).

On the Waveshare panels of this page the driver board is a separate one of 65 × 30.5 mm that lies behind the glass. The exception is 8.14", where the glass sits on its board.

## 13.3"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Inky Impression, six colours | `inky-impression-13.3-el133uf1` | 1600×1200 | 12 s | [shop](https://shop.pimoroni.com/products/inky-impression?variant=55186435277179) |
| Waveshare E, six colours | `waveshare-13.3-e` | 1600×1200 | 19 s | [shop](https://www.waveshare.com/13.3inch-e-paper-hat-plus-e.htm) |
| Waveshare K, black and white | `waveshare-13.3-k` | 960×680 | 5 s | [shop](https://www.waveshare.com/13.3inch-e-paper-hat-k.htm) |
| Waveshare B, black, white and red | `waveshare-13.3-b` | 960×680 | 22 s | no longer made |

- **Which one is it:** the back of the Inky reads `13.3" SPECTRA`. Its buttons are on the back since November 2025, before that on the side. Waveshare: E has six colours, K is black and white, B has red.
- **Sizes in mm:**
  - Inky: glass 284.7 × 208.8, board 296.7 × 210, picture 270.4 × 202.8. The picture is not in the middle: from the front about 9 to the left edge of the board and 17 to the right.
  - Waveshare E: glass 284.7 × 208.8, picture 270.4 × 202.8.
  - Waveshare K and B: glass 286.3 × 212.3, picture 275.5 × 195.2.
- **Switch:** Waveshare B: "Display Config" on A (3R).
- **Watch out:**
  - Inky: let every refresh finish. Without that the panel can hang until all power is taken away.
  - Waveshare K and B with a cable: connect the PWR pin too.
- **Manual:** [Inky](https://learn.pimoroni.com/article/getting-started-with-inky-impression), Waveshare [E](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT+_(E)_Manual), [K](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT_(K)_Manual), [B](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT_(B)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Frame for a Pi 4](https://www.printables.com/model/1357882-inky-impression-pimoroni-133-frame) | Inky, buttons on the side | Stands or hangs. M3 and M4 heat-set inserts. Too tight M4 screws can damage the panel. |
| [Frame for a Zero 2 W](https://makerworld.com/en/models/1870304-inky-impression-13-3-frame) | Inky | Hangs. Four M2 screws, only finger-tight. The buttons cannot be reached. |
| [Front by Pimoroni](https://www.printables.com/model/1727444-inky-impression-bezels) | Inky | Only the front, without back or stand. M2 screws. |
| [Case Maker](README.md#case-maker): `pimoroni.13in3.spectra.12mm.scad` | Inky, buttons on the side | For a Zero. Hangs. 314 × 247 mm outside: needs a large print bed. |
| [Case Maker](README.md#case-maker): `pimoroni.13in3.spectra.6mm.scad` | Inky, buttons on the side | The same, flatter and wider: 338 × 271 mm. |
| [Case with a kickstand](https://www.printables.com/model/1189455-waveshare-133e-6-color-e-ink-spectra-parametric-ca) | Waveshare E | From 6 to 24 mm deep. It does not say whether a board fits in. |
| [Case Maker](README.md#case-maker): `waveshare.13in3e.scad` | Waveshare E | Holds a Zero. Hangs. 333 × 266 mm outside: needs a large print bed. |

## 10.85"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare, black and white | `waveshare-10.85` | 1360×480 | 3.5 s | [shop](https://www.waveshare.com/10.85inch-e-paper-hat-plus.htm) |
| Waveshare G, black, white, yellow and red | `waveshare-10.85-g` | 1360×480 | 21 s | [shop](https://www.waveshare.com/10.85inch-e-paper-hat-plus-g.htm) |

- **Sizes in mm:** glass 270.6 × 105.9, picture 259.8 × 91.7.
- **Watch out:** both use two chip selects (CE0 and CE1). A bare panel needs a driver board that has both.
- **Manual:** [black and white](https://www.waveshare.com/wiki/10.85inch_e-Paper_HAT+_Manual), [G](https://www.waveshare.com/wiki/10.85inch_e-Paper_HAT+_(G)_Manual)

| Case or stand | For | Good to know |
|---|---|---|
| [Case for a Zero](https://makerworld.com/en/models/2322517-epaper-dashboard-waveshare-10-85) | Black and white, probably G | Take the glass off the HAT first and slide it in without force. Hold its latch with hot glue, never with super glue. |
| [Stand](https://www.printables.com/model/1120620-stand-for-gdem1085z51-1360x480-1085inch-blackwhite) | Probably both | Holds the glass only. Made for a panel by Good Display with the same outline. |

## 10.2"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare G, black, white, yellow and red | `waveshare-10.2-g` | 960×640 | 27 s | [shop](https://www.waveshare.com/10.2inch-e-paper-hat-g.htm) |

- **Sizes in mm:** glass 224 × 157, picture 215.5 × 143.7.
- **Switch:** on the Driver HAT (B), BS on B. A is the wrong one.
- **Manual:** [G](https://www.waveshare.com/wiki/10.2inch_e-Paper_HAT_(G)_Manual)

**Cases:** none found. [Make one](README.md#nothing-fits).

## 9.7"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare E, six colours | `waveshare-9.7-e` | 1120×784 | 30 s | [shop](https://www.waveshare.com/9.7inch-e-paper-e.htm) |

- **Sizes in mm:** glass 210.8 × 154.9, picture 201.6 × 141.1.
- **Manual:** [E](https://docs.waveshare.com/9.7inch_e-Paper_E)

**Cases:** none found. [Make one](README.md#nothing-fits).

## 8.14"

| Panel | Name for `--panel` | Pixels | Refresh | Buy |
|---|---|---|---|---|
| Waveshare E, six colours | `waveshare-8.14-e` | 1024×576 | 25 s | [shop](https://www.waveshare.com/8.14inch-e-paper-e.htm) |

- **Sizes in mm:** glass 191.9 × 119.4, board 194 × 121.5, picture 180.2 × 101.4.
- **Watch out:** it is not a HAT. It comes with a [cable](README.md#panels-with-a-cable-instead-of-a-hat) and uses both chip selects (CE0 and CE1).
- **Manual:** [E](https://docs.waveshare.com/8.14inch_e-Paper_E)

**Cases:** none found. [Make one](README.md#nothing-fits).
