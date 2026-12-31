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
- English is the main language. Every text that people read is in a `locales/` folder, in English and in all languages of `crates/inkberry/src/languages.rs`. If you do not speak one of them, say so in the pull request.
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

[docs/translating.md](docs/translating.md) says how to improve a text or add a language, on one page. You need no Rust: the texts are JSON files, one test names every text that is missing, and one line offers the language to everybody.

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
