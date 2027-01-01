# Waveshare panels from 7 inches

Waveshare e-ink panels of 7 inches and more, and the PhotoPainter photo frame. Each section gives the `--panel` name, where to buy the panel and what can hold it. A bare panel comes without a driver board and does not work without one.

Back to [Panels, cases and frames](README.md).

## 7.09"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 7.09" E, six colours | `waveshare-7.09-e` | 1600×1200 | 34 s | [HAT+, SKU 36085; bare panel, SKU 36478](https://www.waveshare.com/7.09inch-e-Paper-E.htm), sold |

- **Which one is it:** letter E. The maker gives the picture as 1200×1600, portrait.
- **Sizes:** glass 157.7 × 117 × 0.9 mm, board 65 × 30.5 mm, picture 144 × 108 mm. The board is a separate one.
- **Set before use:** nothing. No switch is known on this board; its SPI mode is set by resistors.
- **Watch out:**
  - The datasheet gives 0 to 50 °C, but a note in it limits the surface of the panel to 10 to 40 °C.
  - It works on the header or with a 10-pin cable. It uses two chip selects (CE0 and CE1), and PWR is BCM 18.
- **Manual:** [7.09" E](https://docs.waveshare.com/7.09inch_e-Paper_E)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 7.3"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 7.3" E, six colours | `waveshare-7.3-e` | 800×480 | 25 s | [HAT, SKU 27875; bare panel, SKU 27863](https://www.waveshare.com/7.3inch-e-paper-hat-e.htm), sold |
| 7.3" F, seven colours | `waveshare-7.3-f` | 800×480 | 35 s | [HAT, SKU 23434; bare panel, SKU 23433](https://www.waveshare.com/7.3inch-e-paper-hat-f.htm), no longer made |
| 7.3" G, black, white, yellow, red | `waveshare-7.3-g` | 800×480 | 16 s | [HAT, SKU 22772; bare panel, SKU 22507](https://www.waveshare.com/7.3inch-e-paper-hat-g.htm), no longer made |

- **Which one is it:** look at the letter in the product name. E has six colours (E6), F has seven colours (ACeP), G has black, white, red and yellow.
- **Sizes:** glass 170.2 × 111.2 × 0.9 mm, board 65 × 30.5 mm, picture 160 × 96 mm. The driver board is a separate one that lies behind the glass. E also has an adapter board.
- **Watch out:**
  - F and G are no longer made. The maker's pages point buyers to E.
  - F works at 15 to 35 °C only.
  - The manuals of F and G say in one place that power and signal need 5 V, and in another that driver boards before V2.1 are for 3.3 V only. On a Raspberry Pi, connect VCC to 3.3 V in both cases, never to 5 V.
- **Manual:** [E](https://www.waveshare.com/wiki/7.3inch_e-Paper_HAT_(E)_Manual), [F](https://www.waveshare.com/wiki/7.3inch_e-Paper_HAT_(F)_Manual), [G](https://www.waveshare.com/wiki/7.3inch_e-Paper_HAT_(G)_Manual)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [FrameOS waveshare.7in3e](https://github.com/FrameOS/cases/blob/main/cases/waveshare.7in3e.scad) by FrameOS | **Yes** for E | Case for the bare panel, stands or hangs. Has Pi Zero pin mounts. Room for the driver HAT is not stated. | MIT |
| [Waveshare 7.3" display frame (Pi Zero 2 & ESP32)](https://makerworld.com/en/models/1924771-waveshare-7-3-display-frame-pi-zero-2-esp32) by beo | **Yes** for E | Hanging frame for panel, HAT and adapter; Zero 2 W or ESP32-S3. Corner screws that are too tight can crack the panel. Do not print the thinnest version: the author has not tested it. | Standard Digital File License |
| [7.3 inch E-ink Paper Frame](https://makerworld.com/en/models/1710103-7-3-inch-e-ink-paper-frame) by hextheboy | **Yes** for E | Frame for the bare panel and a Zero 2 W. The driver HAT is listed as optional. | CC BY-NC-SA |
| [Waveshare 7.3inch E-Ink Frame for Pi Zero](https://makerworld.com/en/models/2694168-waveshare-7-3inch-e-ink-frame-for-pi-zero) by Travthompson | **Yes** for E; **Unclear** for F | Very thick case with a stand: Zero 2 WH, driver HAT, UPS HAT (C), clock, 1000 mAh battery. Screws are a tight fit. The author says he cannot really help others to build it. | CC BY-NC |
| [Frame for Waveshare 7.3" E-Paper Display](https://makerworld.com/en/models/2628826) by uran238 | **Yes** for F (seven colours); **Unclear** for E | Hanging frame for a Zero 2 W. An extra thin part stops the display from moving. | Standard Digital File License |
| [Frame for Waveshare 7.3inch ACeP 7-Color E-Paper E-Ink Display Module, 800×480 Pixels](https://www.printables.com/model/929518-frame-for-waveshare-73inch-acep-7-color-e-paper-e) by ned14 | **Yes** for F | Frame with a stand for panel and connector board; optional Pi Zero and PoE HAT behind. The top sags without supports. The loose panel is fragile. | CC BY-SA |
| [Waveshare Epaper Picture Frame](https://www.thingiverse.com/thing:6370223) by rob-g2-365 | **Yes** for F (seven colours), **not** for a Raspberry Pi | Frame for the panel with its HAT and a board of the author's own with an ATmega328P chip, which you order and solder. Three AAA cells. It goes into a 5×7" photo frame, into which you drill holes. | CC BY-SA |
| [WaveShare E-paper PhotoPainter alt frame](https://www.thingiverse.com/thing:6904162) by MakeSomethingCool | **Probably** for F (seven colours); **Unclear** for E | A new frame for the [PhotoPainter](#photopainter), a photo frame by Waveshare, not a case for the HAT. The page does not say which PhotoPainter. A corner lifted when the author printed it. | CC BY-NC-SA |

No model names the G panel.

Unclear, look before you print: [Waveshare 7.3-inch e-Paper Slim Fit Portrait Frame](https://www.printables.com/model/1595487-waveshare-73-inch-e-paper-slim-fit-portrait-frame), [Seeed 7.3" Spectra insert for IKEA RÖDALM Frame](https://makerworld.com/en/models/2103122-seeed-7-3-spectra-insert-for-ikea-rodalm-frame), [E-paper 7.3" Spectra 6 frame for Pajenicko set](https://www.printables.com/model/1927149-e-paper-73-spectra-6-frame-for-pajenicko-set), [Build a COLOUR E-INK DASHBOARD - Weather / Calendar / Photos / News](https://www.instructables.com/Build-a-COLOUR-E-INK-DASHBOARD-Weather-Calendar-Ph), [Seeed Studio TRMNL 7.5" (OG) DIY Kit IKEA RÖDALM Frame](https://www.printables.com/model/1742021-seeed-studio-trmnl-75-og-diy-kit-ikea-rodalm-frame), [Adapter for Seeed Spectra6 7.3" color epaper panel to fit IKEA RODALM picture frame](https://www.thingiverse.com/thing:7354547). The three Seeed models and the Pajenicko one are made for a panel and a board of another maker, not for a Raspberry Pi.

**Frames:** IKEA RÖDALM 13×18 cm takes the glass, but its mat hides 10 mm of the picture on the left and right and 3 mm at the top and bottom; cut a new one or print an insert. The mats of RÖDALM 21×30 cm and of the deeper VÄSTANHED 20×25 cm hide nothing, but a backing sheet or insert shows above and below the glass. Computed from the sizes, not tried.

## 7.5"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 7.5" HD B, black, white, red | `waveshare-7.5-b-hd` | 880×528 | 21 s | [HAT, SKU 17960](https://www.waveshare.com/7.5inch-hd-e-paper-hat-b.htm), no longer made |
| 7.5" B V2, older driver, black, white, red | `waveshare-7.5-b-v2-old` | 800×480 | 20 s | [HAT, SKU 13505](https://www.waveshare.com/7.5inch-e-paper-hat-b.htm), not in the shop |
| 7.5" B V2, black, white, red | `waveshare-7.5-b-v2` | 800×480 | 26 s, fast 16 s | [HAT, SKU 13505](https://www.waveshare.com/7.5inch-e-paper-hat-b.htm), sold |
| 7.5" B V1, black, white, red | `waveshare-7.5-b` | 640×384 | 16 s | [SKU 13505, now the 800×480 B V2; the link is the page of C](https://www.waveshare.com/7.5inch-e-paper-hat-c.htm), no longer made |
| 7.5" C, black, white, yellow | `waveshare-7.5-c` | 640×384 | 16 s | [HAT, SKU 14229](https://www.waveshare.com/7.5inch-e-paper-hat-c.htm), no longer made |
| 7.5" E, six colours | `waveshare-7.5-e` | 1024×600 | 23 s | [Module, SKU 36147; bare panel, SKU 35932](https://www.waveshare.com/7.5inch-e-paper-e.htm), sold |
| 7.5" H V2, black, white, yellow, red | `waveshare-7.5-h-v2` | 800×480 | 22 s, fast: time not stated | [HAT, SKU 31123; bare panel, SKU 30925](https://www.waveshare.com/7.5inch-e-paper-hat-h.htm), sold |
| 7.5" H V1, black, white, yellow, red | `waveshare-7.5-h` | 800×480 | 22 s | [HAT, SKU 31123; bare panel, SKU 30925](https://www.waveshare.com/7.5inch-e-paper-hat-h.htm), sold |
| 7.5" HD, black and white | `waveshare-7.5-hd` | 880×528 | 5 s | [HAT, SKU 18166](https://www.waveshare.com/7.5inch-hd-e-paper-hat.htm), no longer made |
| 7.5" V2, older, black and white | `waveshare-7.5-v2-old` | 800×480 | 4 s, fast: time not stated | [HAT, SKU 13504](https://www.waveshare.com/7.5inch-e-paper-hat.htm), no longer made |
| 7.5" V2, black and white | `waveshare-7.5-v2` | 800×480 | 4 s, fast 1.5 s, partial 0.4 s | [HAT, SKU 13504; bare panel, SKU 13187](https://www.waveshare.com/7.5inch-e-paper-hat.htm), sold |
| 7.5" V1, black and white | `waveshare-7.5` | 640×384 | 4 s | [HAT](https://www.waveshare.com/7.5inch-e-paper-hat.htm), no longer made |

- **Which one is it:** check the colours first, then the picture size and the label on the back.
  - 880×528: HD (black and white) or HD B (with red).
  - 1024×600, six colours: E.
  - Black and white, 800×480, "V2" label: sold after September 2023 is V2, bought before that is the older V2.
  - Black and white, 640×384, bought before 7 December 2019: V1.
  - With red, 800×480: a "V2" logo (bought after 7 December 2019) or a "V3" logo (after March 2021) means B V2. The maker does not say which panels need the older driver.
  - With red, 640×384, bought before 7 December 2019: B V1.
  - With yellow, 640×384: C.
  - Black, white, yellow and red: H. The maker does not say how to tell H V1 from H V2, and the shop does not say which one it sends.
- **Sizes:** glass 170.2 × 111.2 mm; 1.3 mm thick on HD and HD B, 0.9 mm on E, 1.2 mm on the others. Board 65 × 30 mm (B V2), 65 × 30.2 mm (black and white V2), 65 × 30.5 mm (E, H). Picture 163.2 × 97.9 mm, on E 163.8 × 97.2 mm. On the HAT versions the driver board is a separate one that lies behind the glass.
- **Set before use:**
  - Driver HAT, "Display Config" on B (0.47R): V2, older V2, V1, B V2, older B V2 and B V1. The maker's table does not tell V1 from V2, and does not list C, HD or HD B.
  - H, on the Driver HAT (B): put the BS switch on B (4-wire). A is 3-wire.
  - E has no switch to set.
- **Watch out:**
  - The old versions had the same names and SKUs as the new ones. SKU 13504 (black and white) and SKU 13505 (B) now sell the 800×480 versions. Check the picture size and the label before you buy a used panel.
  - The manual of the black and white V2 also gives a "screen" size of 177.2 × 118.2 mm and does not say what it is. Measure your panel before you print.
  - If you use a cable and the board has a PWR pin, connect it too (BCM 18). E is not a HAT: it connects with a 10-pin cable and uses two chip selects (CE0 and CE1).
  - After storage in the cold, keep the black and white V2 at 25 °C for 6 hours before use. Do not update the black and white HD in direct sunlight.
- **Manual:** [HD B](https://www.waveshare.com/wiki/7.5inch_HD_e-Paper_HAT_(B)), [B V2](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_(B)_Manual), [B V1 and C](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_(C)), [E](https://docs.waveshare.com/7.5inch_e-Paper_E), [H](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_(H)_Manual), [HD](https://www.waveshare.com/wiki/7.5inch_HD_e-Paper_HAT), [V2](https://www.waveshare.com/wiki/7.5inch_e-Paper_HAT_Manual), [V1 specification](https://files.waveshare.com/upload/b/b6/7.5inch-e-paper-specification.pdf)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Weather E-Ink 7.5inch Display](https://makerworld.com/en/models/2285672-weather-e-ink-7-5inch-display) by dbunndesign | **Yes** for V2; **Probably** for older V2 | Frame with a stand for the HAT kit, panel slides in from the top. Zero 1 or 2 WH under the HAT. Take care with the flat cable. | MakerWorld Exclusive License; the description says CC BY-NC-SA 4.0 for the STL files |
| [Wetter ePaper Ikea Rödalm 13×18 cm Bilder-Rahmen](https://makerworld.com/models/2033861) by BliBluBla | **Yes** for V2; **Probably** for older V2 | RÖDALM insert, hangs; HAT wired to an ESP32 (not a Pi), one or two 18650 cells. **No protection against reversed or too high voltage.** Two cells must be identical and at the same voltage. Do not kink the flat cable. | CC BY-NC-SA (MakerWorld); the author's GitHub files are MIT |
| [Waveshare 7.5inch E-Ink Display 5X7 Frame](https://makerworld.com/en/models/3360825-waveshare-7-5inch-e-ink-display-5x7-frame) by TheHolyTroller | **Yes** for V2; **Probably** for older V2 | RÖDALM 5×7" insert for the bare panel and the Waveshare ESP32 driver board (not a Pi). | MakerWorld Exclusive License |
| [Mid-Century 7.5" E-Paper Display Case (Waveshare)](https://makerworld.com/en/models/3409295-mid-century-7-5-e-paper-display-case-waveshare) by JustPrintIt | **Yes** for V2; **Probably** for older V2 | Case with a stand for the HAT kit and a Zero W or Zero 2 W. Do not overtighten the mask screws over the glass. Needs a print bed of 256 mm. | Standard Digital File License |
| [Ikea RÖDALM - eInk frame insert for 13x18cm / 5″x7″ picture frames by Nerdiy.de](https://www.printables.com/model/1357158-ikea-rodalm-eink-frame-insert-for-13x18cm-5x7-pict) by Nerdiy.de | **Yes** for V2; **Probably** for older V2 | RÖDALM 13×18 insert for a XIAO ESP32-C3 board (not a Pi) with a 14500 battery. | Standard Digital File License |
| [PiPaper Frame – E-Ink Wall Dashboard](https://www.hackster.io/ripplequbits/pipaper-frame-e-ink-wall-dashboard-photo-frame-58423b) by ripplequbits | **Yes** for V2; **Probably** for older V2 | Hanging frame for the HAT kit and a Zero 2 W. Four M3×10 screws. The parts list has a TP4056 charger for an 18650 cell. | CC BY-NC-SA |
| [Waveshare 7.5inch e-paper display case](https://www.thingiverse.com/thing:4204655) by midrag | **Yes** for V2; **Probably** for older V2; **Unclear** for B V2 | Case for the bare panel, its driver HAT and an ESP32 (not a Pi). The page says it may fit other 7.5" panels by Waveshare. Needs supports. | CC BY-NC-SA |
| [Rámeček pro ePaper 7.5" Waveshare i Good Display, v2](https://www.printables.com/model/546762) (and [v1](https://www.printables.com/model/541552)) by MultiTricker | **Yes** for V2 and older V2 | Frame that hangs, for the bare panel and a LaskaKit ESPInk board (ESP32, not a Pi) with a LiPo. M2.2×5 screws; v1 also needs hot glue on the panel. In Czech. | CC BY 4.0 |
| [Inky Calendar Ikea Frame Mounting Parts](https://www.thingiverse.com/thing:4159363) by Ribitsch | **Yes** for B V2; **Probably** for V2 and older V2; **No** for the 640×384 panels | Not a case: parts that hold the bare panel, a Zero and the HAT in an IKEA RIBBA 13×18 cm frame, no longer made. An insert centres the panel. You cut the white mat. | CC BY-NC |
| [E-Ink Frame for Waveshare 7.5inch e-Paper HAT (H)](https://www.printables.com/model/1558397-e-ink-frame-for-waveshare-75inch-e-paper-hat-h) by Dan (@danb) | **Yes** for H; V1 or V2 is not said | Frame with a stand, upright or lying, for the panel with its HAT and a Raspberry Pi. M3 bolts, thin cardboard behind the panel. Only the changed parts: the others come from DIY Machines' "Build a COLOUR E-INK DASHBOARD". | GPL-3.0 |
| [Waveshare 7,5 inch 640x384 E-Ink front](https://www.thingiverse.com/thing:3119634) by chaosraser | **Yes** for V1: the title says 640×384 | A simple housing; HAT or bare panel is not said. No supports. In German. | CC BY |
| [7.5inch e-Paper Raw Panel Case](https://www.waveshare.com/7.5inch-e-paper-case.htm) by Waveshare | **Yes** for C and HD B; **Probably** for B V1, B V2, older B V2, V2 and older V2: the list names no version; **Unclear** for V1, HD | Case to buy, for the bare panel only, not the HAT versions. No board included; room for your own. Add foam padding. | not stated, $4.59 |
| [FrameOS waveshare.7in5](https://github.com/FrameOS/cases/blob/main/cases/waveshare.7in5.scad) by FrameOS | **Probably** for V2 and older V2 | Case for the bare panel, stands or hangs. The Pi pin mounts are turned off in the file. | MIT |
| [ePaper Display Frame (Waveshare 7.5 in)](https://www.thingiverse.com/thing:4807262) by Cybernetic | **Probably** for V2 and older V2 | Frame with M2 inserts and screws. It does not enclose the electronics; a maker would add a box. No supports. | CC BY |
| [Waveshare 7.5 Inch Photo Frame](https://www.thingiverse.com/thing:6948295) by rkaelle | **Probably** for V2 and older V2 | Two parts, for the HAT kit and a Zero 2 W. Four M2.5 screws and nuts. | CC BY-SA |
| [Waveshare 7.5" e-paper weather display](https://www.thingiverse.com/thing:3996613) by dimock | **Probably** for V2 and older V2 | Hanging case for the panel, the Waveshare ESP32 driver board (not a Pi) and a LiPo. The page says a Zero W works if it stays plugged in. Ream the screw holes; one maker sanded 1 mm off an inner edge. | CC BY |
| [Waveshare 7.5" E-Ink Display Frame for IKEA Skadis](https://makerworld.com/en/models/2077330-waveshare-7-5-e-ink-display-frame-for-ikea-skadis) by dgurkaynak | **Probably** for V2; **Unclear** for older V2 | Hanging mount for the bare panel and the Waveshare ESP32 Driver Board Rev 3 (not a Pi). | CC BY-NC |
| [7.5inch E-ink display for Raspberry Pi 5](https://makerworld.com/en/models/3330843-7-5inch-e-ink-display-for-raspberry-pi-5) by Red7rocks | **Probably** for V2; **Unclear** for older V2 | Case for the HAT kit and a Pi 5 with NVMe HAT and Active Cooler. Very tight: fit the power button before the Pi, the display driver last. | MakerWorld Exclusive License |
| [Rasperry Pi Zero 7.5 eInk Waveshare Frame/Case](https://www.printables.com/model/391336-rasperry-pi-zero-75-eink-waveshare-framecase) by Ben | **Probably** for V1; **Unclear** for V2 and older V2 | Case with a stand for a Pi Zero W. Designed before May 2020; the author's code drives a 640×384 panel. | CC BY-NC-SA |
| [Inkycal PiSugar case](https://makerworld.com/en/models/622553-inkycal-pisugar-case) by Ace | **Probably** for B V2; **Unclear** for V2 and older V2 | Case for the bare panel, a Zero W (not WH) and a PiSugar; you must take the metal plates off its battery. The driver board must be under 1 cm high; a taller one could damage the display. | Standard Digital File License |

No model in this table names E.

Unclear, look before you print: [Waveshare 7.5 inch e-paper case](https://makerworld.com/en/models/787533-waveshare-7-5-inch-e-paper-case), [Desktop E-Ink Display Frame](https://makerworld.com/en/models/1742080-desktop-e-ink-display-frame), [Waveshare 7.5" E-Paper im IKEA RÖDALM Rahmen](https://makerworld.com/en/models/3526064-waveshare-7-5-e-paper-in-ikea-rodalm-frame), [e-ink display frame](https://makerworld.com/en/models/1384741-e-ink-display-frame), [Equivalent cadre ikea 7.5' pour ecran eink/epaper](https://makerworld.com/en/models/1032547-equivalent-cadre-ikea-7-5-pour-ecran-eink-epaper), [WaveShare 7.5" e-Paper case - symmetrical borders](https://www.printables.com/model/219811-waveshare-75-e-paper-case-symmetrical-borders), [Case for Waveshare 7.5" e-paper weather display](https://www.printables.com/model/222837-case-for-waveshare-75-e-paper-weather-display), [Waveshare 7.5 inch ePaper case for DFRobot Firebeetle](https://www.printables.com/model/967206-waveshare-75-inch-epaper-case-for-dfrobot-firebeet), [Waveshare e-paper 7.5 inch Module Table frame holder / case](https://www.printables.com/model/845615-waveshare-e-paper-75-inch-module-table-frame-holde), [Minimal Waveshare 7.5 in E-Paper Display Frame](https://www.printables.com/model/1450561-minimal-waveshare-75-in-e-paper-display-frame), [7.5 inch ePaper/EInk Display frame for wall mounting](https://www.thingiverse.com/thing:4868362) (says only "7.5 inch"), [Housing for 7.5 E-INK Display](https://www.thingiverse.com/thing:6666148) (made for the three-colour panel, not the black and white one; for an ESP32), [Seeed Studio TRMNL 7.5" (OG) DIY Kit IKEA RÖDALM Frame](https://www.printables.com/model/1742021-seeed-studio-trmnl-75-og-diy-kit-ikea-rodalm-frame). The last one is made for a panel and a board of Seeed; to protect the glass, do not use longer screws than the author names, and put the board and battery into the inner frame before it goes into the outer frame.

**Frames:** for all versions but E, IKEA RÖDALM 13×18 cm takes the glass, but its mat hides 11.6 mm of the picture on the left and right and 4 mm at the top and bottom; cut a new one or print an insert. Somebody has built a V2 panel with an ESP32 into this frame. The mats of RÖDALM 21×30 cm and of the deeper VÄSTANHED 20×25 cm hide nothing, but a backing sheet or insert shows above and below the glass. All else is computed from the sizes, not tried.

## 8.14"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 8.14" E, six colours | `waveshare-8.14-e` | 1024×576 | 25 s | [Module, SKU 36297; bare panel, SKU 36296](https://www.waveshare.com/8.14inch-e-paper-e.htm), sold |

- **Sizes:** glass 191.9 × 119.4 mm, board 194 × 121.5 mm, picture 180.2 × 101.4 mm. The glass sits on the board, so a case must take the size of the board.
- **Watch out:**
  - It is not a HAT: it connects with a 10-pin MX1.25 cable. It uses both chip select lines (CE0 and CE1).
  - The maker gives two picture sizes: 1024×576 in the manual, 1024×600 in its code repository.
- **Manual:** [8.14" E manual](https://docs.waveshare.com/8.14inch_e-Paper_E)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 9.7"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 9.7" E, six colours | `waveshare-9.7-e` | 1120×784 | 30 s | [HAT+, SKU 35923; bare panel, SKU 35922](https://www.waveshare.com/9.7inch-e-paper-e.htm), sold |

- **Sizes:** glass 210.8 × 154.9 mm, driver board 65 × 30.5 mm, picture 201.6 × 141.1 mm. The driver board is a separate one that lies behind the glass.
- **Manual:** [9.7" E manual](https://docs.waveshare.com/9.7inch_e-Paper_E)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 10.2"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 10.2" G, black, white, yellow and red | `waveshare-10.2-g` | 960×640 | 27 s | [HAT, SKU 31124; bare panel, SKU 30914](https://www.waveshare.com/10.2inch-e-paper-hat-g.htm), sold |

- **Sizes:** glass 224 × 157 mm, driver board 65 × 30.5 mm, picture 215.5 × 143.7 mm. The driver board is a separate one that lies behind the glass.
- **Set before use:** on the Driver HAT (B), set the BS selector to B (GND, 4-line SPI). A is 3-line SPI.
- **Manual:** [10.2" G manual](https://www.waveshare.com/wiki/10.2inch_e-Paper_HAT_(G)_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

**Frames:** IKEA RÖDALM 30×40 cm takes the glass and its mat hides nothing, but the opening is wider than the glass, so a backing sheet or insert shows around it. RÖDALM 21×30 cm takes the glass only with the mat left out, and what the edge of the frame then hides is not known. Computed from the sizes, not tried.

## 10.85"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 10.85" G, black, white, yellow and red | `waveshare-10.85-g` | 1360×480 | 21 s, fast: time not stated | [HAT+, SKU 29792; bare panel, SKU 30411](https://www.waveshare.com/10.85inch-e-paper-hat-plus-g.htm), sold |
| 10.85", black and white | `waveshare-10.85` | 1360×480 | 3.5 s | [HAT+, SKU 29790; bare panel, SKU 31706](https://www.waveshare.com/10.85inch-e-paper-hat-plus.htm), sold |

- **Which one is it:** the version with the letter (G) shows black, white, yellow and red. The version without a letter is black and white. Both have a HAT+ board.
- **Sizes:** glass 270.6 × 105.9 mm, driver board 65 × 30.5 mm, picture 259.8 × 91.7 mm. The driver board is a separate one that lies behind the glass.
- **Watch out:**
  - The shop page of the black and white version recommends the (G) instead. The (G) needs about 21 s for a picture, the black and white one 3.5 s.
  - Both use two chip selects (CE0 and CE1). If you buy the bare panel, you need a driver board with two chip selects.
- **Manual:** [10.85" G manual](https://www.waveshare.com/wiki/10.85inch_e-Paper_HAT+_(G)_Manual), [10.85" black and white manual](https://www.waveshare.com/wiki/10.85inch_e-Paper_HAT+_Manual)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [EPaper Dashboard Waveshare 10.85''](https://makerworld.com/en/models/2322517-epaper-dashboard-waveshare-10-85) by mike_sevbo | **Yes** for black and white. **Probably** for (G): same outline, cable and latch position not compared | Case for glass, driver HAT and Zero 2 W or Zero 1 W. Disconnect the glass from the HAT first and slide it in without force. Hold its latch with hot glue or strong tape, never super glue. Check that the parts fit your print bed. | MakerWorld Exclusive License |
| [Stand for GDEM1085Z51 1360x480 10.85inch Black,White,Red e-paper display](https://www.printables.com/model/1120620-stand-for-gdem1085z51-1360x480-1085inch-blackwhite) by mhwlng | **Probably**, both: made for a Good Display panel with the same outline | Stand for the glass, with no board inside. The author's ESP32 board sits in a separate box from another model. | CC BY-NC-SA |

**Frames:** IKEA RÖDALM 30×40 cm takes the glass and its mat hides nothing, but the opening is wider than the glass, so a backing sheet or insert shows around it, mostly above and below. RÖDALM 21×30 cm takes the glass only with the mat left out, and what the edge of the frame then hides is not known. Computed from the sizes, not tried.

## 13.3"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 13.3" B, black, white and red | `waveshare-13.3-b` | 960×680 | 22 s | [HAT, SKU 27236; bare panel, SKU 27112, not on sale](https://www.waveshare.com/13.3inch-e-paper-hat-b.htm), no longer made |
| 13.3" E, six colours | `waveshare-13.3-e` | 1600×1200 | 19 s | [HAT+, SKU 29355; bare panel, SKU 29353](https://www.waveshare.com/13.3inch-e-paper-hat-plus-e.htm), sold |
| 13.3" K, black and white | `waveshare-13.3-k` | 960×680 | 5 s | [HAT, SKU 25726](https://www.waveshare.com/13.3inch-e-paper-hat-k.htm), sold |

- **Which one is it:** look for the letter. (B) is black, white and red, 960×680. (E) has six colours, 1600×1200. (K) is black and white, 960×680, with 4 grey levels.
- **Sizes:**
  - (B) and (K): glass 286.3 × 212.3 mm, driver board 65 × 30.2 mm, picture 275.5 × 195.2 mm.
  - (E): glass 284.7 × 208.8 mm, driver board 65 × 30.5 mm, picture 270.4 × 202.8 mm.
  - The driver board is a separate one that lies behind the glass.
- **Set before use:** (B): set "Display Config" on the Driver HAT to A (3R). (K): the manual does not say how to set its Driver HAT (B). On the Driver HAT (B) of the 10.2" G, B is 4-wire and A is 3-wire.
- **Watch out:**
  - (B) is no longer made, although the shop does not mark SKU 27236 as unavailable. The maker points new buyers to the (E), which has another glass size and other colours.
  - (B) and (K): Driver HATs from Rev2.3 have a PWR pin that powers the board. If you use a cable, connect it to GPIO18 or 3.3 V.
  - (E): the manual gives 1600×1200, but the datasheet and the driver are portrait, 1200×1600.
- **Manual:** [13.3" B manual](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT_(B)_Manual), [13.3" E manual](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT+_(E)_Manual), [13.3" K manual](https://www.waveshare.com/wiki/13.3inch_e-Paper_HAT_(K)_Manual)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [FrameOS waveshare.13in3e](https://github.com/FrameOS/cases/blob/main/cases/waveshare.13in3e.scad) by FrameOS | **Yes** for (E): the author names this panel | Case for the glass that hangs. Pin mounts for a Pi Zero, a cable gap on the right. The outside is about 333 × 266 mm (computed): it needs a large print bed. | MIT |
| [WaveShare 13.3"E 6-color e-ink Spectra parametric case with kickstand](https://www.printables.com/model/1189455-waveshare-133e-6-color-e-ink-spectra-parametric-ca) by Marius Andra | **Yes** for (E): the author names this panel | Case with a kickstand, in several depths from 6 to 24 mm. Room for a board is not described. The print can warp at the top and curl at the bottom. | CC BY |
| [FrameOS waveshare.13in3e.s3.photopainer](https://github.com/FrameOS/cases/blob/main/cases/waveshare.13in3e.s3.photopainer.scad) by FrameOS | **Yes** for (E) glass, **not** for a Raspberry Pi | Case that hangs, for the ESP32-S3 board of the PhotoPainter. The pin mounts for a Pi are turned off. About 357 × 290 mm outside (computed): needs a very large print bed. | MIT |
| [E‑Ink Painting Frame for Seeed Studio 13.3" Spectra 6 (Fits IKEA Lomviken 30×40)](https://www.printables.com/model/1588184-e-ink-painting-frame-for-seeed-studio-133-spectra) by Lucas | **Unclear** for (E): made for a Seeed panel, no glass size given | Insert for IKEA LOMVIKEN 30×40 cm with a new mat; XIAO EE02 board, no Pi. Cut the backboard, bend the clips, keep the hanging nail off the LiPo battery. Check where your flat cable comes out. | CC BY |

Unclear, look before you print: [IKEA RODALM Hack: 13.3" Spectra E-Ink Frame Mounts (XIAO EE02)](https://cults3d.com/:3999806) (for a Seeed kit, not a Raspberry Pi; Waveshare is not named).

No model has been found for the (B) and the (K). [Make one](README.md#nothing-fits).

**Frames:**

- (B) and (K): IKEA RÖDALM 30×40 cm takes the glass. Its mat hides nothing and a narrow blank edge shows around the picture. The opening is 1.8 mm wider than the glass on the left and right, so a backing sheet or insert shows there. Computed from the sizes, not tried.
- (E): the mat of RÖDALM 30×40 cm hides 1.4 mm of the picture at the top and bottom, and the opening is 2.7 mm wider than the glass on the left and right. RÖDALM 21×30 cm takes the glass with the mat left out, with only 1.2 mm to spare in height, and what the edge of the frame then hides is not known. Computed from the sizes, not tried.

## PhotoPainter

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| PhotoPainter 7.3" for the Raspberry Pi Zero, six colours | `waveshare-photopainter-7.3-e` | 800×480 | 12 s | [Photo frame without a Raspberry Pi: SKU 33137 with battery, SKU 33280 without](https://www.waveshare.com/rpi-zero-photopainter-acce.htm), sold |

- **Which one is it:** the product is a whole photo frame for a Raspberry Pi Zero 2 WHC, not a HAT for other boards. There is also a PhotoPainter with an ESP32-S3 board; this name is not for that one.
- **Sizes:** whole frame 214 × 154 × 32 mm, picture 160 × 96 mm.
- **Watch out:**
  - The two kinds on sale come without a Raspberry Pi: buy a Zero 2 WHC too. The kinds with a Zero 2 WHC (SKU 33398 with battery, SKU 33508 without) are listed, but not on sale.
  - PWR is BCM 27, not 18. The maker's general demo must be changed for this frame.
  - The manual says to wait more than half an hour between image generations on the Zero, because of memory and heat.
- **Manual:** [PhotoPainter](https://www.waveshare.com/wiki/RPi_Zero_PhotoPainter)

No model is known to fit. [Make one](README.md#nothing-fits).

Unclear, look before you print: [WaveShare E-paper PhotoPainter alt frame](https://www.thingiverse.com/thing:6904162) (the page does not say which PhotoPainter).

**Frames:** it comes with its own frame. That frame hides nothing of the picture and shows a blank edge of 7 mm on the left and right and 9 mm at the top and bottom (computed from the sizes).
