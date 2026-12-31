# Publish a release

For the maintainers. A release makes itself: when a pull request brings a new version into `main`, the job `release` in [verify.yml](../.github/workflows/verify.yml) publishes exactly the files that this pull request has checked. Without a new version it does nothing.

## The steps

1. On `develop`, raise `version` in `Cargo.toml` and run `cargo check` so that `Cargo.lock` follows. The version also stands in `docs/plugins/first-plugin.md` and in `skills/inkberry-plugin/SKILL.md`; `./verify` finds a place that was forgotten. Not for the very first release.
2. Write in [CHANGELOG.md](../CHANGELOG.md), below `## ` and the version, what is new and what has not been tried. This becomes the text of the release.
3. Try the files on a board: `INKBERRY_PROJECT=https://github.com/v-murygin/inkberry tools/release`, then as [With files of your own](install.md#with-files-of-your-own) says. The panel draws, a phone can sign in, and "About" names the version.
4. Open a pull request from `develop` to `main` and merge it with a merge commit when it is green, within 7 days: the checked files are kept so long.
5. A few minutes later the version is under [Releases](https://github.com/v-murygin/inkberry/releases). On a board, paste the line from [docs/install.md](install.md#2-install).

The release is called like the version with a `v` in front, such as `v0.1.0`: "About" on the phone understands only this form. As long as the version begins with `0.`, its title says "beta". It is not marked as a pre-release, because the installer finds only the latest full release.

## If a version is bad

Publish a repaired one with a higher number. The files and the tag of a release cannot be exchanged.

## Without GitHub

`INKBERRY_PROJECT=https://github.com/v-murygin/inkberry tools/release` writes the files to `target/release-files/`. Without the address in front, the program names no project and asks nobody for newer versions.
