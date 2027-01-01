# Install Inkberry

It takes about 20 minutes, most of it waiting. You type or paste a few commands and need no other knowledge of Linux.

## What you need

- A Raspberry Pi with Wi-Fi: a Zero 2 W or newer. The old Zero W should work too, but nobody has tried it yet, and plugins that contain code do not run on it.
- An Inky Impression 7.3" with Spectra 6 colours, which has been tried, or another one from the [list of panels](hardware/README.md#all-sizes). Those are **untested**: nobody has tried them on a real board yet. Push the panel firmly onto all 40 pins while the board is without power. One with a cable is connected [like this](hardware/README.md#panels-with-a-cable-instead-of-a-hat).
- A memory card of 8 GB or more, and a computer that can write to it.

## 1. Prepare the card

1. Install [Raspberry Pi Imager](https://www.raspberrypi.com/software/) on your computer and open it.
2. Choose your board, then **Raspberry Pi OS (other)** and **Raspberry Pi OS Lite (64-bit)**. For the old Zero W take the 32-bit one.
3. Imager asks for settings. Enter a name for the board, for example `inkberry`, a user name with a password, and your Wi-Fi. Turn on **SSH** with the password.
4. Write the card, put it into the board and connect the power. The first start takes a few minutes.

## 2. Install

Open Terminal on a Mac or Linux, or PowerShell on Windows, and connect to the board. Put your user name for `me` and the name of the board for `inkberry`:

```sh
ssh me@inkberry.local
```

Paste this line. It may ask for your password again:

```sh
curl -fsSL https://github.com/v-murygin/inkberry/releases/latest/download/install.sh | sudo sh
```

The first time, it asks for a restart at the end:

```sh
sudo reboot
```

This closes the connection. After about two minutes connect again as you did before, and paste the same line once more. It tests the panel with a test card, and asks which one it is if the panel does not say so: see [Which panel it is](#which-panel-it-is). If the panel already shows a code, you can leave this out.

## 3. Go on with the phone

In a minute the panel shows a code. Point the camera of your phone at it; the phone has to be in the same Wi-Fi. The phone asks for the language, your place, how the frame hangs and, if you want, your calendars.

If the panel stays as it was, connect again and repeat the line from step 2. It then tests the panel and says what is wrong.

## Which panel it is

If the panel does not say which one it is, the installer asks in the same window where you typed the command. This works over SSH, the board needs no monitor and no keyboard. Type its size in inches, measured from corner to corner, and then the number of yours:

```
Its size in inches, such as 7.5, or 0 if you do not know it: 3.7
Which panel is it?
  1) Waveshare 3.7" G, black, white, yellow and red (untested)
  2) Waveshare 3.7", black and white (untested)
  3) It is not in this list
Number:
```

Panels of one size differ in colour and version, and the back of yours often names both, such as V2 or B. [Panels, cases and frames](hardware/README.md#all-sizes) says how to tell them apart.

It draws a test card and keeps the answer for all updates. If you have chosen the wrong one or connect another panel later, let it look and ask again:

```sh
curl -fsSL https://github.com/v-murygin/inkberry/releases/latest/download/install.sh | sudo sh -s -- --panel ask
```

Without a terminal, for example in a script, give the name in place of `ask`, such as `--panel waveshare-7.5-v2`. This also spares you the question at the first installation. `inkberry panel list` prints the names.

If your panel is untested, please open an issue “Report on a panel” in the project, also if all went well.

## Update

Open **Settings, About** on the phone. If there is a new version, press "Update". This takes about five minutes, and your settings stay. If the new version does not keep running, the one before comes back by itself, and the page says so. `journalctl -u inkberry-system` shows what happened.

At a computer, repeat the line from step 2. If the page says that a version has to be installed at a computer, this is the way. Here you go back by hand if the new version does not work:

```sh
sudo mv /usr/local/lib/inkberry/inkberry.old /usr/local/lib/inkberry/inkberry
sudo systemctl restart inkberry
```

This works once, because only one earlier version is kept.

## If InkyPi is on the board

A panel can serve only one program. When the installer finds InkyPi, or another program that has the panel open, it says so and changes nothing. To use Inkberry instead, switch InkyPi off and repeat the line from step 2:

```sh
sudo systemctl disable --now inkypi
```

InkyPi stays installed and keeps its settings. [An AI assistant can bring your plugins over](move.md) with what you have entered there. The way back:

```sh
sudo systemctl disable --now inkberry
sudo systemctl enable --now inkypi
```

## When something fails

It is always safe to repeat the installation, also after it was interrupted or the power was cut.

| What you see | What to do |
|---|---|
| `Could not resolve host`, or a file could not be fetched | The board has no internet. Look at its Wi-Fi with `sudo raspi-config`, System Options, Wireless LAN. |
| The Wi-Fi has a new name or password | Give it the old name and password in the router, and the board comes back by itself. If you want to keep the new ones, connect a screen and a keyboard to the board and enter them with `sudo raspi-config`, System Options, Wireless LAN. A Zero 2 W needs a Wi-Fi with 2.4 GHz. |
| The checksum is wrong | The download was damaged. Repeat it. If it happens again, do not install it, and report it. |
| Nothing could be written | The card is full: `df -h /` shows how much is free. Inkberry needs about 60 MB for an update. |
| The card is protected, or `config.txt` cannot be written | In `sudo raspi-config`, Performance Options, switch the overlay file system off, restart and repeat. If a card becomes read-only by itself, it is worn out: use a new one. |
| It asks for a restart again and again | Something else in `/boot/firmware/config.txt` keeps SPI or I2C off. Look there for other lines about them. |
| The panel does not answer | Switch the power off, push the panel onto the pins again, switch it on, and repeat the installation. After the first setup the phone says the same. |
| It says that the panel is another one | Its own number does not fit the panel that was chosen. Repeat the installation with [`--panel ask`](#which-panel-it-is). |
| A panel with some number is not known yet | Inkberry cannot drive this panel. Please report the number and the name of the panel. |
| Inkberry does not keep running | `journalctl -u inkberry -n 20` shows its last messages. |

Do not cut the power while the panel flashes. To switch the board off, open **Settings** on the phone and press "Switch the board off", or type `sudo poweroff`. Then wait up to two minutes: Inkberry lets the panel finish first. In the first five minutes after a start the page does not switch the board off or restart it; `sudo poweroff` and `sudo reboot` always do.

## Remove

```sh
curl -fsSL https://github.com/v-murygin/inkberry/releases/latest/download/install.sh | sudo sh -s -- --uninstall
```

This also takes back SPI and I2C if the installer turned them on. Your settings stay in `/var/lib/inkberry`. To delete them too, add `--delete-data` at the end of the line.

## What the installer does

It explains itself while it runs, and you can read [the script](../packaging/install.sh) first. It

- checks that this is Raspberry Pi OS 12 or newer and that no other program uses the panel;
- fetches the program for your system and compares its SHA-256 checksum with the published one;
- turns on SPI and I2C at the end of `/boot/firmware/config.txt`, and the module `i2c-dev`;
- makes the system user `_inkberry`, who cannot sign in and may only use the pins, SPI and I2C;
- puts the program into `/usr/local/lib/inkberry/`, with the licences of all its parts, and the command `inkberry` into `/usr/local/bin/`;
- keeps the panel that you have chosen, if it had to ask, in `/etc/default/inkberry`;
- adds the service `inkberry`, which starts with the board, runs as that user and can write only to its own folder, `/var/lib/inkberry`;
- adds `inkberry-system`, [a short script](../packaging/system.sh) that runs as root when you switch the board off, restart it or update Inkberry on the phone. At each start of the board it also looks whether the power has cut an update, and goes back to the version before. It can do nothing else.

**What to know about safety**

- The checksum finds a damaged download. That the files are the real ones rests on the encrypted connection to the project's page: both come from there.
- What your phone and the board tell each other at home is not encrypted. Do not open port 8080 of the board to the internet.

## With files of your own

`tools/release` makes the files of a release in `target/release-files/` on a computer with the tools for building. Copy the folder to the board and install from it:

```sh
sudo sh release-files/install.sh --from release-files
```

`tools/build` makes only the programs: the one for 64-bit systems in `target/aarch64-unknown-linux-gnu/release/`, and one without scripts for the old Zero W in `target/arm-unknown-linux-gnueabihf/release/`.

## Without the installer

For trying a program that you have built. The panel needs SPI and I2C, with these lines in `/boot/firmware/config.txt`, followed by a restart:

```
dtparam=i2c_arm=on
dtparam=spi=on
dtoverlay=spi0-0cs
```

Copy the program to the board. It does not need root, only a user in the groups `spi`, `i2c` and `gpio`. Stop other programs that use the panel, then:

```sh
./inkberry panel test   # draws a card and prints how long it took; --fast uses the quick refresh
./inkberry run data     # shows the plugins of the folder `data` until Ctrl-C
```

A panel that is not found by itself needs its name at the end of both commands: `--panel waveshare-7.5-v2`. `inkberry panel list` prints all names. For this one, `panel test --partial` also tries the partial refresh.

With an empty folder the panel shows an address and a code: [docs/phone.md](phone.md) says how to go on. The pages are at port 8080, or at that of `--port`. `inkberry run data --virtual` does the same on any computer, with the panel on a page of its own; add `--slow` and it takes as long as a real one.

The folder holds `settings.toml`, which looks like [this list](../crates/inkberry/starter/list.toml), and your own plugins in `plugins/`, each in a folder with the name of its id. The list uses `card`, which is such a plugin: `inkberry new data/plugins/card` makes it. In each of `[[screens]]`, `theme` says how it looks: `calendar`, which it is without that line, `colour` or `board`, if its plugin is made for that. Some settings that the list does not have:

```toml
rotation = 90                # how far the panel hangs turned clockwise: 0, 90, 180 or 270; above [place]

[margins]                    # what a mat covers of the picture, in millimetres
left = 10
right = 10

[buttons]
D = { screen = "three" }     # the last button opens this screen, and goes back
```

Inkberry keeps what plugins remember in `states.json`, and the last good copies of its files with `.old` at the end. A stop in the middle of a refresh waits for its end, up to a minute: do not cut the power meanwhile.
