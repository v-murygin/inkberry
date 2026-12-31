# Inkberry: agent instructions

Read [docs/design.md](docs/design.md) before planning or changing anything: how the parts work together, which rules they keep and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to set up, test and send a change.

- Keep it one self-contained program on the board that has the panel. No separate server, no thin clients.
- Ask before you run anything on somebody's Raspberry Pi or draw on its panel.
- Clean up afterwards: delete temporary files and stop processes you started, on every machine you used.
- This repository is public. Keep hostnames, addresses, keys and other private details out of it.

## Commands

```sh
export PATH="$(brew --prefix rustup)/bin:$HOME/.cargo/bin:$PATH"   # macOS with Homebrew's rustup
./verify      # everything a change must pass; run it before every commit
cargo run -p inkberry -- check weather   # after a change to a plugin: its name or its folder
cargo run -p inkberry -- dev crates/inkberry/starter/list.toml   # try it on a virtual panel in the browser
tools/build   # the program for the boards, arm64 and ARMv6
tools/pictures check    # ./verify on Linux in a container, which also compares pictures; needs Docker
tools/pictures update   # makes the reference pictures in tests/pictures/ and docs/images/ anew
tools/memory            # the memory of what tools/build made, at rest and after use; needs Docker
tools/installer         # tries packaging/install.sh in a container without a network; needs Docker
tools/release           # the files of a release in target/release-files/, with all licences; publishes nothing
tools/catalog check     # fetches and tries every plugin of the list in catalog/; needs Docker
```

After a change that alters pictures, run `tools/pictures update` and look at the difference. Commit the pictures together with the change, and only after `tools/pictures check` has passed. Pictures that differ from their references are written to `target/pictures/`.

To write a plugin, follow the skill in [skills/inkberry-plugin](skills/inkberry-plugin/SKILL.md). `examples/` has two plugins that others install by their link. `catalog/` is the list that every board reads: change it only with `tools/catalog`, as [CONTRIBUTING.md](CONTRIBUTING.md#add-a-plugin-to-the-list) says.

Before changing a page for the phone, read [docs/pages.md](docs/pages.md). To look at the pages with a made-up board: `cargo test -p inkberry --test site -- --ignored --nocapture look_at_the_pages`. When the program asks a new address, add it to [docs/phone.md](docs/phone.md).

After a change to `packaging/`, run `tools/installer`; after `tools/release` it also tries the real program. A new part that is not a crate, such as a font, belongs into [docs/attribution.md](docs/attribution.md) and into the list of `tools/release`.

Do not use Homebrew's `rust` package: it ignores the version pinned in `rust-toolchain.toml`.
