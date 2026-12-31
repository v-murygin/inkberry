# Contribute to Inkberry

You do not need a Raspberry Pi. Almost everything can be written, seen and tested on a Mac or Linux.

Good first steps: write a [plugin](docs/plugins/), [add a language](#add-a-language), [add a panel](#add-a-panel) or report how your panel behaves. For anything larger, open an issue first, so that nobody works in vain. How the program works, and why, stands in [docs/design.md](docs/design.md).

## Set up

1. Install [rustup](https://rustup.rs/) and a C compiler: on a Mac `xcode-select --install`, on Debian or Ubuntu `sudo apt install build-essential`. `rust-toolchain.toml` names the version of Rust, and rustup fetches it by itself. Homebrew's package `rust` ignores that file; its package `rustup` works, but has to be put first:

   ```sh
   export PATH="$(brew --prefix rustup)/bin:$HOME/.cargo/bin:$PATH"
   ```

2. Try it:

   ```sh
   cargo run -p inkberry -- dev crates/inkberry/starter/list.toml   # then open http://localhost:8080
   ```

3. Only if you change what runs on the board, or want to build for it: Zig 0.17.1, and `cargo install cargo-zigbuild --version 0.25.1 --locked`. Then `tools/build` makes the programs for 64-bit boards and for the old Zero W.
4. Only if you change what pages look like: Docker.

Windows has not been tried.

## Before you commit

```sh
./verify
```

It checks the formatting, the lints and all tests, and has to end with `verify: passed`. On a Mac without cargo-zigbuild it says that code for Linux was not checked; that is fine, because the checks of the pull request do it.

- Keep a change small and about one thing. A mistake that you repair gets a test that fails without the repair.
- `crates/core` is logic only: no hardware, network, files or web. What touches those is in `crates/inkberry`.
- Write commits like the others: `feat: …`, `fix: …`, `docs: …`, `test: …`, `refactor: …`, in one plain sentence.
- **No code from projects under the GPL**, also not translated into Rust. If you take something from another project, name the file, the version and the licence where you use it. Your contribution is under the [MIT licence](LICENSE).
- Never report a security hole in an issue or a pull request: [SECURITY.md](SECURITY.md) says how.
- English is the main language. Every text that people read is in a `locales/` folder, in English and in all languages of `crates/inkberry/src/languages.rs`. If you do not speak one of them, say so in the pull request.
- Nothing private in files, samples, pictures and commit messages: no addresses, names of hosts, keys or links to calendars. The city in examples is Berlin.

**Some changes need more**

- `packaging/`: run `tools/installer`, which tries the installer in a container without a network.
- The pages for phone and computer: read [docs/pages.md](docs/pages.md) first. `cargo test -p inkberry --test site -- --ignored --nocapture look_at_the_pages` shows them with a made-up board.
- What the program keeps in memory: run `tools/build` and then `tools/memory`.
- A new address that the program asks: add it to [docs/phone.md](docs/phone.md).
- What a script of a plugin can use, in JavaScript or Python, or a limit for it: [docs/plugins/reference.md](docs/plugins/reference.md) and the [skill for assistants](skills/inkberry-plugin/references/format.md), which has to be complete by itself.
- A new part that is not a crate, such as a font: add it to [docs/attribution.md](docs/attribution.md) and to the list in `tools/release`.

## Pictures

The folder `tests/pictures/` holds how every built-in page has to look. The pictures are made on Linux only, in a container, so on a Mac `./verify` says that they were not compared.

```sh
tools/pictures check    # ./verify in the container, with the comparison
tools/pictures update   # makes the pictures anew, also those in the README
```

After a change that alters pictures:

1. Run `tools/pictures update` and look at every picture that changed, not only at the one that you meant.
2. Run `tools/pictures check`. Pictures that still differ are in `target/pictures/`.
3. Commit the pictures together with the change.

The pictures of the pages in the README, `docs/images/site-*.jpg`, are captures made by hand.

The first run of the container fetches and builds everything and takes a while.

## Add a language

[docs/translating.md](docs/translating.md) says how to improve a text or add a language, on one page. You need no Rust: the texts are JSON files, one test names every text that is missing, and one line offers the language to everybody.

## Add a panel

Each panel is one file in `panels/`: size, colours, pins, buttons, times and the steps of a refresh. If its controller switches the high voltage like one of these two families, no other code is needed.

| Family | How it refreshes | BUSY |
|---|---|---|
| `uc` | `04` switches the high voltage on, `12` refreshes, `02` switches it off, or `17 A5` does all three: UC81xx, JD796xx, SSD2677, SSD2683, Spectra 6 | low while it is busy |
| `ssd` | `22` says what `20` does: SSD16xx, such as SSD1677 and SSD1683 | high while it is busy |

1. **Find the maker's own driver and its licence.** The values must come from a source under a free licence such as MIT, never from a GPL project. Write file, version and licence at the top of your file, as the others do.
2. **Copy the most similar file** in `panels/` and change it. The name of the file is the `id`. The name for people has the size in inches, `7.3"`, by which the installer looks for it, and `inches` has the same number. `Description` in `crates/core/src/panel.rs` explains every key, and `Step` in `crates/core/src/panel/steps.rs` every step. Leave `tested = false`. An Inky board also has a number in its EEPROM, which `inkberry panel test` prints as unknown.
3. **Add the file** to the list in `crates/core/src/panel/files.rs`. The first one has to stay first, because tests use it.
4. **Record what the maker's driver sends**, without hardware. Add the driver to `tests/traces/panels.py`, and `tests/traces/record.py` writes the trace; its first lines say how. `crates/core/tests/traces.rs` compares every file with its trace. If yours has to differ, say why in the file and add it to `DEPARTURES`.
5. Run `./verify`. It also plays through a panel that hangs, and checks that the high voltage is switched off in every case.
6. **Try it on the panel**, if you have one. Stop every other program that uses it, then:

   ```sh
   ./inkberry panel test --panel your-panel
   ./inkberry panel test --panel your-panel --fast      # if it has a fast refresh
   ```

   This draws a card with all colours and prints the times. Do not cut the power while the panel flashes. If the card is right and the colours have the right names, set `tested = true` and add the output to the pull request. Without a panel, leave it untested and say so: someone else can confirm it.
7. **Add it to [docs/hardware](docs/hardware/README.md)**: where to buy it, its sizes and what fits it. A test expects its name there.

A controller of another family needs new rules in `crates/core/src/panel/steps.rs`, a new size may need new layouts, and other colours a new palette in `crates/core/src/image.rs`. Open an issue before you start with one of these.

## Add a plugin to the list

For those who keep the list `catalog/plugins.json`, which every Inkberry shows under "More plugins". An author fills in the form for a plugin, as [docs/plugins/share.md](docs/plugins/share.md#into-the-list-more-plugins) says; nobody makes entries by hand. [plugin.yml](.github/workflows/plugin.yml) checks the link and tells the author what is missing. Begin when the issue has the label `ready to read`. You need Docker.

```sh
tools/catalog add https://github.com/mila-example/inkberry-rates
```

The link leads to the folder of one plugin; the name of its branch must not have a `/`. The same command with the same link makes a new version of an entry. If something is missing, it says what, writes nothing, and you can paste that into the issue.

1. **Read the files** in `target/catalog/ID/now/`, never the web page: an author can have the archive differ from what the page shows, and people get the archive. For a new version, compare them with `target/catalog/ID/before/`; the command for that is printed.
2. **Sites and devices.** Does the plugin need each of them for what it shows? Which settings do they learn? A script with `load` can send all of them, also a key, to every host in `sites`: is each host needed, and does a key go only to the service that it is for? Refuse a `*.` below which anybody can have a site. A line with `new:` was not there before.
3. **A script**, line by line. It cannot reach the network or files by itself, but it decides what people read, and one with `load` also whom the board asks and what it sends. Refuse what you do not understand, and text that is packed or made hard to read.
4. **Letters that nobody sees** are named with file and line. Some languages and pictures of faces need them; in a script there is hardly a reason for one.
5. **Words and picture.** Do the name and the sentence say what it shows, without the name of somebody else's brand as its own? Is the picture good at a glance, and is nothing private in it?
6. Run `tools/catalog check --before OLD`, with a copy of the list before your change below this folder, or let the pull request do it. Commit `catalog/` and nothing else.

`tools/catalog look` names the entries whose author has a higher version. `tools/catalog check` looks at all entries, also at those that have not changed: a repository that was deleted is named there.

**To warn of a plugin**, add it by hand to `withdrawn` and remove its entry, if it has one:

```json
"withdrawn": [
  {
    "link": "https://github.com/jo-example/free-clock",
    "sha256": "…",
    "why": "harmful"
  }
]
```

The link means every version from that place, `sha256` these files wherever they come from; one of the two is enough. `why` is `harmful`, `broken` or `rights`. Nobody can install it any more, and whoever has it reads the warning. Boards look once a day, and nothing is deleted from them.

A new built-in plugin never gets an id that is in the list, because people have installed that one. `./verify` checks it.

## Pull requests

Fork the repository, begin at the branch `develop` and open the pull request against `develop`, not `main`. `main` has only what is released. Nothing gets in before the maintainer has read and approved it, and the checks of a first pull request start only after that, too.

Say what is different for the user, how you tested it, and what you could not test. For a change that can be seen, add a picture before and after. The same `./verify` runs for every pull request, in parts side by side. The builds for the boards and a trial of the installer follow once, before a release.
