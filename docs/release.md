# Publish a release

For the maintainers. A release makes itself: when a pull request brings a new version into `main`, the job `release` in [verify.yml](../.github/workflows/verify.yml) publishes exactly the files that this pull request has checked. Without a new version it does nothing.

## The steps

1. On `develop`, raise `version` in `Cargo.toml` and run `cargo check` so that `Cargo.lock` follows. Not for the very first release.
2. Write in [CHANGELOG.md](../CHANGELOG.md), below `## ` and the version, what is new and what has not been tried. This becomes the text of the release.
3. If the commands of [the skill for the panel](../skills/inkberry-panel/SKILL.md) need something that only this version has, name the version in its line `compatibility` and in [control.md](control.md). People get the skill from `main`.
4. Try the files on a board: `INKBERRY_PROJECT=https://github.com/v-murygin/inkberry tools/release`, then as [With files of your own](install.md#with-files-of-your-own) says. The panel draws, a phone can sign in, and "About" names the version.
5. `tools/installer` tries an update by the button, one with a version that does not keep running, and a cut at each step. Nothing in it is a real board: after a change in `packaging/`, try both on one.
6. Open a pull request from `develop` to `main` and merge it with a merge commit when it is green, within 7 days: the checked files are kept so long.
7. A few minutes later the version is under [Releases](https://github.com/v-murygin/inkberry/releases). On a board with the version before, press "Update" under Settings, About. On another one, paste the line from [docs/install.md](install.md#2-install).
8. Renew `crates/inkberry/tests/data/last-release/` with files that this version has written. Use made-up data: the repository is public.
9. In [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins), open a pull request that names the new version in these places. Its check `tools/documents` finds a place that was forgotten, but not a wrong version of Rust.
   - `inkberry.version`: with this program the plugins are checked and the list is made. As long as the version named there is not released, the workflows build the program from `develop`
   - `docs/first-plugin.md`: the tag in the command that installs the program, and the version of Rust from `rust-toolchain.toml`
   - `skills/inkberry-plugin/SKILL.md`: the same, and the line `compatibility`

If plugins have a new key or function to use, [the skill](https://github.com/v-murygin/inkberry-plugins/blob/main/skills/inkberry-plugin/references/format.md) there has to describe it. Do that in the same pull request, and not before the release: until then nobody has a program that knows it.

The release is called like the version with a `v` in front, such as `v0.1.0`: "About" on the phone understands only this form. As long as the version begins with `0.`, its title says "beta". It is not marked as a pre-release, because the installer finds only the latest full release.

## What the next version may not change

With the button, the script of the **old** version calls the installer of the new one. Old and new can be any two releases, so this stays as it is:

- `install.sh --no-start --release v1.2.3` installs exactly this release and starts nothing. It keeps the program and its service as `inkberry.old` and `inkberry.service.old`, makes the file `trying` before it exchanges them, and lays its own `system.sh` and the units `inkberry-system` beside the old ones, with `.next` at the end.
- It ends with 3, before it changes anything, if it needs a restart of the board or an answer. The page then sends people to the computer.
- The service is called `inkberry`, and its pages answer on port 8080. If they answered there before the update and do not after it, the old script goes back.
- The names of the wishes in `/run/inkberry` and of the words in `/run/inkberry-system`. New ones may be added.
- The files of the settings, see [design.md](design.md#files).

## If a version is bad

Publish a repaired one with a higher number: the button offers only what is newer. The files and the tag of a release cannot be exchanged.

## Without GitHub

`INKBERRY_PROJECT=https://github.com/v-murygin/inkberry tools/release` writes the files to `target/release-files/`. Without the address in front, the program names no project and asks nobody for newer versions.

The address of the plugins, `INKBERRY_PLUGINS`, is set by `tools/release` itself. A program that was built in another way, such as by `tools/build` or `cargo`, has no list "More plugins" unless you set it: `INKBERRY_PLUGINS=https://github.com/v-murygin/inkberry-plugins tools/build`.
