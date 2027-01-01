# Waveshare panels up to 3 inches

E-paper panels made by Waveshare, from 1.02" to 3". Find the size, then the version: where to buy it, which case fits and what can go wrong.

The SKU is that of the version with a driver board, if the table does not say "bare panel". A bare panel is the glass alone and also needs a driver board. The link of a panel that is "no longer made" or "not in the shop" can lead to the page of a newer version. "Not in the shop" means that the shop does not name this version.

Back to [Panels, cases and frames](README.md).

## 1.02"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 1.02", black and white | `waveshare-1.02` | 128×80 | 2 s | [module, SKU 17575](https://www.waveshare.com/1.02inch-e-paper-module.htm), no longer made |

- **Sizes:** glass 32.6 × 18.6 mm, board 42 × 27 mm, picture 21.8 × 14 mm.
- **Watch out:**
  - No longer made, both as a module and as a bare panel.
  - The bare panel has a 30-pin flat cable. The e-Paper Driver HAT takes 24 pins. Get the module.
  - The module connects to the Pi with the 8-pin cable. It does not plug onto the 40-pin header.
- **Manual:** [1.02"](https://www.waveshare.com/wiki/1.02inch_e-Paper_Module_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 1.22"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 1.22", black and white | `waveshare-1.22` | 192×176 | 2.4 s, fast: time not stated | [module, SKU 36229; bare panel, SKU 34329](https://www.waveshare.com/1.22inch-e-paper.htm), sold |

- **Sizes:** glass 30.6 × 27.6 mm, board 32.5 × 29.5 mm, picture 22.9 × 21 mm.
- **Watch out:**
  - The maker lists this panel with 4 grey levels, but its datasheet describes black and white only.
  - The module connects to the Pi with an MX1.25 9-pin cable. It does not plug onto the 40-pin header.
- **Manual:** [1.22"](https://docs.waveshare.com/1.22inch_e-Paper)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 1.54"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 1.54" B V2, black, white and red | `waveshare-1.54-b-v2` | 200×200 | 14 s | [module, SKU 13338](https://www.waveshare.com/1.54inch-e-paper-module-b.htm), sold |
| 1.54" B V1, black, white and red | `waveshare-1.54-b` | 200×200 | 14 s | [module, SKU 13338](https://www.waveshare.com/1.54inch-e-paper-module-b.htm), no longer made |
| 1.54" C, black, white and yellow | `waveshare-1.54-c` | 152×152 | 27 s | [module, SKU 14267](https://www.waveshare.com/1.54inch-e-paper-module-c.htm), no longer made |
| 1.54" E, six colours | `waveshare-1.54-e` | 240×240 | 27 s | [module, SKU 35486; bare panel, SKU 35201](https://www.waveshare.com/1.54inch-e-paper-e.htm), sold |
| 1.54" G V2, black, white, yellow and red | `waveshare-1.54-g-v2` | 200×200 | 20 s, fast 15 s | [module, SKU 30475](https://www.waveshare.com/1.54inch-e-paper-g.htm), sold |
| 1.54" G V1, black, white, yellow and red | `waveshare-1.54-g` | 200×200 | 20 s, fast 15 s | [module, SKU 30475](https://www.waveshare.com/1.54inch-e-paper-g.htm), not in the shop |
| 1.54" V2, black and white | `waveshare-1.54-v2` | 200×200 | 2 s | [module, SKU 12955](https://www.waveshare.com/1.54inch-e-paper-module.htm), sold |
| 1.54" V1, black and white | `waveshare-1.54` | 200×200 | 2 s | [module, SKU 12955](https://www.waveshare.com/1.54inch-e-paper-module.htm), no longer made |

- **Which one is it:**
  - B (red): V2 has a V2 label on the screen or back, and was bought after November 2019. V1 is old stock without that label. The shop now ships V2.
  - C (yellow): there is only one version.
  - E (six colours): it has the letter E and 240×240 pixels. The G has 200×200.
  - G (yellow and red): a V2 label on the back of the screen means V2. Without it, choose V1.
  - Black and white: V2 has a V2 logo on the back, and was bought after November 2019. V1 has no V2 mark.
- **Sizes:** glass 37.3 × 31.8 mm. Board 48 × 33 mm (the maker does not give it for the C). Picture 27 × 27 mm (B V2, E, both G, black and white V2), 27.6 × 27.6 mm (B V1, black and white V1) or 27.5 × 27.5 mm (C).
- **Set before use:** bare B panel on an e-Paper Driver HAT: the maker disagrees about "Display Config". The module schematic says 0.47R, the Driver HAT table says 3R.
- **Watch out:**
  - One list of the maker calls the C black, white and red. The shop says black, white and yellow.
  - For V2 boards the maker also gives a picture of 27.6 × 27.6 mm instead of 27 × 27 mm.
  - No module of this size plugs onto the 40-pin header. The E connects with an MX1.25 9-pin cable, the others with the 8-pin cable.
- **Manual:** [B](https://www.waveshare.com/wiki/1.54inch_e-Paper_Module_(B)_Manual), [C](https://www.waveshare.com/wiki/1.54inch_e-Paper_Module_(C)), [E](https://docs.waveshare.com/1.54inch_e-Paper_E), [G](https://www.waveshare.com/wiki/1.54inch_e-Paper_Module_(G)_Manual), [black and white](https://www.waveshare.com/wiki/1.54inch_e-Paper_Module_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 1.64"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 1.64" G, black, white, yellow and red | `waveshare-1.64-g` | 168×168 | 12 s | [module, SKU 22755](https://www.waveshare.com/1.64inch-e-paper-module-g.htm), sold |

- **Sizes:** glass 45.5 × 36.4 mm, board 47 × 38 mm, picture 29.6 × 29.6 mm.
- **Set before use:** the BS switch on this board is marked the other way round from most. Keep it on 4-line, which is the VCC side here (GND is 3-line).
- **Watch out:**
  - The bare panel has a 26-pin flat cable. The e-Paper Driver HAT takes 24 pins. Get the module.
  - The module connects to the Pi with the 8-pin cable. It does not plug onto the 40-pin header.
- **Manual:** [1.64" G](https://www.waveshare.com/wiki/1.64inch_e-Paper_Module_(G)_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 2.13"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.13" B V3, black, white and red | `waveshare-2.13-b-v3` | 212×104 | 15 s | [HAT (B), SKU 13448](https://www.waveshare.com/2.13inch-e-paper-hat-b.htm), not in the shop |
| 2.13" B V4, black, white and red | `waveshare-2.13-b-v4` | 250×122 | 15 s | [HAT (B), SKU 13448](https://www.waveshare.com/2.13inch-e-paper-hat-b.htm), sold |
| 2.13" B V1, black, white and red | `waveshare-2.13-b` | 212×104 | 15 s | [HAT (B), SKU 13448](https://www.waveshare.com/2.13inch-e-paper-hat-b.htm), not in the shop |
| 2.13" C, black, white and yellow | `waveshare-2.13-c` | 212×104 | 15 s | [HAT (C), SKU 14226](https://www.waveshare.com/2.13inch-e-paper-hat-b.htm), no longer made |
| 2.13" D, black and white, flexible | `waveshare-2.13-d` | 212×104 | 2 s | [HAT (D), SKU 15084](https://www.waveshare.com/2.13inch-e-paper-hat-d.htm), no longer made |
| 2.13" G V2, black, white, yellow and red | `waveshare-2.13-g-v2` | 250×122 | 16 s, fast 11 s | [HAT, SKU 24908](https://www.waveshare.com/2.13inch-e-paper-hat-g.htm), sold |
| 2.13" G V1, black, white, yellow and red | `waveshare-2.13-g` | 250×122 | 16 s | [HAT, SKU 24908](https://www.waveshare.com/2.13inch-e-paper-hat-g.htm), not in the shop |
| 2.13" V2, black and white | `waveshare-2.13-v2` | 250×122 | 2 s | [HAT, SKU 12915](https://www.waveshare.com/2.13inch-e-paper-hat.htm), no longer made |
| 2.13" V3, black and white | `waveshare-2.13-v3` | 250×122 | 2 s | [HAT, SKU 12915](https://www.waveshare.com/2.13inch-e-paper-hat.htm), not in the shop |
| 2.13" V4, black and white | `waveshare-2.13-v4` | 250×122 | 2 s, fast: time not stated | [HAT, SKU 12915](https://www.waveshare.com/2.13inch-e-paper-hat.htm), sold |
| 2.13" V1, black and white | `waveshare-2.13` | 250×122 | 2 s | [HAT, SKU 12915](https://www.waveshare.com/2.13inch-e-paper-hat.htm), no longer made |

- **Which one is it:**
  - B (red): V4 has a V4 label on the back and 250×122 pixels. V3 has a V3 label, 212×104 pixels, and was bought after April 2020.
  - 212×104 with no V3 or V4 label: red ink is the B V1, yellow ink is the C.
  - D: a thin, flexible panel.
  - G: the maker names no mark. The V1 code also runs on V2; V2 code adds fast refresh. If you are not sure, choose V1.
  - Black and white: look for a V2 logo or a V3 or V4 sticker on the back. No mark means V1. V2 was bought after May 2019.
  - The maker does not say which version the shop ships, for the G or for black and white.
  - There is also a HAT+ of this size, which uses the V4 driver. Its board is 65 × 30.5 mm, not 65 × 30.2 mm. Check which one a case is for.
- **Sizes:** glass 59.2 × 29.2 mm, board 65 × 30.2 mm, picture 48.6 × 23.7 mm. The D is on a separate driver board (e-Paper Driver HAT) that lies behind the glass.
- **Set before use:**
  - D: on the e-Paper Driver HAT set "Display Config" to 0.47R (B) and "Interface Config" to 4-line SPI. The maker says to try the other "Display Config" position if the display misbehaves.
  - Bare B panel on an e-Paper Driver HAT: the maker disagrees about "Display Config". The module schematic says 0.47R, the Driver HAT table says 3R.
- **Watch out:**
  - D: do not bend the panel more than 30 degrees.
  - G: the shop gives 25 s for a full refresh, the manual 16 s.
- **Manual:** [B and C](https://www.waveshare.com/wiki/2.13inch_e-Paper_HAT_(B)_Manual), [D](https://www.waveshare.com/wiki/2.13inch_e-Paper_HAT_(D)_Manual), [G](https://www.waveshare.com/wiki/2.13inch_e-Paper_HAT_(G)_Manual), [black and white](https://www.waveshare.com/wiki/2.13inch_e-Paper_HAT_Manual)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Raspberry Pi Zero 2WH with e-Paper HAT](https://makerworld.com/en/models/1561983-raspberry-pi-zero-2wh-with-e-paper-hat) by Oleksii | **Yes** for the HAT+ (V4 driver); the V4 HAT is not mentioned | Case for a Zero 2 WH (soldered header). No screws. Print the two bumpers in TPU: their sizes are made for TPU only. | CC BY-NC |
| [Raspberry Pi Zero 2W pwnagotchi Case](https://makerworld.com/en/models/1561820-raspberry-pi-zero-2w-pwnagotchi-case) by Oleksii | **Yes** for the HAT+ (V4 driver); the V4 HAT is not mentioned | Case for a Zero 2 WH, Geekworm X306 V1.3 battery board, one 18650 cell. Covers the Pi's power port on purpose (Geekworm warns about that port on X306 v1.1). Use lid version A. | Standard Digital File License |
| [Pwnagotchi - Waveshare UPS HAT C, 2.13" V4](https://makerworld.com/en/models/1728032-pwnagotchi-waveshare-ups-hat-c-2-13-v4) by gicko | **Yes**, the V4 HAT; the HAT+ is not mentioned | Case for a Zero 2 WH and a battery board: the title says Waveshare UPS HAT (C), the description "USB HAT C". Four self-tapping screws M2.6×10. | Standard Digital File License |
| [Pi Zero Case for Waveshare 2.13" eInk Display](https://thepihut.com/products/pi-zero-case-for-waveshare-2-13-eink-display) by The Pi Hut | **Probably**: black and white V1 to V4, B V4, G. The shop names 250×122 pixels but no version. **No** for the HAT+ | Case to buy, for any Pi Zero, no room for a battery. Display and Pi not included. Small parts; you need tweezers to remove the SD card once it is built. | not stated, £6 incl. VAT |
| [Pwnagotchi case Raspberry Pi Zero 2 W](https://www.thingiverse.com/thing:6464961) by slendi | **Probably** black and white V2, V3 and V4; **Unclear** for V1 | Case for a Zero 2 W with holes for all ports; no version is named. You need tweezers for the SD card. No supports. | CC BY-SA |
| [case for waveshare 2.13 e-ink display HAT](https://www.printables.com/model/66288-case-for-waveshare-213-e-ink-display-hat) by MSG Lab | **Unclear**: black and white, no version named; older than V4 | Case for the screen and HAT only, with no room for a Pi. | CC BY |
| [Raspberry Pi Zero USB Dongle + Waveshare 2.13 e-paper inch Case](https://www.printables.com/model/111314-raspberry-pi-zero-usb-dongle-waveshare-213-e-paper) by firebelcher | **Unclear**: black and white, no version named; older than V4 | Case for a Zero (W) used as a USB dongle. Has extra height for wiring under the Pi, so expect to wire by hand. | CC BY-SA |

## 2.15"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.15" B, black, white and red | `waveshare-2.15-b` | 296×160 | 23 s | [HAT+, SKU 28916](https://www.waveshare.com/2.15inch-e-paper-hat-plus-b.htm), sold |
| 2.15" G, black, white, yellow and red | `waveshare-2.15-g` | 296×160 | 20 s | [HAT+, SKU 28995](https://www.waveshare.com/2.15inch-e-paper-hat-plus-g.htm), sold |

- **Sizes:** glass 60.8 × 31.8 mm, board 65 × 34 mm, picture 48.1 × 26 mm.
- **Watch out:**
  - The HAT+ plugs onto the 40-pin header or connects with the 9-pin cable. The cable adds a PWR wire (BCM18).
  - G: the manual and shop give 20 s for a refresh, the datasheet 26 s.
- **Manual:** [B](https://www.waveshare.com/wiki/2.15inch_e-Paper_HAT+_(B)_Manual), [G](https://www.waveshare.com/wiki/2.15inch_e-Paper_HAT+_(G)_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 2.36"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.36" G, black, white, yellow and red | `waveshare-2.36-g` | 296×168 | 12 s | [module, SKU 23151](https://www.waveshare.com/2.36inch-e-paper-module-g.htm), sold |

- **Sizes:** glass 68.1 × 37.9 mm, board 69.5 × 39.5 mm, picture 52.1 × 29.6 mm.
- **Set before use:** the BS switch on this board is marked the other way round from most. Keep it on 4-line, which is the VCC side here (GND is 3-line).
- **Watch out:**
  - The maker also gives the board as 69.5 × 38.5 mm. Measure before you print.
  - The bare panel has a 26-pin flat cable. The e-Paper Driver HAT takes 24 pins. Get the module.
  - The module connects to the Pi with the 8-pin cable. It does not plug onto the 40-pin header.
- **Manual:** [2.36" G](https://www.waveshare.com/wiki/2.36inch_e-Paper_Module_(G)_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 2.66"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.66" B, black, white and red | `waveshare-2.66-b` | 296×152 | 15 s | [module, SKU 18915](https://www.waveshare.com/2.66inch-e-paper-module-b.htm), sold |
| 2.66" G, black, white, yellow and red | `waveshare-2.66-g` | 360×184 | 26 s | [module, SKU 26337](https://www.waveshare.com/2.66inch-e-paper-module-g.htm), sold |
| 2.66", black and white | `waveshare-2.66` | 296×152 | 6 s | [module, SKU 18321](https://www.waveshare.com/2.66inch-e-paper-module.htm), sold |

- **Sizes:** B and black and white: glass 71.8 × 36.3 mm, board 83.5 × 37 mm. G: glass 72.6 × 37.1 mm, board 85 × 38.5 mm. Picture 60.1 × 30.7 mm.
- **Watch out:**
  - B: the manual says 10 to 40 °C. Do not use it below 10 °C. The datasheet also mentions 0 to 40 °C.
  - The modules connect to the Pi with the 8-pin cable. They do not plug onto the 40-pin header. For the G the maker also lists a PWR wire.
- **Manual:** [B](https://www.waveshare.com/wiki/2.66inch_e-Paper_Module_(B)_Manual), [G](https://www.waveshare.com/wiki/2.66inch_e-Paper_Module_(G)_Manual), [black and white](https://www.waveshare.com/wiki/2.66inch_e-Paper_Module_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).

## 2.7"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.7" B V2, black, white and red | `waveshare-2.7-b-v2` | 264×176 | 15 s | [HAT (B), SKU 13357](https://www.waveshare.com/2.7inch-e-paper-hat-b.htm), sold out |
| 2.7" B V1, black, white and red | `waveshare-2.7-b` | 264×176 | 15 s | [HAT (B), SKU 13357](https://www.waveshare.com/2.7inch-e-paper-hat-b.htm), not in the shop |
| 2.7" V2, black and white | `waveshare-2.7-v2` | 264×176 | 6 s, fast 1.5 s (datasheet) | [HAT with 4 buttons, SKU 13354](https://www.waveshare.com/2.7inch-e-paper-hat.htm), sold |
| 2.7" V1, black and white | `waveshare-2.7` | 264×176 | 6 s | [HAT with 4 buttons, SKU 13354](https://www.waveshare.com/2.7inch-e-paper-hat.htm), not in the shop |

- **Which one is it:**
  - B (red): V2 has a V2 label on the back and was bought after February 2021. No V2 label means V1.
  - Black and white: the maker does not say how to tell V1 from V2 by a mark. V2 adds partial and fast refresh and has a different flat cable. Look for a V2 label or ask the seller.
  - The maker does not say which black and white version the shop ships.
- **Sizes:** glass 70.4 × 45.8 mm, picture 57.3 × 38.2 mm. Board 73.5 × 56 mm (B), 85 × 56 mm (black and white).
- **Buttons:** the black and white HAT has four, KEY1 to KEY4. Inkberry uses them.
- **Watch out:**
  - The B board is 11.5 mm shorter than the black and white one. Check which one a case is for.
  - B V2 is sold out, both as a HAT and as a bare panel.
  - V2, black and white: the manual gives 6 s for a full refresh, the datasheet 3 s.
- **Manual:** [B](https://www.waveshare.com/wiki/2.7inch_e-Paper_HAT_(B)_Manual), [black and white](https://www.waveshare.com/wiki/2.7inch_e-Paper_HAT_Manual)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Gehäuse/Case Raspberry Pi Zero WH & Waveshare 2.7inch E-Ink display HAT](https://www.thingiverse.com/thing:4756381) by MatziK | **Yes** for black and white V1 and B V1; **Unclear** for both V2 | Case for the HAT and a Zero WH; the page names SKU 13354 and 13357. M3×6 screws. Needs supports. | CC BY-NC-SA |
| [Waveshare 2.7inch e-Paper HAT stand](https://www.thingiverse.com/thing:4769252) by RthingX | **Yes** for B V1; **Unclear** for the others | Two small stands that slide onto the HAT board, for a Zero W. No screws: scale the print if they are loose or tight. The boards of the 2.7" HATs differ in width. | CC BY |
| [Standing Case for Raspberry Pi Zero and Waveshare 2.7 ePaper Hat](https://www.printables.com/model/215515-standing-case-for-raspberry-pi-zero-and-waveshare-) by zoharsf | **Probably** black and white V1 and V2; **Unclear** for the B | Stand for the HAT and a Pi Zero, upright, with an opening for the SD card. The author does not say if you can reach the 4 buttons. | CC BY |
| [2.7 inch e-ink display + Raspberry Pi Zero case](https://www.printables.com/model/538237-27-inch-e-ink-display-raspberry-pi-zero-case) by grappeq | **Probably** black and white V1 and V2; **Unclear** for the B | Case for a Pi Zero only; a full-size Pi does not fit. Three M3×5 screws for the display and four more to close it. The author does not mention the 4 buttons. | CC BY |
| [Netatmo display from Raspberry Pi and Waveshare 2.7" E-Ink display](https://www.printables.com/model/1191994-netatmo-display-from-raspberry-pi-and-waveshare-27) by MaslovyRohlik | **Probably** black and white V1 and V2; **Unclear** for the B | Case for the HAT and a Raspberry Pi. The author does not name the Pi model. M3 screws and nuts. | CC BY-SA |
| [RaspberryPi case for e-Paper HAT](https://www.thingiverse.com/thing:6961672) by scottneumann | **Probably** black and white V1 and V2; **Unclear** for the B | Case for the HAT and a Pi 4 or 5, with a cover for the 4 buttons. Seven sheet metal screws, #4 × 1/2". The page names newer versions. | CC BY-SA |
| [Raspberry Pi 4 - Case for Waveshare 2.7inch e-paper Display](https://www.thingiverse.com/thing:4941638) by josephcosta | **Probably** black and white V1; **Unclear** for the others | Case for a Pi 4 or 3 and the HAT with its buttons. Only the power port and the SD card stay open. Needs supports. | CC BY |

## 2.9"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 2.9" B V3, black, white and red | `waveshare-2.9-b-v3` | 296×128 | 14 s | [module (B), SKU 13339](https://www.waveshare.com/2.9inch-e-paper-module-b.htm), not in the shop |
| 2.9" B V4, black, white and red | `waveshare-2.9-b-v4` | 296×128 | 14 s, fast: time not stated | [module (B), SKU 13339](https://www.waveshare.com/2.9inch-e-paper-module-b.htm), sold |
| 2.9" B V1, black, white and red | `waveshare-2.9-b` | 296×128 | 14 s | [module (B), SKU 13339](https://www.waveshare.com/2.9inch-e-paper-module-b.htm), not in the shop |
| 2.9" C, black, white and yellow | `waveshare-2.9-c` | 296×128 | 14 s | [bare panel (C), SKU 14187](https://www.waveshare.com/2.9inch-e-paper-module-b.htm), no longer made |
| 2.9" D, black and white, flexible | `waveshare-2.9-d` | 296×128 | 2 s | [HAT (D), SKU 16565](https://www.waveshare.com/2.9inch-e-paper-hat-d.htm), no longer made |
| 2.9" G, black, white, yellow and red | `waveshare-2.9-g` | 296×128 | 16 s, fast 11 s | [module, SKU 33215](https://www.waveshare.com/2.9inch-e-paper-module-g.htm), sold |
| 2.9" V2, black and white | `waveshare-2.9-v2` | 296×128 | 3 s, fast: time not stated | [module, SKU 12956](https://www.waveshare.com/2.9inch-e-paper-module.htm), not in the shop |
| 2.9" V3, black and white | `waveshare-2.9-v3` | 296×128 | 3 s, fast: time not stated | [module, SKU 12956](https://www.waveshare.com/2.9inch-e-paper-module.htm), sold |
| 2.9" V1, black and white | `waveshare-2.9` | 296×128 | 3 s | [module, SKU 12956](https://www.waveshare.com/2.9inch-e-paper-module.htm), no longer made |

- **Which one is it:**
  - B (red): V4 has a V4 label on the back. V3 has a V3 label and was bought after July 2020.
  - No V3 or V4 label: red ink is the B V1, yellow ink is the C.
  - D: a thin, flexible panel.
  - Black and white: V3 has a V3 label on the back. V2 has a V2 logo and was bought after December 2020. No mark means V1. The V2 program also works on V3.
  - The maker does not say which version the shop ships, for the B or for black and white.
- **Sizes:** glass 79 × 36.7 mm, picture 66.9 × 29.1 mm. Board 89.5 × 38 mm. The D is on a separate driver board (e-Paper Driver HAT, 65 × 30.2 mm) that lies behind the glass.
- **Set before use:**
  - D: on the e-Paper Driver HAT set "Display Config" to 0.47R (B) and "Interface Config" to 4-line SPI. The maker says to try the other "Display Config" position if the display misbehaves.
  - Bare B panel on an e-Paper Driver HAT: the maker disagrees about "Display Config". The module schematic says 0.47R, the Driver HAT table says 3R.
- **Watch out:**
  - The manual gives 66.9 × 29.1 mm as the outline of the black and white module. That is the picture, not the board.
  - D: do not bend the panel more than 30 degrees.
  - G: the manual and shop give 16 s for a full refresh, the datasheet 26 s.
  - Only the D plugs onto the 40-pin header. The modules connect with the 8-pin cable. For the G the maker also lists a PWR wire.
- **Manual:** [B and C](https://www.waveshare.com/wiki/2.9inch_e-Paper_Module_(B)_Manual), [D](https://www.waveshare.com/wiki/2.9inch_e-Paper_HAT_(D)_Manual), [G](https://www.waveshare.com/wiki/2.9inch_e-Paper_Module_(G)_Manual), [black and white](https://www.waveshare.com/wiki/2.9inch_e-Paper_Module_Manual)

Cases, stands and inserts, best fit first:

| Model | Fits | What you need to know | Licence |
|---|---|---|---|
| [Frame for 2.9" E-Paper WaveShare display module](https://www.printables.com/model/401112-frame-for-29-e-paper-waveshare-display-module) by ProcAutSol | **Unclear**: black and white and D; no version or sizes named | Hanging frame for the module, with no room for a Pi. It is screwed to the wall; wires go through the wall or surface behind it. The tiny clips are printed in the middle of the model; printed separately, they deform. | CC BY-SA |

## 3"

| Panel | Name for `--panel` | Picture | Refresh | Buy |
|---|---|---|---|---|
| 3" G, black, white, yellow and red | `waveshare-3.0-g` | 400×168 | 12 s | [module, SKU 22758](https://www.waveshare.com/3inch-e-paper-module-g.htm), sold out |

- **Sizes:** glass 86.4 × 39.2 mm, board 88.5 × 41 mm, picture 70.4 × 29.6 mm.
- **Set before use:** the BS switch on this board is marked the other way round from most. Keep it on 4-line, which is the VCC side here (GND is 3-line).
- **Watch out:**
  - Sold out.
  - The bare panel has a 26-pin flat cable. The e-Paper Driver HAT takes 24 pins. Get the module.
  - The module connects to the Pi with the 8-pin cable. It does not plug onto the 40-pin header.
- **Manual:** [3" G](https://www.waveshare.com/wiki/3inch_e-Paper_Module_(G)_Manual)

No model for this size has been found. [Make one](README.md#nothing-fits).
