# Inky panels by Pimoroni

Inky panels are e-ink boards that plug onto the 40-pin header of a Raspberry Pi. An Inky tells its name by a small memory chip, the EEPROM. Some of the first pHAT and wHAT boards have none and need `--panel`.

Back to [Panels, cases and frames](README.md).

For every Inky:

- The panel is thin glass. Do not drop it or press on it. Hold the board by its edges.
- Switch the Pi off and unplug it before you attach or remove the board.
- Six-colour Impression: peel the brown film off the four threaded mounting points before you screw in the standoffs.
- A Zero plugs straight in. For a full-size Pi, the wHAT and the Impression come with a booster header and standoffs.

## 2.13" (pHAT)

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.13" first boards, black and white | `inky-phat-black` | 212×104 | 15 s | [SKU PIM368](https://thepihut.com/products/inky-phat), no longer made |
| 2.13" first boards, black, white and red | `inky-phat-red` | 212×104 | 15 s | [SKU PIM299](https://thepihut.com/products/inky-phat), no longer made |
| 2.13" first boards, black, white and red, high temperature | `inky-phat-red-ht` | 212×104 | 15 s | [SKU PIM299](https://thepihut.com/products/inky-phat), no longer made |
| 2.13" first boards, black, white and yellow | `inky-phat-yellow` | 212×104 | 15 s | [shop](https://thepihut.com/products/inky-phat), no longer made, SKU not known |
| 2.13" SSD1608, black and white | `inky-phat-ssd1608-black` | 250×122 | 15 s | [SKU PIM368](https://thepihut.com/products/inky-phat), no longer made |
| 2.13" SSD1608, black, white and red | `inky-phat-ssd1608-red` | 250×122 | 15 s | [SKU PIM299](https://thepihut.com/products/inky-phat), no longer made |
| 2.13" SSD1608, black, white and yellow | `inky-phat-ssd1608-yellow` | 250×122 | 15 s | [shop](https://thepihut.com/products/inky-phat), no longer made, SKU not known |
| 2.13", black, white, yellow and red | `inky-phat-jd79661` | 250×122 | 20 s | [SKU PIM784](https://shop.pimoroni.com/products/inky-phat), sold out at the maker |

- **Which one is it:**
  - First boards: 212×104 pixels, made before late 2020. The back of a board can read "Red & black e-paper 212x104 pixels". EEPROM variant 1 (red, high temperature), 4 (black) or 5 (yellow), or no EEPROM. A red one without an EEPROM is `inky-phat-red`.
  - SSD1608: 250×122 pixels, shipped from late 2020. EEPROM variant 10 (black), 11 (red) or 12 (yellow).
  - Four colours: shipped from August 2025. EEPROM variant 23.
  - The SKU does not tell first boards from SSD1608: PIM299 and PIM368 stand for both. If you buy a used one, ask for the number of pixels.
- **Sizes:** picture 48.5 × 23.8 mm. SSD1608 and four colours: glass 59.2 × 29.2 mm, board 65 × 30.5 mm (the shop text says 30 mm). Glass and board sizes of the first boards are not stated.
- **Watch out:**
  - The shop page of the older boards, The Pi Hut, also lists the four-colour version and has had it when the maker was sold out. Check the variant before you order.
  - The maker's shop says that its current library does not drive the original V1 pHAT. The README of that library says that older boards without EEPROM work. Which boards count as V1 is not stated.
  - Take the name with the colour of your panel.
  - The maker's guide says the picture may fade over a day or so without power.
- **Manual:** [Getting started with Inky pHAT](https://learn.pimoroni.com/article/getting-started-with-inky-phat)

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Enclosure for pimoroni Inky pHAT (ePaper/eInk/EPD) and raspberry pi zero](https://cults3d.com/en/3d-model/gadget/enclosure-for-pimoroni-inky-phat-epaper-eink-epd-and-raspberry-pi-zero-v19) by printminion | **Yes** for the first boards and SSD1608 (the page names PIM299); **Unclear** for four colours | Paid, US$3.98 or more. Case for a Zero 2 W; the author says a Zero should work but did not test it. The page says it is not a standard fit: the wiring is very tight to keep it slim. | Cults PU (private use) |
| [Inky pHAT case (with RaspberryPi Zero)](https://www.printables.com/model/14484-inky-phat-case-with-raspberrypi-zero) by Cesare | **Probably** for the first boards; **Unclear** for SSD1608 and four colours | Case for a Zero, clicks together without screws. The HDMI port cannot be reached; camera, SD card and both USB ports can. | CC BY-SA |
| [Raspberry Pi Zero W Inky Phat Frame A v1.1](https://www.thingiverse.com/thing:3955083) by mgancarzjr | **Probably** for the first boards; **Unclear** for SSD1608 and four colours | Frame that holds the pHAT level above a Zero W, made to fit a PiSugar battery. M2.5 screws. A resin print that the author calls very delicate: pry it off the printer with care. | CC BY-NC-SA |

## 4"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| Impression 4", six colours | `inky-impression-4-e640` | 600×400 | 12 s | [SKU PIM789](https://shop.pimoroni.com/products/inky-impression?variant=56039376912763), sold |
| Impression 4", seven colours | `inky-impression-4-uc8159` | 640×400 | 30 s | [SKU PIM600](https://shop.pimoroni.com/products/inky-impression-4), no longer made |

- **Which one is it:**
  - Six colours: the back reads 4.0" SPECTRA and 600x400 pixels. The buttons are on the back. EEPROM variant 25.
  - Seven colours: the back reads 640x400 pixels and 97x69mm overall. The buttons are on the side. EEPROM variant 15 or 16.
- **Sizes:**
  - Six colours: glass 99 × 66 mm, board 103 × 78 mm (the shop table says 103.4 mm wide), picture 84.6 × 56.4 mm. The picture sits about 2 mm off the middle of the board, left to right.
  - Seven colours: board 96.8 × 68.7 mm, picture 86.4 × 54 mm. The glass size is not stated.
- **Watch out:**
  - The two boards differ in size and in the place of the buttons. Check which one a case is made for.
  - Do not use screws longer than those supplied: the display can be damaged. The maker says this for the seven-colour version.
- **Manual:** [Getting started with Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Inky Impression Bezels](https://www.printables.com/model/1727444-inky-impression-bezels) by Pimoroni | **Yes**, six colours | Front frame (bezel) from the maker of the panel, without back or stand. M2 screws, length not stated. | BSD License |
| [Inky Impression 4" case (2025 model)](https://makerworld.com/en/models/2351279-inky-impression-4-case-2025-model) by Honza | **Yes**, six colours, by its title ("2025 model"), but its text says "7 colour"; **Unclear** for seven colours | Compare the size with your board before you print. Case for a Zero W, no battery. The author says the buttons are temperamental and the screen should be held better. | CC BY-NC-SA |
| [PiInk stand 4.0 inch](https://github.com/tlstommy/PiInk) by tlstommy | **Yes**, seven colours; **Unclear** for six colours | Stand for a Zero; other Pi models work too. No battery. Uses the supplied standoffs and screws. | MIT |
| [Desktop Case for pimoroni Inky Impression 4" [PIM600] (7 colour) and Raspberry Pi Zero/3 A+](https://cults3d.com/en/3d-model/gadget/desktop-case-for-pimoroni-inky-impression-4-7-colour-epaper-eink-hat-and-raspberry-pi-zero-3-a) by printminion | **Yes**, seven colours; **No** for six colours | Paid, US$3.98 or more. Case for a Zero 2 W; the author says a Zero should work but did not test it. The page says it will not fit the six-colour PIM789, because the board has other sizes. Hold the display by the edges of its board. | Cults PU (private use) |

**Frames:** IKEA RÖDALM 10×15 cm takes either board, and its mat hides none of the picture. The mat opening is wider than the board, so a backing sheet or an insert is seen on the left and right. Computed from the sizes, not tried.

## 4.2" (wHAT)

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 4.2" first boards, black and white | `inky-what-black` | 400×300 | 25 s | [SKU PIM432](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" first boards, black, white and red | `inky-what-red` | 400×300 | 25 s | [SKU PIM408](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" first boards, black, white and red, high temperature | `inky-what-red-ht` | 400×300 | 25 s | [SKU PIM408](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" first boards, black, white and yellow | `inky-what-yellow` | 400×300 | 25 s | [SKU PIM433](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" SSD1683, black and white | `inky-what-ssd1683-black` | 400×300 | 25 s | [SKU PIM432](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" SSD1683, black, white and red | `inky-what-ssd1683-red` | 400×300 | 25 s | [SKU PIM408](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" SSD1683, black, white and yellow | `inky-what-ssd1683-yellow` | 400×300 | 25 s | [SKU PIM433](https://thepihut.com/products/inky-what-epaper-eink-epd), no longer made |
| 4.2" JD79668, black, white, yellow and red | `inky-what-jd79668` | 400×300 | 20 s | [SKU PIM785](https://shop.pimoroni.com/products/inky-what), sold out at the maker |
| 4.2" SSD2683, black, white, yellow and red | `inky-what-ssd2683` | 400×300 | 20 s | [SKU PIM785](https://shop.pimoroni.com/products/inky-what), sold out at the maker |

- **Which one is it:** The maker states no visible mark, and the SKU does not tell it either: first boards and SSD1683 share their SKUs, and so do JD79668 and SSD2683. Only the EEPROM tells them apart. The script `examples/identify.py` of the maker's library reads it.
  - First boards: variant 2 (yellow), 3 (black), 6, 7 or 8 (red), or no EEPROM.
  - SSD1683: variant 17 (black), 18 (red) or 19 (yellow). The maker's library supports them since September 2022.
  - Four colours, shipped from August 2025: variant 24 is JD79668, variant 28 is SSD2683.
- **Sizes:** board 91 × 77 mm, picture 84.8 × 63.6 mm. The glass size is not stated.
- **Watch out:**
  - Take the name with the colour of your panel. With a wrong name, a first board gets the voltages of another colour.
  - Red first boards: the maker's list calls EEPROM variant 7 the high-temperature one, but its driver treats variant 6 as such.
  - The Pi Hut, a reseller, has had the four-colour version (PIM785) when the maker was sold out.
  - The maker's guide says the picture may fade over a day or so without power, although the shop says it stays.
- **Manual:** [Getting started with Inky wHAT](https://learn.pimoroni.com/article/getting-started-with-inky-what)

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Spacious Enclosure for Pimoroni Inky wHAT (ePaper/eInk) and Raspberry Pi Zero](https://www.printables.com/model/351021-spacious-enclosure-for-pimoroni-inky-what-epaperei) by ACDawg | **Probably** for the first boards and SSD1683; **Unclear** for four colours | Case for a Zero. The author calls it not polished and says the original back covers are very thin and hard to work with. | CC BY-NC-SA |
| [Inky wHAT Pibow Add-on](https://www.thingiverse.com/thing:3711995) by DanieleQ | **Probably** for the first boards; **Unclear** for SSD1683 and four colours | Not a print: four layers of 3 mm acrylic, cut with a laser. It sits on a Raspberry Pi case that leaves the pin header open. M3 nylon screws. The author calls it work in progress; you may need a header extension. | CC BY-NC-SA |
| [Inky wHAT frame for Raspberry Pi Zero](https://makerworld.com/en/models/1820829-inky-what-frame-for-raspberry-pi-zero) by Tom's Filament Adventures | **Unclear**: names no version | Stand for a Zero, no screws or glue. Bend the power cable of the Pi so that it does not tip the frame over. | CC0 |

**Frames:** IKEA RÖDALM 10×15 cm takes the board, and its mat hides none of the picture. The mat opening is wider than the board, so a backing sheet or an insert is seen on the left and right. Computed from the sizes, not tried.

## 5.7"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| Impression 5.7", seven colours | `inky-impression-5.7-uc8159` | 600×448 | 30 s | [SKU PIM534](https://shop.pimoroni.com/products/inky-impression-5-7), no longer made |

- **Sizes:** board 125.4 × 99.5 mm, picture 114.9 × 85.8 mm. The glass size is not stated.
- **Watch out:**
  - Do not use standoffs or bolts with longer threads than those supplied: the display can be damaged.
  - Colours are less vibrant when the screen is cold.
  - On a Pi 400 the shop suggests a GPIO extension cable.
- **Manual:** [Getting started with Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Inky Impression 5.7" Frame + Buttons](https://www.printables.com/model/603008-inky-impression-57-frame-buttons) by Gadjet | **Yes**: the author names this panel | Frame for a Zero, in two variants: with and without printed buttons. Two M2 bolts. | CC BY-NC-SA |
| [inky-impression-frame (mount inside a photo frame)](https://github.com/apinkney97/inky-impression-frame) by apinkney97 | **Yes**: the author names this panel | Insert for a photo frame that takes a 126.5 × 177.5 × 5.1 mm mount. Zero, side buttons. | MIT |
| [Simple Frame for Pimoroni Inky Impression 5.7"](https://www.thingiverse.com/thing:5190148) by timstaana | **Yes**: the author names this panel | Frame for a Zero, without screws: it holds by friction at the buttons and a chip in a corner. A cable can run up or down. A comment says that a full-size Pi does not fit. | CC BY |
| [PiInk stand](https://github.com/tlstommy/PiInk) by tlstommy | **Yes**: the project has a 5.7" stand | Stand for a Zero; other Pi models work too. No battery. Uses the supplied standoffs and screws. | MIT |
| [Build without a printer: 5.7" Inky in an IKEA RIBBA 10x15 cm frame](https://erikdevries.com/posts/diy-color-e-ink-picture-frame) by Erik de Vries | **Yes**: the author names this panel | Nothing to print. IKEA RIBBA 10×15 cm (no longer made), Zero W. Most of the back is cut away. The frame cuts off parts of the top and bottom of the picture. | not stated |
| [LEGO stand (impression-clock), building instructions](https://github.com/pikesley/impression-clock?tab=readme-ov-file#making-the-stand) by pikesley | **Probably**: the picture size matches | LEGO stand for a Zero W, held by tape on the back of the screen. Only a photo and a link to the tape, no building instructions. | MIT |
| [Inky Impression Case](https://github.com/scripsi/inky-impression-case) by scripsi | **Probably**: the board size matches | Case for a Zero W, no battery, side buttons. Stands or hangs. | MIT |
| [Stand for Picture frame for pimoroni Inky Impression](https://www.printables.com/model/70459-stand-for-picture-frame-for-pimoroni-inky-impressi) by ressu | **Probably**: names no size, but is older than the 7.3" boards | Stand only: it needs printminion's frame. A Pi 4 fits; hole for its power cable. | CC BY |
| [Pimoroni Inky Impression Case](https://makerworld.com/en/models/1382480-pimoroni-inky-impression-case) by user_345639874 | **Unclear**: says 5.3", a size Pimoroni does not make | Case. The page gives no parts, Pi model or print settings. | CC BY |

**Frames:** IKEA RÖDALM 13×18 cm takes the board, and its mat hides none of the picture. The mat opening is wider than the board, so a backing sheet or an insert is seen on the left and right. RÖDALM 10×15 cm is very tight (0.5 mm to spare), and its mat hides 2.5 mm of the picture on the left and right and 7.9 mm at the top and bottom. Computed from the sizes, not tried.

## 7.3"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| Impression 7.3", seven colours | `inky-impression-7.3-ac073tc1a` | 800×480 | 40 s | [SKU PIM667](https://thepihut.com/products/inky-impression-7-3-7-colour-epaper-e-ink-hat), no longer made |
| Impression 7.3", six colours | `inky-impression-7.3-e673` | 800×480 | 19 s, fast 9.5 s | [SKU PIM773](https://shop.pimoroni.com/products/inky-impression?variant=55186435244411), sold |

- **Which one is it:**
  - Seven colours: no "Spectra" anywhere. The back reads `inky impression 7.3"` and `170x111mm overall`. The buttons are on the side. EEPROM variant 20.
  - Six colours: the back reads `7.3" SPECTRA` and `174x123mm overall`. Buttons on the back mean November 2025 or later, buttons on the side mean earlier. EEPROM variant 22, or 26 for the AC panel.
  - The AC panel is a newer six-colour panel, made from April 2026. The maker states no visible mark for it and gives 28 s for its refresh.
- **Sizes:** glass 170.2 × 111.2 mm, picture 160 × 96 mm. Board: seven colours 170.2 × 111.2 mm, six colours 174.2 × 123.2 mm. On the six-colour board the picture is not in the middle: 10.7 mm to the top edge, 16.5 mm to the bottom edge.
- **Watch out:**
  - The two boards differ in size: a case or frame for one does not fit the other.
  - On boards with buttons on the back, cases with side buttons do not reach them.
  - For good colours, refresh the seven-colour version at 15 to 35 °C. Colder gives weaker colours.
- **Manual:** [Getting started with Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

If a row names only one version, the model is not for the other one.

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Inky Impression (2025 Edition) 7.3" Frame](https://makerworld.com/en/models/1482862-inky-impression-2025-edition-7-3-frame) by TrisM | **Yes**, six colours with side buttons | Frame. The author says boards from November 2025 seem to have rear buttons: check yours first. | CC BY-SA |
| [Inky impression 2025 (PIM773) Ikea Rodlam mount](https://makerworld.com/en/models/1457388-inky-impression-2025-pim773-ikea-rodlam-mount) by Maxweeje | **Yes**, six colours | Insert for IKEA RÖDALM. The page gives no frame size; NatGrayYes uses it in 13×18 cm. | CC BY-NC-SA |
| [Inky Impression 7.3 (2025) Frame](https://makerworld.com/en/models/1393454-inky-impression-7-3-2025-frame) by W9TIM | **Yes**, six colours with side buttons | Frame for a Zero 2 WH and Waveshare UPS HAT (C), optional 10000 mAh LiPo. Hangs. Many such packs have reversed polarity: check before you plug one in, or the UPS HAT may be damaged. | Standard Digital File License |
| [Inky Impression 7.3" Frame with Buttons](https://makerworld.com/en/models/3648780-inky-impression-7-3-frame-with-buttons) by maxman | **Yes**, six colours with side buttons; **Unclear** for seven colours | Frame for a Zero 2 W with soldered header, micro-USB power, no battery. Stands or hangs. | CC BY-NC-SA |
| [Pimoroni Inky Impression 7.3 (v2025) case](https://makerworld.com/en/models/2835228-pimoroni-inky-impression-7-3-v2025-case) by Josh | **Yes**, six colours with side buttons; **Unclear** for seven colours | Case. Which Pi it takes is not stated. | MakerWorld Exclusive License |
| [Pimoroni Inky Impression 7.3 (v2026) case](https://makerworld.com/en/models/2835207-pimoroni-inky-impression-7-3-v2026-case) by Josh | **Yes**, six colours with buttons on the back | Case. Which Pi it takes is not stated. | MakerWorld Exclusive License |
| [PiMoroni Inky Impression 7.3 Picture Frame (2025 Edition - PIM773)](https://www.printables.com/model/1290771-pimoroni-inky-impression-73-picture-frame-2025-edi) by Nikos | **Yes**, six colours | Inlay only: you need the rest of the original frame, which the page does not link. Made around a Pi 3 or 4. | CC BY |
| [Inky Impression 7.3" 2025 - Ikea Photo Frame Insert](https://www.printables.com/model/1568958-inky-impression-73-2025-ikea-photo-frame-insert) by mario713 | **Yes**, six colours | Insert for any IKEA 13×18 cm frame, such as YLLEVAD, RÖDALM or RIBBA. | Creative Commons — Public Domain |
| [Ikea Rodalm 130x180mm hanging back with hole for Inky Impression](https://www.printables.com/model/1394218-ikea-rodalm-130x180mm-hanging-back-with-hole-for-i) by NatGrayYes | **Yes**, six colours; **Unclear** for seven colours | Back for RÖDALM 13×18 cm, to hang it. It does not hold the panel: you also need an insert, such as the one by Maxweeje. The author has a back with almost the same name on [Thingiverse](https://www.thingiverse.com/thing:7214333) and [Cults3D](https://cults3d.com/:3739891); the Cults3D page names the six-colour PIM773. | CC BY-NC-SA |
| [Inky Impression Bezels](https://www.printables.com/model/1727444-inky-impression-bezels) by Pimoroni | **Yes**, six colours | Front frame (bezel) from the maker of the panel, without back or stand. M2 screws, length not stated. | BSD License |
| [InkyCase (Fusion script that builds a case)](https://github.com/cartagena/InkyCase) by cartagena | **Yes**, six colours with side buttons | Case for a Zero only, stands. Printed once: cover fit not confirmed, a button jammed with the cover on, stand not tested. | not stated |
| [eink-pictures: RÖDALM insert, wall mount and battery holder](https://github.com/deAmber/eink-pictures) by deAmber | **Yes**, six colours; **Unclear** for seven colours | For IKEA RÖDALM "7 inch" (probably 13×18 cm), Zero 2 W, Witty Pi 4 L3V7 and a 3.7 V 2400 mAh LiPo (author: just over 3 months at 3 updates a day). Hangs. | MIT |
| [FrameOS pimoroni.7in3.spectra.12mm](https://github.com/FrameOS/cases/blob/main/cases/pimoroni.7in3.spectra.12mm.scad) by FrameOS | **Yes**, six colours with side buttons | Case for a Zero, stands. OpenSCAD file; it needs `case1.scad` from the same repository. | MIT |
| [FrameOS pimoroni.7in3.spectra.12mm.rear-buttons](https://github.com/FrameOS/cases/blob/main/cases/pimoroni.7in3.spectra.12mm.rear-buttons.scad) by FrameOS (contributed by dndhm, pull request #5) | **Yes**, six colours with buttons on the back | Case for a Zero, stands. OpenSCAD file; it needs `case1.scad` from the same repository. Measure your USB-C breakout board and adjust the file; the gap for the buttons needs a test print. | MIT |
| [Inky Impression 7.3 2025 Ikea Rodalm with Battery](https://makerworld.com/models/2070881) by Jakeson | **Yes**, six colours | Insert for IKEA RÖDALM, for a 6600 mAh LiPo. Needs a boost converter such as Witty Pi L3V7 between battery and Pi. No reported prints. | CC BY-NC-SA |
| [PiInk stand](https://github.com/tlstommy/PiInk) by tlstommy | **Yes**, seven colours; **Unclear** for six colours | Stand for a Zero; other Pi models work too. No battery. Uses the supplied standoffs and screws. | MIT |
| [inky-impression-7-3-colour-case](https://github.com/mt-empty/inky-impression-7-3-colour-case) by mt-empty | **Yes**, seven colours | Case for a Zero, side buttons, no battery. Stands or hangs. Use the backplane with the GPIO cutout, or it does not sit flush. | MIT |
| [Pimoroni Inky Impression 7.3" Frame](https://www.thingiverse.com/thing:7019711) by ShareThings | **Yes**, seven colours; **Unclear** for six colours | Frame. M2 screws and inserts. The screen is very fragile: the author puts a little foam behind it, so that the print does not press it against the frame. | CC BY-SA |
| [5x7" Photo Frame Backing for Pimoroni Inky Impression 7.3"](https://www.thingiverse.com/thing:6988854) by alanunderwood | **Yes**, seven colours (the page says "2024 edition"); **Unclear** for six colours | Back for a 5×7" photo frame. It does not stand or hang by itself. The author calls it work in progress. | CC BY-NC-SA |
| [Rotating e-Ink Picture Frame](https://www.thingiverse.com/thing:7290592) by and_who | **Yes**, six colours; **Unclear** for seven colours | A servo turns a RÖDALM frame of 200 × 150 mm; Zero 2 W. Needs a servo of the SG90 type, a bearing and cables. The turning needs a plugin for InkyPi, another program, which the page calls still in development. | CC BY-NC-ND |
| [InkyFrame+Stand.zip (frame and stand, STL and Fusion)](https://github.com/user-attachments/files/20445135/InkyFrame%2BStand.zip) by tgresham82 | **Probably**, six colours: posted as a frame for the 2025 Inky, no size named | Frame and stand. The link loads a zip file; there are no instructions. | not stated |
| [Ikea Rodlam - Inky Impression 7 Mount](https://makerworld.com/en/models/1221196-ikea-rodlam-inky-impression-7-mount) by automattech | **Probably**, seven colours; **No** for six colours | Insert for IKEA RÖDALM; a Zero W stays accessible. For six colours take the one by Maxweeje. | CC BY-NC-SA |
| [inky impression bezel for Ikea Rodalm](https://makerworld.com/en/models/1242875-inky-impression-bezel-for-ikea-rodalm) by user_3578627644 | **Probably**, seven colours | Insert (bezel) for IKEA RÖDALM 7". | CC BY-NC |
| [Inky Impression 7.3" Frame](https://makerworld.com/en/models/955273-inky-impression-7-3-frame) by Utakka | **Probably**, seven colours; **No** for six colours | Frame that stands. The author says the 2025 board is slightly larger and needs another case: the one by TrisM. | CC BY-SA |
| [Inky Impression 7.3 Inch Case](https://www.thingiverse.com/thing:6866839) by soccerdude008 | **Probably**, seven colours; **Unclear** for six colours | Case with a stand, changed from the case by scripsi. The files have a button part. Screw sizes are not stated. | CC BY-SA |
| [Inky Impression 7.3" frame case](https://www.thingiverse.com/thing:6291834) by mikiklopsiki | **Probably**, seven colours; **Unclear** for six colours | Frame case. The author marks it work in progress and says it is not finished. No supports. | CC BY-SA |
| [Inky Impression 7.3" IKEA RÖDALM Frame Fit](https://www.thingiverse.com/thing:7001613) by emojisaucisse | **Probably** for one of the two versions, but the page does not say which | Insert that centres the panel in a RÖDALM 5×7" frame. No supports. The two boards differ in size, so compare before you print. | CC BY-SA |
| [Pimoroni Inky Impression 7.3" Display Frame](https://www.printables.com/model/725292-pimoroni-inky-impression-73-display-frame) by Jesse | **Probably**, seven colours | Case with side buttons. | CC BY-SA |
| [Inky Impression 7.3 e-Paper frame/case](https://www.printables.com/model/585713-inky-impression-73-e-paper-framecase) by Brandon | **Probably**, seven colours | Not complete: the back cover and the snap-together parts come from the Waveshare case by AWSW, another model. | CC BY-NC |
| [Pimoroni Inky Impression Picture Frame](https://www.printables.com/model/1227797-pimoroni-inky-impression-picture-frame) by z1rconium | **Probably**, seven colours | Frame that stands. | CC BY |
| [OpenSCAD shims holding the board in an IKEA metric frame](https://github.com/fatihak/InkyPi/issues/17) by michaelblight | **Probably**, seven colours | Shims for an IKEA metric frame; neither frame nor panel is named. OpenSCAD code in a comment. | not stated |
| [3D-printable replacements for the wood inserts of the tutorial frame](https://github.com/user-attachments/files/18428161/Glorious.Juttuli-Allis.zip) by rgelb | **Probably**, seven colours | Inserts for an IKEA frame; neither frame nor panel is named. The link loads a zip file. The author found them slightly too big and filed them down. | not stated |

Unclear, look before you print: [Pimoroni Inky Impression 7.3 竖向挂墙相框](https://makerworld.com/en/models/3198069-pimoroni-inky-impression-7-3-vertical-wall-mount-p) (hangs upright, for a Zero 2 W), [Pimoroni Inky Impression 7.3" Insert for Ikea RÖDALM Frame](https://www.printables.com/model/1336359-pimoroni-inky-impression-73-insert-for-ikea-rodalm), [InkyPi complete inner frame For Ikea Rödalm](https://makerworld.com/en/models/2054772-inkypi-complete-inner-frame-for-ikea-rodalm), [Ikea Rodalm 5x7 Wall Mount](https://makerworld.com/models/2222720) (holds the frame, not the panel).

**Frames:** IKEA RÖDALM 13×18 cm takes either board; users have built it. By the sizes, its mat hides 10 mm of the picture on the left and right and 3 mm at the top and bottom: cut a new mat or print an insert. The mats of RÖDALM 21×30 cm and of VÄSTANHED 20×25 cm, a deeper frame (60 mm), hide nothing. These two are computed from the sizes, not tried.

## 13.3"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| Impression 13.3", six colours | `inky-impression-13.3-el133uf1` | 1600×1200 | 12 s | [SKU PIM774](https://shop.pimoroni.com/products/inky-impression?variant=55186435277179), sold |

- **Which one is it:** The place of the buttons tells the age of the board: buttons on the back mean November 2025 or later, buttons on the side mean earlier. The back reads `13.3" SPECTRA`. EEPROM variant 21, or 27 for a version called AC, which the shop does not mention for this size.
- **Sizes:** glass 284.7 × 208.8 mm, board 296.7 × 210 mm, picture 270.4 × 202.8 mm. The picture is not in the middle: seen from the front, about 9 mm to the left edge of the board and 17 mm to the right edge. These two are measured on the maker's drawing, so check them before you cut a mat.
- **Watch out:**
  - Let every refresh finish. The maker's driver says that a power-off command during a refresh can put the panel into a fault, and only taking all power away clears it.
  - On boards with buttons on the back, cases with side buttons do not reach them.
  - Button C is on GPIO25, not GPIO16: GPIO16 is the second chip select. Do not use GPIO16 for something else.
- **Manual:** [Getting started with Inky Impression](https://learn.pimoroni.com/article/getting-started-with-inky-impression)

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Inky Impression Bezels](https://www.printables.com/model/1727444-inky-impression-bezels) by Pimoroni | **Yes**: the author names this panel | Front frame (bezel) from the maker of the panel, without back or stand. M2 screws, length not stated. | BSD License |
| [Inky Impression Pimoroni 13.3" Frame](https://www.printables.com/model/1357882-inky-impression-pimoroni-133-frame) by Philip Schaffer | **Yes**, boards with side buttons | Frame for a Pi 4; stands or hangs. Needs M3 and M4 heat-set inserts. Do not overtighten the M4 screws: the display can be damaged. | CC BY-NC-SA |
| [Inky Impression 13.3 Frame](https://makerworld.com/en/models/1870304-inky-impression-13-3-frame) by WStallwood | **Yes**: the author names this panel | Frame for a Zero 2 W only, without the supplied standoffs; hangs. Four M2 screws, finger-tight. No button access. Rotate the picture in software for landscape. | CC BY |
| [Inky Pimoroni 13,3 Rahmen für IKEA RÖDALM 30x40 cm](https://makerworld.com/en/models/2374869-inky-pimoroni-13-3-frame-for-ikea-rodalm-30x40-cm) by Fox | **Yes**: the author names this panel | Insert for IKEA RÖDALM 30×40 cm; hangs. Two M3×8 screws. No Pi model is named. | CC BY-NC-SA |
| [2025 13.3-inch Inky Impression framing mat](https://www.thingiverse.com/thing:7027102) by Mr_Shaky | **Yes**: the author names this panel | Only a spacer, 313 × 245 × 4 mm, that centres the panel in a picture frame; it does not hold it. The author used a frame from another model, with own clamps that are not published. | CC BY-SA |
| [FrameOS pimoroni.13in3.spectra.12mm](https://github.com/FrameOS/cases/blob/main/cases/pimoroni.13in3.spectra.12mm.scad) by FrameOS | **Yes**, boards with side buttons | Case for a Zero, with a USB pocket; hangs. About 314 × 247 mm: needs a large print bed. OpenSCAD file; it needs `case1.scad` from the same repository. | MIT |
| [FrameOS pimoroni.13in3.spectra.6mm](https://github.com/FrameOS/cases/blob/main/cases/pimoroni.13in3.spectra.6mm.scad) by FrameOS | **Yes**, boards with side buttons | Case with mounts for a Zero; hangs. About 338 × 271 mm: needs a large print bed. OpenSCAD file; it needs `case1.scad` from the same repository. | MIT |
| [Comment in InkyPi discussion #269: 13.3" Inky with a Zero 2 W in a Target picture frame](https://github.com/fatihak/InkyPi/discussions/269) by 4luc42d | **Yes**: the author names this panel | One sentence about a build with a Zero 2 W in a Target picture frame (model and size not named). No file, no photo. | not stated |
| [Electronic calendar picture frame](https://www.thingiverse.com/thing:7090306) by Brummers_Bastelbude | **Probably**: the page is tagged Inky Impression 13.3 | Frame milled from wood, with glass and mat from Halbe-Rahmen; Zero, InkyPi. It is only 20 mm deep: solder bare header pins, without their plastic strip, to the Pi. | CC BY-SA |

**Frames:** IKEA RÖDALM 30×40 cm takes the board, and its mat hides only 1.4 mm of the picture at the top and bottom. RÖDALM 21×30 cm is very tight (nothing to spare in height) and works only without its mat; how much the edge of the frame then hides is not known. Computed from the sizes, not tried.
