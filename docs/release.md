# Publish a release

For the maintainers. The steps are in order: do not begin one before the one above has worked.

The version stands in `Cargo.toml` as `version`. The release is called the same with a `v` in front, such as `v0.1.0`: "About" on the phone understands only this form.

## 1. Raise the version

Not for the very first release. Change `version` in `Cargo.toml` and run `cargo check` so that `Cargo.lock` follows. The version also stands in `docs/plugins.md` and in `skills/inkberry-plugin/SKILL.md`; `./verify` finds a place that was forgotten. Bring the change into `main`.

## 2. Fetch the files that were checked

1. [Actions](https://github.com/v-murygin/inkberry/actions), the run for the last commit on `main`. All three jobs have to be green. Note the commit.
2. At the end of the page, under **Artifacts**, fetch `release-files`. It is kept for 7 days; **Re-run all jobs** makes it anew. These files carry the address of the project, so "About" can ask for newer versions.
3. Unpack it, go into the folder and compare:

   ```sh
   shasum -a 256 -c SHA256SUMS
   grep -n '^ADDRESS=' install.sh            # https://github.com/v-murygin/inkberry
   ```

4. Try exactly these files on a board, as [Before the first release](install.md#before-the-first-release) says: the panel draws, a phone can sign in, and "About" names the version and the project.

*Undo:* delete the folder. On the board, `sudo sh install.sh --uninstall`.

## 3. Publish

[Releases](https://github.com/v-murygin/inkberry/releases), **Draft a new release**:

1. **Choose a tag**: type `v0.1.0`, **Create new tag**. **Target**: `main`, or under **Recent commits** the commit from step 2 if `main` has moved on.
2. Title: `Inkberry 0.1.0`. In the description, say what is new, which boards and panels have been tried, and which have not.
3. Drag in all five files: `inkberry-arm64.tar.gz`, `inkberry-armv6.tar.gz`, `inkberry-plugin-skill.zip`, `SHA256SUMS` and `install.sh`. Do not rename them, because the installer and [the page for AI assistants](plugins-for-assistants.md) ask for these names.
4. Leave **This is a pre-release** unticked: the installer finds only the latest full release. Tick **Set as latest release**.
5. **Publish release**.

*Undo:* open the release, the bin, **Delete this release**. The tag stays; `git push origin --delete v0.1.0` removes it. Whoever has installed the version keeps it. If a version is bad, publish a repaired one with a higher number instead of exchanging its files.

## 4. Try it as a stranger

On a board, paste the line from [docs/install.md](install.md#2-install). Then repeat it: an update has to work as well.

*Undo:* the same line with `-s -- --uninstall` after `sh`.

## Without GitHub

`INKBERRY_PROJECT=https://github.com/v-murygin/inkberry tools/release` writes the files to `target/release-files/`. Without the address in front, the program names no project and asks nobody for newer versions.
