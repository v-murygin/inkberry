# Contribute to Inkberry

You do not need a Raspberry Pi. Almost everything can be written, seen and tested on a Mac or Linux.

Good first steps: write a [plugin](docs/plugins.md), [add a language](#add-a-language), [add a panel](#add-a-panel) or report how your panel behaves. For anything larger, open an issue first, so that nobody works in vain. How the program works, and why, stands in [docs/design.md](docs/design.md).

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

`./verify` leaves a program without scripts in `target/debug`. Before you use that file again, run `cargo build -p inkberry`.

- Keep a change small and about one thing. A mistake that you repair gets a test that fails without the repair.
- `crates/core` is logic only: no hardware, network, files or web. What touches those is in `crates/inkberry`.
- Write commits like the others: `feat: …`, `fix: …`, `docs: …`, `test: …`, `refactor: …`, in one plain sentence.
- **No code from projects under the GPL**, also not translated into Rust. If you take something from another project, name the file, the version and the licence where you use it. Your contribution is under the [MIT licence](LICENSE).
- Never report a security hole in an issue or a pull request: [SECURITY.md](SECURITY.md) says how.
- Nothing private in files, samples, pictures and commit messages: no addresses, names of hosts, keys or links to calendars. The city in examples is Berlin.

## Pictures

The folder `tests/pictures/` holds how every built-in page has to look. The pictures are made on Linux only, in a container, so on a Mac `./verify` says that they were not compared.

```sh
tools/pictures check    # ./verify in the container, with the comparison
tools/pictures update   # makes the pictures anew, also the one in the README
```

After a change that alters pictures:

1. Run `tools/pictures update` and look at every picture that changed, not only at the one that you meant.
2. Run `tools/pictures check`. Pictures that still differ are in `target/pictures/`.
3. Commit the pictures together with the change.

The first run of the container fetches and builds everything and takes a while.

## Add a language

The program speaks English and Russian. A language can be added if the fonts have its letters: Latin, Cyrillic and Greek work on the panel. The phone pages have Latin and Cyrillic. Other scripts need a font first; open an issue.

1. Copy each `en.json` to a file with the code of your language, such as `de.json`, and translate the copy. `git ls-files '*ru.json'` lists the places:

   | Folder | What it holds |
   |---|---|
   | `locales/` | dates, numbers, weather, buttons |
   | `plugins/*/locales/` | the built-in plugins |
   | `crates/inkberry/own/*/locales/` | Home and the notices |
   | `crates/inkberry/pages/locales/*/` | the phone pages |

   `crates/inkberry/tests/parts/locales/` is only for tests. It may stay as it is and then appears in English.

2. Add the language in `crates/inkberry/src/languages.rs`, in the one line that lists `en` and `ru`. A file that is missing stops the build.
3. Run `cargo test --workspace --no-fail-fast`. About ten tests still know only the two languages and fail:
   - Some count languages or pictures, such as `every_language_has_every_text` in `crates/inkberry/tests/site.rs`, which also compares only the first two. Raise the number, and let this one compare all of them.
   - Some look for words and take everything that is not English for Russian, such as those in `crates/inkberry/tests/calendar.rs`. Give them the words of your language.
   - `the_first_notice_speaks_every_language` says if the setup picture has become too full. If you cannot make room, say so in the pull request.
4. Look at it:

   ```sh
   cargo run -p inkberry -- check weather
   cargo run -p inkberry -- check home
   cargo run -p inkberry -- check notice
   cargo run -p inkberry -- render weather --out pictures
   ```

   The setup picture speaks all languages at once, so it gets fuller with yours. Add yours to `languages` in `crates/inkberry/own/notice/samples/start.json` too, and `render notice` shows it.
5. Go through [Pictures](#pictures).

**Hints for translators**

- `{{name}}` stands for a value. Move it to where your language wants it, but keep it as it is.
- Texts with a number have a form for each plural: `_one` and `_other` in English, also `_few` and `_many` in Russian. The names are those of [Unicode](https://www.unicode.org/cldr/charts/latest/supplemental/language_plural_rules.html). Give every form that your language has, always with `_other`.
- `months` are the names as they stand after the day, "29 декабря", and `date_full` is the order of the parts. `language` is the name of the language in itself: "Deutsch".
- Short beats exact: a label has the space of one button. [docs/pages.md](docs/pages.md#sentences) says how the phone pages talk.
- Someone who speaks the language every day should have read it.

## Add a panel

Each panel is one file in `panels/`: size, colours, pins, buttons, times and the commands of its controller. If the controller is of a family that Inkberry knows, no other code is needed.

| Family | Panels so far |
|---|---|
| `spectra6` | Inky Impression 7.3" and Waveshare 7.3" E: six colours, one chip select |
| `uc81xx` | Waveshare 7.5" V2: black and white |

1. **Find the maker's own driver and its licence.** The values must come from a source under a free licence such as MIT, never from a GPL project. Write file, version and licence at the top of your file, as the others do.
2. **Copy the most similar file** in `panels/` and change it. The name of the file is the `id`. `Description` in `crates/core/src/panel.rs` explains every key. Leave `tested = false`. An Inky board also has a number in its EEPROM, which `inkberry panel test` prints as unknown.
3. **Add the file at the end** of the list `FILES` in `crates/core/src/panel.rs`. The first one has to stay first, because tests use it.
4. **Record what the maker's driver sends**, without hardware, and compare. `tests/traces/record.py` and `tests/traces/record_waveshare.py` do this for the known panels, and `crates/core/tests/waveshare.rs` shows the test. `crates/inkberry/tests/panels.rs` counts all ways of refreshing a panel: raise its number.
5. Run `./verify`. It also plays through a panel that hangs, and checks that the high voltage is switched off in every case.
6. **Try it on the panel**, if you have one. Stop every other program that uses it, then:

   ```sh
   ./inkberry panel test --panel your-panel
   ./inkberry panel test --panel your-panel --fast      # if it has a fast refresh
   ```

   This draws a card with all colours and prints the times. Do not cut the power while the panel flashes. If the card is right and the colours have the right names, set `tested = true` and add the output to the pull request. Without a panel, leave it untested and say so: someone else can confirm it.

A controller of another family needs a planner like `crates/core/src/panel/spectra6.rs`, a new size may need new layouts, and another number of colours a new palette in `crates/core/src/image.rs`. Open an issue before you start with one of these.

## Pull requests

Say what is different for the user, how you tested it, and what you could not test. For a change that can be seen, add a picture before and after. The same `./verify` runs for every pull request, together with the builds for the boards and a trial of the installer.
