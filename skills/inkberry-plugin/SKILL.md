---
name: inkberry-plugin
description: Makes a plugin for Inkberry, the e-ink dashboard for Raspberry Pi, or changes one, and brings it into a Git repository from which others can install it by its link. Use when someone wants to show something on an Inkberry panel, or mentions plugin.toml, inkberry check or inkberry render.
license: MIT
compatibility: Describes Inkberry 0.1.0. Needs its program inkberry to check and draw the plugin, on a Mac or Linux, and git to give it to others.
---

# Make a plugin for Inkberry

A plugin is a folder with a manifest, a page in HTML and CSS, texts and recorded data. [references/format.md](references/format.md) describes all of it. Read that file completely before you write or change anything, and use only what it names.

The user is done when the plugin draws well in every size, asks for no more than it needs and, if others shall have it, can be installed by its link.

## 1. Ask what the panel should show

Settle these points, and ask only what the user has not said yet:

- the one fact to see first, from two metres away
- where the data are: an address that answers a plain GET without special headers, or none
- what people may choose, such as a city or a day
- which languages; English is always one of them
- whether it is for the user alone or for others too
- for others: the author's name to show, the licence, and the category

The category is one word: `calendar`, `weather`, `news`, `work`, `finance`, `travel`, `sport`, `entertainment`, `photos`, `home` (smart home) or `other`. Propose the one that fits best.

Fetch the address once before you write, and look at the real answer. If you cannot, say so and ask the user for an answer. Never invent an address or the shape of its data. If the wish cannot be fulfilled with what `format.md` describes, for example because the service wants a header, say that now.

To change a plugin that exists, read all of its files first. Keep its `id` and the keys of its settings, because people would lose what they have entered.

## 2. Find the program

```sh
inkberry --version
```

In a copy of Inkberry's source code, `cargo run -p inkberry --` takes the place of `inkberry`. If there is neither, ask the user before you install it. It needs [rustup](https://rustup.rs/) and a C compiler: `xcode-select --install` on a Mac, `sudo apt install build-essential` on Debian or Ubuntu. Then, which takes some minutes:

```sh
rustup toolchain install 1.101.0 --profile minimal
cargo +1.101.0 install --locked --git https://github.com/v-murygin/inkberry --tag v0.1.0 inkberry
```

If its version is another one than under `compatibility` above, tell the user that this skill may be older or newer than the program. What `inkberry COMMAND --help` and `inkberry check` say then counts.

**Files only.** Without the program, write the files all the same and say plainly that nothing has been checked or drawn. The user can pack the folder as a ZIP file and drop it on the page **Plugins** of the own board, under **From a link or a file**. Mistakes stand there, and only the first sample is drawn.

## 3. Write it

```sh
inkberry new NAME
```

This makes a folder with a small plugin that works. `NAME` is also the id: 1 to 32 of `a-z`, `0-9`, `-` and `_`. People can have only one plugin with an id, so take one that nobody else will take, such as `rates-frankfurter` and not `rates`.

Then write the page, the texts and the samples by `format.md`. Record a real answer for the samples, and take out what is private.

## 4. Check, draw, look

```sh
inkberry check NAME
inkberry render NAME --out pictures
```

1. Repeat `check` until it says `no problems` and has no line with `hint:`.
2. Open the pictures and look at them. `format.md` names those that you must see and what to ask yourself. `check` does not notice small letters, crowded pages or texts that end in "…".
3. Correct, and begin again. Stop when `check` is content **and** you find nothing more to improve.

If you cannot see pictures, ask the user to look at them and to describe them.

## 5. Ask for little

Before people install a plugin, they read what it may do. Leave out every source, setting in an address, device at home, entry in `uses`, `[[input]]` and script that the page can do without. Then show the user the list as the panel will show it:

| In `plugin.toml` | People read |
|---|---|
| a source from a site | Asks HOST, how often, and that the site sees the internet address of the home |
| a setting, `{{panel.language}}` or `{{panel.units}}` in an address | the site also learns what they enter there, the language, the units |
| a source at home, or a host that a setting names | Reaches a device in your home. If a setting names the host of an `https` address: Asks an address that you enter. They have to tick a box of its own |
| `uses` | Reads your calendars; Knows your place; Knows your place and its weather; Shows photos that you add to it |
| `[[input]]` | Keeps what you write on its page |
| `script` | Has a small program of its own |
| none of these | Only draws its picture. It asks nobody |

A key that people type into a setting goes to the site whose address it stands in. Never write a key of the user into a file.

## 6. Make it ready for others

Skip this and the next steps if the plugin is only for the user.

1. In `plugin.toml`: `version = "1.0.0"`, `author`, `licence`, `category`, and `[credit]` if there are sources.
2. A file `LICENSE` with the text of that licence.
3. A `README.md`, made from the form [assets/readme.txt](assets/readme.txt): one picture, what it shows, whom it asks and what people can set. Replace every part in capitals; `check` does not look into this file. Copy a good picture of `render` beside it as `picture.png`.
4. [assets/gitignore](assets/gitignore) as `.gitignore`.
5. `inkberry check NAME --publish`, until no line begins with `for others:` or `for the list:`.

## 7. Put it into a Git repository

- `plugin.toml` lies at the top of the repository. For several plugins, each has a folder, at most three folders deep.
- The whole repository has at most 20 MB. A plugin has at most 100 files and 1 MB.
- Nothing has to be built or released.
- Look through every file for keys, private addresses, names and calendars before the first commit.

Commit it. Create a repository on GitHub, GitLab or Codeberg, and push, only if the user has said so. It has to be public: a board has no account.

## 8. Check the link

```sh
inkberry check https://github.com/OWNER/REPOSITORY --publish
```

This fetches the plugin as a board does. It finds what the folder does not show: a repository that is private, a file that was not committed, a `plugin.toml` that lies too deep.

Then tell the user

- what you could not try, such as the live data, the buttons or a real panel,
- the link to paste on the page **Plugins**, under **From a link or a file**,
- how a new version goes out: raise `version`, commit, push. Without a higher `version` nobody is offered anything,
- that the plugin can get into the list "More plugins", which everybody sees there: with the form for plugins at <https://github.com/v-murygin/inkberry/issues/new/choose>, once `check` has no line with `for the list:` any more. The makers of Inkberry look through it first, and through each new version. Fill in the form only if the user has said so.
