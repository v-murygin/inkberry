# Try and share a plugin

## Put it on the board

1. Pack the folder of the plugin as a ZIP file. If it lies on GitHub, GitLab or Codeberg, its link is enough.
2. On the phone or the computer, open **Plugins** and go to **From a link or a file**. Paste the link, or choose the file.
3. The page shows a picture of your first sample and what the plugin may do. A mistake in the plugin stands there too, with the message for you.
4. Press **Install**, then choose its look and its hours and add it.

A new version goes the same way. What the user has set stays, as long as the keys are the same.

**By hand.** Inkberry reads plugins from the folder `plugins/` beside its settings: in the folder that you name in `inkberry run`, or in `/var/lib/inkberry` if [the installer](../install.md) has set it up as a service. So you can also copy one there:

1. Copy the folder of the plugin to the board, for example with `scp -r rates me@inkberry.local:`.
2. On the board, put it into `plugins/`, keep its name, and start Inkberry anew:

   ```sh
   sudo mkdir -p /var/lib/inkberry/plugins
   sudo cp -R rates /var/lib/inkberry/plugins/
   sudo chown -R _inkberry: /var/lib/inkberry/plugins
   sudo systemctl restart inkberry     # waits for the end of a refresh, up to two minutes
   ```

3. On the phone, open **Plugins** and add it.

Delete the old folder first if a new version has fewer files. A plugin with the name of a built-in one, with a broken manifest or in a folder with another name is refused. It then stands under "You can add" with a mark that says why, and "Check again" there reads the folder once more.

**What a plugin can do.** Everything that the page names before installing, and no more: it asks only the sites and devices in its `[[sources]]` and `sites` and the addresses that you type, sees calendars, a place and photos only if `uses` names them, and its page and scripts reach no file, no network and no other program. A script that asks a web service only says what it wants to know, and Inkberry sends the request if the plugin may ask there. That last limit is set by the kernel, on a Raspberry Pi with a 64-bit system. On your own computer it is missing, so try there only what you trust. What is copied by hand counts as allowed, so read the `[[sources]]` and `sites` of a stranger's plugin first.

What the limits do not change: a site learns when it is asked, the internet address of the home and the settings in the address. A plugin with `sites` can send each of them everything that it gets from its settings, also a key. A picture can say what is not true. A key in a setting of the type `secret` is not shown again, but it lies readable in the settings file on the board. In a setting of the type `text`, whoever is signed in can read it.

**Several plugins on your computer.** Put a list into a file beside the folders of the plugins and run `inkberry dev list.toml`:

```toml
[[screens]]
id = "rates"          # any name, once in the list
plugin = "rates"
theme = "board"       # optional
settings = { base = "usd", quotes = "EUR,GBP" }
```

[The one that comes with Inkberry](../../crates/inkberry/starter/list.toml) shows what else belongs in it, such as the `[place]` for the weather and the time zone, and calendars. A key of the type `secret` comes from the environment, as for [`inkberry load`](web.md#try-it). If two screens need different ones, write `secrets = { token = "…" }` beside `settings`, and give that list to nobody. The page also names settings that do not fit.

## Give it to others

Others install a plugin by the link of its Git repository or as a ZIP file. Nothing has to be built or released.

1. In `plugin.toml`, add `version`, `author`, `licence`, `category` and, if there are sources, `[credit]`.
2. Put the text of the licence into a file `LICENSE`, and write a `README.md` with a picture, with what the plugin asks and, if it needs a key, where people get one.
3. Take an id that nobody else will take, such as `rates-frankfurter` and not `rates`: people can have only one plugin with an id.
4. Let the program say what is missing:

   ```sh
   inkberry check rates-frankfurter --publish
   ```

   Lines with `for others:` name what every plugin needs, and `check` then ends with status 1. Lines with `for the list:` name what the list of plugins wants as well.
5. Look through all files for keys, private addresses and names, above all through samples that `inkberry load` has written. Then commit and push them to a public repository on GitHub, GitLab or Codeberg.
6. Check the link and not only the folder:

   ```sh
   inkberry check https://github.com/OWNER/REPOSITORY --publish
   ```

   It fetches the plugin as a board does and prints what people will read about it. So it finds a repository that is private, or a file that was not committed.

| A link works if | |
|---|---|
| the repository | is public and has at most 20 MB packed, 100 MB unpacked |
| `plugin.toml` | lies at its top or at most three folders deep |
| several plugins in one repository | are at most 20, together 4 MB. A link to the folder of one leads to this one |
| `inkberry check` | finds no problems |

A board keeps at most 40 plugins by others, together 8 MB.

**What people see before they install it** is read from your manifest, so you declare nothing: each site and each device at home with what it learns, and whether the plugin reads calendars, knows the place, shows photos, keeps what people write or has a script. A device at home needs a tick of its own, and so does an address that people type. If a source has `load`, a line of its own says that the script can send on what people enter, with the names of all your settings, because it could do so at each site. A `*.example.com` is shown as every site that ends in it. Leave out what the plugin can do without: a shorter list is installed more easily.

**A new version.** Raise `version`, commit and push. Boards look about once a day, when somebody opens **Plugins**, and offer an update only if the number is higher, so your work in between bothers nobody. Nothing updates by itself. If the new version asks for more than the old one, that stands first, and people have to allow it. Keep the id and the keys of the settings, because what people have entered lies under them. A link to a tag always leads to that version; give the link of the repository, so that updates arrive.

**If you use a key that came with a later Inkberry**, name that version in `inkberry`. An older program then says that it needs a newer one, instead of calling your plugin mistaken. `check --publish` tells you when that is so. `sites`, `load` and the settings `secret` and `address` need `inkberry = "0.2.0"`.

## Into the list "More plugins"

Everybody sees this list on the page **Plugins**. It is kept in this repository, but the plugins stay with their authors: you send a link and no code.

1. Fill in the [form for plugins](https://github.com/v-murygin/inkberry/issues/new?template=plugin.yml). Give the link of the folder that has `plugin.toml`; the name of its branch must not have a `/`.
2. A few minutes later a comment says what `inkberry check LINK --publish` has found. If something is missing, push the correction and edit the issue: every edit starts the check again.
3. Once nothing is missing, the issue gets the label `ready to read`, and the makers of Inkberry read the files. They look at what the plugin asks, whom it tells what, and at every line of a script. So leave a script readable, not packed.
4. Then it goes into the list. Panels fetch the list about once a day.

The entry is made from your files: its place among the categories follows from `category`, its words from your texts, and its picture from your first sample.

**A new version** goes the same way, with the same form, because each one is read. Until then the list offers the old one. Whoever has installed the plugin by its link gets the new version without the list.
