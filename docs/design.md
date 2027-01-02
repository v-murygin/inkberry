# How Inkberry works, and why

This page is for people who change the program. It says how the parts work together, which rules they keep and what the rules are good for. [plugins/reference.md](plugins/reference.md), [plugins/themes.md](plugins/themes.md) and [pages.md](pages.md) hold the rules for plugins, looks and the phone pages.

- [What it is for](#what-it-is-for)
- [Choices](#choices)
- [The parts](#the-parts)
- [From an event to a picture](#from-an-event-to-a-picture)
- [What the panel shows](#what-the-panel-shows)
- [Buttons](#buttons)
- [Plugins](#plugins)
- [Scripts that ask](#scripts-that-ask)
- [Plugins by other people](#plugins-by-other-people)
- [Phone pages](#phone-pages)
- [Network and time](#network-and-time)
- [Files](#files)
- [Panels](#panels)
- [Tests](#tests)

## What it is for

1. A panel on the wall that is useful every day without touching it.
2. A press is acknowledged at once and answered as fast as the panel allows.
3. Everything can be set up from a phone.
4. A plugin that somebody else has written is found and installed with a few presses.
5. Someone without a board can write a plugin and see it at once.
6. The same program and the same plugins work on very different panels, with any number of buttons.

**It has failed if** a plugin can freeze it or trap the user on a screen, if a press seems to be ignored, if it loses settings when the power goes, or if a new panel or language needs changes all over the code.

It stays light: on a Raspberry Pi Zero 2 W with a panel of 800×480, a picture from data that are there takes at most 0.3 seconds, and all processes together need at most 40 MB at the peak and 15 MB idle.

It does not try to be everything. There is no server of the project, no account, no access from outside the home, no update without a person who presses a button, no double press and no cursor that moves on the panel.

## Choices

| Question | Choice | Reason |
|---|---|---|
| Where it runs | one self-contained program on the board that has the panel | nothing else to install, and nothing that others have to keep running |
| Structure | two crates | logic that touches neither hardware nor network can be tested on any computer. More crates would only add ceremony |
| Drawing | HTML and CSS through Takumi, without a browser | a browser needs far more time and memory than a small board has |
| A picture | a short process of its own | it costs about 0.1 seconds, ends hangs and crashes, and gives its memory back |
| Code in plugins | JavaScript in QuickJS, and Python in Monty | most people know one of them. Engines have security holes, so they run only in the short process, see [Two languages](#two-languages) |
| Web services for plugins | a script of the plugin names the requests, the program sends them | anybody can connect any service without a change of the program, and still no code of a stranger has a network |
| Where plugins live | six are built in, all others in the repository [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins) | a plugin can come or change on any day without a release of the program, and the program stays small |
| Phone pages | finished HTML with a little script | small, and can be tested as text |
| Sign-in | a code on the panel | proves that the person is at the device, and nobody can forget it |
| Translations | JSON files with plural forms, as in i18next | tools for translators know them |

The old Zero W has an ARMv6 processor. Its program is built without scripts, so it runs only plugins without code.

## The parts

```
crates/core/      logic only: no hardware, network, files, web or drawing
  app             the state machine: events in, effects out
  schedule  buttons  settings  change  manifest  i18n
  job  data       messages to the short process; shared data
  load  sites     what a script asks and gets; the hosts that it may ask
  rights          what a plugin may do, read from its manifest
  image           palettes, dithering
  panel           descriptions, and the plan of a refresh
crates/inkberry/  the program
  run             main loop: carries out effects, turns results into events
  job             the short process: data, script, template, picture; or a script that asks
  fetch           the only way out to the network
  pictures        those that scripts have fetched
  trial           `inkberry load`, for authors
  others          plugins by other people: link, archive, folder, list
  keeper  store   changes and saves settings; files that survive a loss of power
  hw              the only code that touches pins (Linux)
  board  dev      the program on a board; the virtual panel for authors of plugins
  system          leaves the wish to switch the board off or restart it
  web             server, sign-in, pages
  own/  pages/    Home and notices; templates, styles and scripts of the phone pages
panels/  plugins/  themes/  locales/  fonts/
packaging/        the installer, the services, and system.sh, all that root does for the program
```

The other plugins, the guides for their authors, the skill with which AI assistants write plugins, and the list that every board reads are in [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins), see [The list](#the-list). `docs/plugins/` here has only what tests compare with the code.

- `crates/core` forbids unsafe code. The program denies it except where it cannot do without: `job/limit.rs`, an allocator that counts; `job/confine.rs`, the filter of the kernel; `memory.rs`, a setting of the C library; and one line of `job/script.rs`, which reads the bytes that a script gives to `fetch`.
- Code blocks and runs on threads: the main loop, buttons, light, panel, files, web, and a short one for each job and each fetch, so that a slow site or a slow card holds up no picture. `async` stays inside `web`.
- We have traits of our own only for what tests have to replace, such as `Fetch` and `Display`.
- One list each names the languages (`languages.rs`), the themes (`themes.rs`) and the panels (`FILES` in `panel/files.rs`). Besides, the code names only the theme that counts without a choice, `calendar`.

## From an event to a picture

**One way in.** Buttons, phone, timers and results are events in one queue. `App` in the core gets the time and one event, and answers with effects: run a job, show the picture, light, blink, fetch, save a state. It never reads a clock and never waits, so tests need no waiting either. The time is a steady clock and the wall clock, which is absent until it is set.

**A job makes one picture.** The program starts itself as a short process and sends it the files of the plugin, the event, settings, state, data, language, time and panel over a pipe. Back come a picture, a new state and the item that each action refers to. The process needs no files and no network, and [cannot reach them](#plugins-by-other-people). Pictures from the network and photos come over the same pipe. It is stopped after 5 seconds or when it takes more than 32 MB. Only one job for the panel runs at a time.

- The state is saved only if the job succeeded.
- A press or a change of settings makes a running job old: its state counts, its picture does not.
- "Done" refers to the item that was on the panel when the button went down, even if the list has changed since.
- The core knows a picture by its hash. If the hash is the same, the panel is not touched.

**A plugin that fails** leaves the old picture, blinks three times and is named among the problems. After three failures in a row it is skipped and tried every 30 minutes, or at once when someone chooses it or changes settings. If nothing else can be shown, a notice with the sign-in code appears.

## What the panel shows

A **screen** is a plugin with its settings; the phone pages say "plugin" for it. The same plugin may be there more than once, each time with a name, settings, data and hours of its own.

- The **list** holds the screens in order, each always or at chosen hours and days. The panel shows the first one whose time is now. With "Change every N minutes" it goes round those whose time is now.
- **By hand** beats the list. A screen that was chosen stays 10 minutes, or as long as the user has set. An action keeps it as well; then its view goes back to the first one.
- **Take over** beats both: a plugin may interrupt if the user allows it, as Note does with a new message. It ends with its action, with Next, when something else is chosen, or after an hour.
- A screen can **rest** until midnight or be **taken out** of the schedule, and keeps its settings and hours. Next, a button and the phone still open it.
- A screen with nothing to show is skipped. Next walks through the whole list, whatever the hours say.
- Hours are always in the time of the panel, also for a screen with a place of its own.

**Home** is a picture with one short line for each screen, the address and the sign-in code. It closes after a minute, or stays up to 10 minutes for a phone that needs the code. On a panel without buttons it also comes by itself, when the board was switched on and with a new address, because nobody could ask for it there. After the first time it does so at most once an hour, for the newest address, so that one that keeps changing does not flash the panel day and night. **Notices** take the place of a screen before the setup, without a clock, without any data, and if everything fails.

**When it refreshes:** at the start, when the visible picture has really changed, on a press, and on a panel without buttons for a new address. A refresh takes 10 to 20 seconds on a colour panel and flashes, so it must be worth it:

- Refreshes that nobody asked for keep the minimum interval of the panel. Presses and changed settings do not wait.
- A press uses the fast refresh, if there is one and the user has not switched it off. Everything else uses the normal one.
- `update` counts from midnight in local time, so a page changes at the full hour. New data wait for the next step, unless the screen had none or someone asked for a refresh; otherwise each fetch would be a refresh.
- Pages do not say when they were updated, and old data are marked with the time they are from, never with an age that grows.

## Buttons

| Buttons | First | Between | Last |
|---|---|---|---|
| 3 or more | short: next screen; hold: Home | actions of the plugin, the most important first | opens one chosen screen, at first Calendar, and goes back |
| 2 | the same | | the first action |
| 1 | short: next screen; hold: the first action | | |
| 0 | everything from the phone; Home [comes by itself](#what-the-panel-shows) | | |

- **Plugins declare actions by meaning, in the order of importance, never buttons.** So they work with any number of them. An action without a button is on the phone.
- **The first button belongs to the system** and cannot be given away, so no plugin can trap anyone. The user can give every other one an action, a screen, a refresh or nothing, and this beats the plugin.
- A short press counts on release, a hold after 0.8 seconds. There is no double press, because it would delay every single one.
- **The answer is at once,** although the picture is not: the light beside the panel goes on, and the phone says how long it takes. Two blinks mean that nothing can be done now.
- If a refresh takes longer than 5 seconds, the program waits one second for more presses of Next, so three quick presses move three screens in one refresh.
- While the panel draws, the last press is remembered, and an action only if it is marked with `repeat = true`. Any other action is refused: doing something like "Done" twice would be wrong.
- The phone sends the same commands as the buttons.

## Plugins

Built-in plugins are folders like all others and have no private powers. What they need, every plugin can have.

- **The program fetches, the plugin draws.** A manifest names sources and shared data. What draws, the page and the function `run`, makes no requests and gets only what was fetched. A source is an address, or a script that says what to ask, see [Scripts that ask](#scripts-that-ask).
- **Shared data** are metric, sorted and the same for every provider, so that a provider can be replaced. Before each picture they are cut to the present: no past hour is called "Now". The air is a request of its own, which only plugins that show it cause. It only adds to the weather: without it the page is drawn all the same, and it is not marked as old, because its forecast reaches three days ahead. That the request failed stands under Problems.
- **Calendars** are one list behind all plugins that show events, wherever [they come from](#calendars). Each screen chooses which it shows.
- **A plugin says nothing about its problems.** The program finds them, sorts them by general kinds, and one function writes the sentences for all pages.
- **A page on the phone** is made from the manifest, so a plugin by anybody gets the same one. If something is missing in the manifest, the page leaves it out, and `inkberry check` says so.
- **Looks** are fonts, colours by meaning and shared parts. A plugin that is built from the parts is right in every theme, also in one that comes later.
- **What people type** on the phone, a text or a list, is declared in the manifest as `[[input]]`. The program makes the page and keeps the entries in the state of the screen, so script and phone change the same object. Everything that concerns one screen is handled in order: a change from the phone waits for a running script and is applied to its result.
- **Photos** are turned and made smaller on the phone, without what the camera has noted. The board takes them in with a short process of its own and refuses anything larger.
- English is the main language. A text that a plugin lacks in the chosen one appears in English, and without English in the first language that has it. Dates and numbers follow the language in which the plugin appears. Whether the clock has 12 or 24 hours is one setting of the whole frame, and the unit of the wind one of Weather: neither follows the country or the language.
- The fonts do not have every character. Signs that are missing are left out and words become "…", never empty boxes.
- Pages use only the pure colours of the panel: every other one becomes a pattern of dots, which looks dirty in text and areas. Only photos are meant to be dithered, and that to the measured colours of the panel.

## Scripts that ask

A `url` in the manifest is enough for one plain GET. For a key in a header, a POST, several requests in a row or a picture, a source has a script with the function `load`. [plugins/reference.md](plugins/reference.md#scripts-that-ask) says what it can use. It runs in the short process, shut in like everything of a plugin, and only its answer goes into the data.

**No process waits for the network.** A script calls `fetch`. If the answer is there, it goes on. If not, the request is noted, and as soon as nothing else can go on, the process ends and names what it has noted. The program sends that and starts the script again from the beginning, now with all answers so far, until `load` returns.

- So a slow site holds no memory of an engine, the 5 seconds of a process count only calculating, and the process needs no way back to the program while it runs.
- The price is that a script with five requests in a row runs six times. In Python all requests are in a row, because `fetch` waits there. That is cheap beside the requests.
- It works because a run repeats exactly: the clock stands still, and chance gives the same numbers. An answer belongs to a request that is the same in method, address, headers and body, and is used once. No request is sent twice for it.
- From its first answer on, one `load` runs at a time, because the answers can take several megabytes. Until then it holds up no other, so a device that is switched off does not stop the rest.
- If a request gets no answer, the script runs again before the others of the same round are sent. They would often wait just as long, and are sent only if the script goes on without it.

**Whom a script may ask** stands in the manifest and in the settings, never in the script: the hosts of `sites`, with `https` and never at home, and the addresses that a person has typed into a setting of the type `address`, which may be at home. `crates/inkberry/src/fetch/exchange.rs` checks this before each request and after each redirect. A redirect leads only to the same ones. From a typed address it may also lead to the same host with or without `www.` and from `http` to `https`, because people type addresses like that. When the host or port changes, headers that can hold a key stay behind, and a request that would take its body along is refused, because the body can hold one too. The script cannot set headers that decide where a request ends or whom it asks.

**What a script knows, it can send** to each of these sites. No filter could prevent that, so it gets little and people read it before:

- It gets the settings of its screen with their secrets, and language, units, country, time zone, first weekday and size of the panel. Not the place, calendars, photos, what people have written, or the state.
- A script that needs a town has a text with `prefill = "place"`. The form proposes the town of the panel there, and a person can change it. The preview on that page already asks with the proposal, so the script has it before anybody has pressed "Add". That is why `rights` names the place: "Knows your place" stands beside the sites before the plugin is installed. The proposal carries coordinates, because a name alone often leads to another town: there are 98 places called Neustadt.
- `rights` therefore counts all settings as known to every site that a script may ask, whatever it really sends.

**Keys** are settings of the type `secret`. They have a type of their own that never prints itself, like the links of calendars, and lie beside the settings of the screen, under `secrets`. So whoever gets the settings, such as a page, a template, `run`, Home or the phone, does not get them. A form shows only whether there is one, and a key that is just being typed is never tried in a preview. What a source brings and what a script prints or throws is searched for the keys, and they are replaced. In messages this happens in the short process, before a text is cut, and also finds the beginning of a key, because the engine quotes parts of what it cannot read. This is for mistakes such as a service that repeats a key: a script that wants to hide one in its data can do so, but only its own sites and the panel ever see it. A plugin of the same name that comes from somewhere else, and each one from a file, begins without the keys: they were given to somebody else, and it could send them to sites of its own. The settings file is not encrypted, since the board would need the key for that beside it.

**A key belongs to the address beside it.** When the scheme, host or port of an address that a person has typed changes, the core drops the keys of that screen, unless new ones come in the same form. The form says so at the address as long as keys are saved. Otherwise anybody who is signed in could have a key that they cannot read sent to a site of their own. For the same reason a preview by GET with settings of a plugin is made only if the `Referer` is one of our own pages: a link elsewhere could have the board ask an address of its choice.

**A device that vouches for itself.** Proxmox, a NAS or a router at home answers by `https` with a certificate that it has made itself. A person can trust the certificate of one such device; the check is never switched off.

- It counts only for an address that a person has typed, whose host can only be at home (see `is_home`: a private address, a name without a dot or with an ending like `.local`), and only if it does lead there. A name of the internet is not enough even if it leads home: in a Wi-Fi of somebody else's making it could, and the person would be asked to trust a stranger with the key for that site. Everything else, such as `sites`, updates and the list, is checked against the public authorities alone.
- What is trusted is the SHA-256 of this one certificate for this host and port. What stands in it, such as names and dates, does not matter. The device still has to sign the handshake with the key of it, because anybody can copy the certificate.
- `crates/inkberry/src/fetch/device.rs` refuses an unknown certificate within the handshake. So until somebody has agreed, the device learns neither a path nor a header nor a key. The load ends there, and the script does not learn of it: it could show something else in place of the question.
- The page of the plugin shows the fingerprint, and a form can agree only to one that the program has met itself. If the device has shown another one meanwhile, the page that refuses the form does not offer that one: who presses again would agree without comparing. If the device shows another certificate later, the plugin gets no answer until somebody agrees again.
- It is kept in the settings of the screen under `trusted`, beside `secrets`, because both belong to the address that was typed. So it goes with the keys when that address changes or a plugin of the same name comes from somewhere else, and with the screen when that is removed.

**Pictures.** The first bytes of an answer say whether it is a JPEG or PNG. Such a one never reaches the script, which gets only a name made from its content. So the picture costs the engine no memory, and the same picture has the same name, by which the core sees that nothing has changed. It lies on the card in a file that has no name there, so nothing is left after a loss of power. A short process of its own turns it upright and makes it smaller, shut in as well, because nobody knows who has made it. On the page, only what the picture covers is reduced like a photo: the page is drawn a second time without it, and where both differ, there is the picture. Text beside it and over it stays sharp.

**Limits** hold for each `load`: requests, time, the size of each answer and of all, pictures, and values in the data. They stand in `core/load.rs`, `run/load.rs` and `fetch/exchange.rs`, and for authors in the reference. They are there for the memory of a small board, and so that a plugin does not trouble a free service.

The old Zero W has no engine for scripts, so such plugins do not run there.

### Two languages

The ending of a file, `.js` or `.py`, tells the language. Both get the same data, limits and rules, for `load` and for `run`; `job/script.rs` and `job/python.rs` only translate.

- **Why Python:** many who own a Raspberry Pi know it and no JavaScript.
- **Why not the usual Python:** CPython would be a second program on the board, with a version of its own and with access to files and the network. Monty is an interpreter in Rust, so it is a part of our one program. It gives a script no files, network or environment, and the filter of the kernel holds it like the other engine.
- **What it costs:** the program has 35.3 MB instead of 27.5, and a `load` takes up to 12.6 MB at its peak instead of 7.8. On a Zero 2 W, a plugin in Python with two requests takes 0.3 seconds of the processor and 12 MB.
- **What is open:** Monty is a beta, and lacks a part of the language and most of the library. Each release changes its interface, so `Cargo.toml` names one exact version. A new one can change what a plugin may use: run the tests, and compare the list in [plugins/reference.md](plugins/reference.md#in-python).
- `hmac` and `urllib.parse`, which Monty lacks, and `fetch` are small files of ours in `job/python/`.

So the [guide for authors](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/web.md#which-language) says: no script where an address is enough, otherwise JavaScript, and Python only for a service that wants its requests signed.

## Plugins by other people

A plugin comes from the list, from its link or from a ZIP file, and all three go the same way; only the question before differs, see [One press](#one-press). [Try and share a plugin](https://github.com/v-murygin/inkberry-plugins/blob/main/docs/share.md) says what authors have to do.

**Taking one in**

- A link leads to a public repository on GitHub, GitLab or Codeberg. The board asks for the newest commit in git's own protocol and fetches the archive of exactly this commit, so it needs neither git nor an account.
- The archive goes to the memory card and is read as a stream, with limits on size and number. **No path out of it is ever written:** only files with known names are taken, and the program puts their addresses together itself.
- A person sees a picture and what the plugin may do, and then decides. Before anything is installed, the board draws the first sample as it draws every page, so a plugin that cannot draw never replaces one that works. Agreed is what the page showed: if the installed version has changed since, the page comes again.
- **Nobody declares rights.** `rights` in the core reads them from the manifest: sites, devices at home, settings in addresses, calendars, place, photos, what people write, a script. A list by the author could differ from what the plugin does. A device at home needs a tick of its own, and so does an address that a person types.
- Files are written and synced in a folder beside, and then only renamed. So when the power goes, either the old or the new plugin is whole. `.source.json` in the folder of the plugin says where it came from, with a hash of its files.
- One check runs at a time, because two would need the memory twice. Of every plugin the templates, the script and the texts of two languages stay in memory, so there are limits for one and for all together; samples and other languages are read from the card when a page wants them.

**Shutting it in**

- The processes that make a picture, run a script that asks or shrink a picture from the network set a filter of the kernel (seccomp) before they read anything of the plugin. From then on it cannot open files, use the network or start programs. This holds for our plugins too, so every test of a picture on such a computer tries it.
- It exists for Linux on 64-bit ARM. If the kernel refuses it, plugins by others that have a script are not drawn. The program for the old Zero W has no filter, but it has no scripts either. On other computers nothing shuts a plugin in, and the pages say so.
- The data come only from what the manifest names or a person has typed, see [Scripts that ask](#scripts-that-ask) and [Network and time](#network-and-time). Calendars, place and photos reach only a plugin that names them.
- A plugin that somebody copies to the board by hand counts as allowed, and is shut in like the others.
- What stays: a site learns the internet address of the home and the settings in its address, or with a script that asks all settings of the plugin, also keys. And a picture can say what is not true.

**Updating it**

- Nothing updates by itself. When somebody opens Plugins, the board asks once a day for the list and for the newest commit behind each link. If that is another one, it fetches the manifest and offers an update only for a higher `version`.
- If the new version may do more than the installed one, that stands first, and has to be allowed.
- A tag and a file have no new versions. What came from the list follows the list, not its repository.
- Settings, hours, photos and what was written stay.

### The list

"More plugins" on the phone is the list of [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins), the store. There each plugin is a folder, `plugins/ID/`, and the name of the folder is its id.

- **Two ways in:** an author opens a pull request with the folder, or gives the link of a repository of their own in a form, and a keeper copies the files. Either way the files lie in the store and are read there before they are merged. [Its CONTRIBUTING.md](https://github.com/v-murygin/inkberry-plugins/blob/main/CONTRIBUTING.md) says what the keepers look at, in the first version and in each later one. That is no promise that a plugin is safe, and the pages do not say so.
- **The list is made, never written.** After each change of a plugin on the branch `main` there, a workflow runs `inkberry catalog make` and puts the result on the branch `catalog`: `plugins.json` and one picture for each plugin. So an entry cannot say anything but what the files say, nobody forgets it, and two authors never change the same line.
- **An entry names a commit and the hash of the files,** so a board installs exactly what was looked through, also while the next version is being written. The picture is no part of the plugin and not in the hash, so `inkberry catalog check` names one that has changed. A plugin that has not changed keeps its entry. Everything else in it is made from the files too: texts, category, which is one of eleven words, and what the plugin may do.
- The board fetches the list and the pictures from GitHub and keeps them; the phone asks only the board.
- **`withdrawn.json`** in the store is written by people. It warns of a plugin by its link or its hash. Then nobody can install it any more, and who has it reads the warning. Nothing is deleted from a board.
- **`first.json`** there is written by people too: the ids of the plugins that stand first under "More plugins", in this order, as long as they are not installed. The rest of the six places goes to the first of each category.
- `inkberry catalog` is for the store and its authors, and no board needs it. It is a part of the program so that the store needs no Rust, and checks a plugin with the same code that later reads it on the board.

### One press

On a card in the list stand the picture, the name, the author and one sentence. "What it may do" opens what the plugin may do and whether it needs a key. **Install** there installs at once and opens the page on which the plugin is set up and added.

**Why that is still the decision of a person.** What a page in between would say stands on the card already, in the same plain words, beside the button. It is read from the manifest like everywhere, and the hash makes sure that the files are those which the card is about, also when a press that failed is tried again. People have read these files. And nothing is on the panel until the plugin has been added on the next page. A question that always comes and says nothing new is soon pressed away unread, also on the day when it matters.

So a page comes before only where there is something to decide:

- **A device at home or an address that a person types** needs its tick, also for a plugin from the list: some devices do something as soon as they are asked, and nobody but the person knows which one it is. The page with the tick comes first, and one more press installs the plugin.
- **A link or a file from elsewhere** nobody has read. Its page comes first, with everything that it may do.
- **An update that wants more** than the installed version shows first what is new.

## Calendars

A calendar has one of four sources: a link, a collection of an account, a file, or holidays. `crates/inkberry/src/fetch/calendars.rs` turns each into the same events, so no plugin learns where they come from.

- **There is no way for a plugin to bring events.** It would need a place for them, rights, and an order among plugins. What people want as events is built in. A service that answers for one day, like one for name days, would need a hundred requests, and the times of prayer would push everything else out of the list.
- **An account is there once,** with its address, name and password, and its calendars refer to it. Each one that is ticked counts as one of the 20, because each is loaded, chosen and named by itself. The memory does not grow with their number: they are read one after the other, and of all of them together only 1000 events stay. An account without calendars goes, with its password. Whoever types the address of one calendar adds it to those of the account, because the server then does not say which others there are.
- **A password belongs to its address.** With another scheme, host or port it has to be typed again, as [a key](#scripts-that-ask) has. What a server says about where its calendars are counts only for the path: the program puts it on the host that was typed. So no server can have the password sent elsewhere, and one behind a proxy that does not know its own name works too. Only iCloud spreads accounts over hosts of its own, so from `icloud.com` it may lead to others below it, by `https`.
- While somebody chooses among the calendars that were found, the password waits in the memory, for 10 minutes and for this one phone. No page gets it back, not even in a form with a mistake.
- The password goes along without being asked for (Basic). Digest would need MD5 and a second request each time, for a few old servers.
- A server at home may vouch for itself, as [a device](#scripts-that-ask) for a plugin. Its fingerprint lies with the account. A calendar by link has no such question, because its link is the secret, and it gets the message that nobody answers.
- **The server sends only the days that are shown.** The program works out repeating events itself and not by the server, because servers differ in that.
- **A file** is written to the card while it arrives, under a name made by chance, and goes again unless somebody saves it. What is left after a loss of power goes at the next start, but not while the settings are damaged. The reader is the same as for links, so a file can be as large as the answer to one.
- **Holidays** come from OpenHolidays, which has school holidays and regions, and from Nager.Date for all other countries. They are asked at most once a day. Regions for which only Nager.Date has days stand in the program, because it does not name them.
- There is no sign-in with an account of Google or Microsoft: it would need a server of the project. A link in the iCal format works with both.

## Phone pages

- The language is chosen in the first step of the setup and under Settings, and nowhere else. No page and no notice speaks two languages at once.
- **The setup** asks for the language, the place and how the frame hangs, and then shows the first plugin. How it hangs comes before that, so that the first picture is the right way up.
- Every page works without script, except for adding photos.
- **A form is one change.** It is compared with what its page showed, so that two phones do not overwrite each other. One thread applies the changes in order, saves them, and then tells the main loop.
- **Settings follow the panel.** Its description says what it can do, and the pages show only what applies. No code asks for a model by name. Settings that no longer fit are kept but hidden, so that going back loses nothing.
- **Nobody comes in without the panel.** Its code counts once and for 10 minutes. On a notice it counts as long as the picture stands, because a new one every ten minutes would flash all night. If the panel is missing, only devices that are signed in already get in, and no code is made for others.
- **A program at home**, such as an AI assistant, uses the addresses below `/api/`, see [control.md](control.md). It comes in with the same digits and is a signed-in computer like any browser, so there are no rights of its own to keep and nothing new to remove. These addresses call the same functions as the pages and never read a page or send its form, so that a change of a page breaks no program. Settings of a plugin start from the fields that its page would show now and change only what the program names, so both save the same. Its texts are English.
- **`/api/` never gives a key, or the link or the sign-in of a calendar.** `Settings`, `Screen` and `Calendar` write them when they are serialised, so the answers about the setup and the calendars are made key by key. An error does not repeat a value that was sent either, because it can be a key in the wrong place.
- **`/api/` never gives the picture with the code.** An assistant hands on what it sees to its maker. `Live::has_code` is true from the moment when the panel begins with Home or a notice, until another picture is there without an error. For the same reason a program learns with `Live::is_busy` that a picture is on its way, and does not take the old one for it.
- **A program hears what comes of its command,** because nobody stands in front of the panel and sees it. `Event::Ask` is a press with a number, and `Effect::Answered` comes back with the same number exactly once: when the core knows whether the panel draws, or that nothing can come of it any more. Unlike a press it is refused while the panel is busy, so that it never takes the place of anybody's press, and a press that comes later ends it. Next leaves out Home, which would have a new code each time. The server has one thread and never waits for the loop: after 30 seconds the answer is that it takes longer.
- **A program hears whether a change is drawn only when the picture is made.** A page hears it as soon as there is a job for another picture (`Asker::Page`), because it does not keep a person waiting. That picture can be the same as before, and a program would announce what never comes, so it waits for the comparison (`Asker::Program`), and for the data of the page that should be there, but not for those of others. All changes of a request go to the keeper together: it makes all or none, and there is one refresh.
- **Programs have five refreshes at once,** and one more after each minimum interval of the panel, all of them together. An assistant that is caught in a loop would otherwise have the panel flash for hours. What draws nothing is given back.
- **A program installs a plugin in two steps,** as a person does on two pages: it reads it, and then agrees to the SHA-256 of the files. So it can tell the person what the plugin may do, and what it agrees to is what was read. The ticks for devices at home are sentences in the first answer. Both steps are those of the pages, with the one check that the board has at a time. A sign-in for calendars has such steps, too, and waits in the list in which those of the pages wait.
- **Assistants use a command line tool,** `skills/inkberry-panel/`, and not MCP: it works wherever there is a terminal, and is in the context of an assistant only when it is needed. It is one file of Python without other parts, because it is copied with the skill. It sends the access only to the address that gave it, only at home, never after a redirect and never through a proxy on another computer. It waits only while the panel is busy, because then nothing has been done yet. What the board answers without JSON, such as the guard or an older version, it puts into words itself.
- **Changes come only from signed-in devices and from our own pages,** and no GET changes anything. Host names that are not the board's are refused. Otherwise other websites could reach it through the browser, and a plugin through its sources.
- **The program has no rights over the system.** To switch the board off, restart it or update Inkberry, it leaves an empty file in `/run/inkberry`. systemd sees it and starts `packaging/system.sh` as root, which knows these three names and reads nothing else. It answers with a word in `/run/inkberry-system`: what it does, or what has become of this wish. A wish that nobody takes within 15 seconds is taken back, so that no board goes off when nobody expects it any more.
- **An update is tried by the version that is known to work.** The script takes the newest release only if its number is higher, has the installer of that release put it in place, starts it and watches it for a minute. If the program ends in that time, or its pages do not answer although they did before, the version before comes back with its service. While the file `trying` is there, the program ends with an error if its panel is missing, instead of going on without it. That is also why nobody can update without a panel. If the power goes during the trial, the next start of the board goes back and does not try again: the new version may be what hangs the board. The script replaces itself only after the trial.
- **In its first five minutes a board refuses to go off.** The script checks this, not the page. Otherwise a stolen sign-in could switch it off after every start, before its owner can remove that phone. An update is not refused, because the board stays on.
- The port is 8080, because the program runs as an ordinary user, who may not open port 80.
- Traffic at home is not encrypted: no public authority certifies an address there. [phone.md](phone.md#what-to-know-about-safety) tells the user what follows from it.
- "Find my place" asks a service on the internet, because browsers tell a place only to pages over HTTPS. It asks only when someone presses the button, and sets nothing without a yes.

## Network and time

- All requests of the program go through `fetch`, also those that a script names, with limits on size, time and the sites that may be asked, also after a redirect.
- `http` connects only to devices at home. `https` connects to sites, because the certificate proves the host, and to a device at home only if a person has typed its address or the manifest names one that can be nowhere else. `sites` cannot name one at home. Otherwise the owner of a name could lead it into the home. Such a device may have a certificate of its own, see [Whom a script may ask](#scripts-that-ask). No source reaches the board itself.
- [phone.md](phone.md#whom-the-board-asks) lists everybody whom the program asks. A new address belongs there.
- Only an update of Inkberry is fetched by root, with curl, and only from the project's page.
- Without a network the last good data stay, and the program tries again.
- The board has no clock that runs without power. Until the time is set, nothing is fetched and no schedule counts. If it stays so, a signed-in phone gives the time.
- **Links of calendars, passwords for them and keys for plugins are secrets.** Their types never print themselves. The program writes them into no log, error message, page or picture.

## Files

- Settings are TOML that a person can read, states are JSON. The folder is open only to the user of the program.
- A file is written beside the old one, flushed and then renamed. The last good copy stays as `.old`, a damaged file as `.bad`.
- `told.json` has the address that a panel without buttons has shown last, and in which start of the board. It is written before the refresh, so a program that keeps failing does not show Home each time. It is no setting and may be lost.
- `panel.json` holds the name of the panel that was recognised last. It is no setting either.
- Unknown keys are kept and written back, so that an older version or a plugin that is gone loses nothing.
- **A key never changes its type or its meaning,** in any file that the program writes. Something new gets a new name. After an update that did not work, the version before has to read what the new one has written. `tests/data/last-release/` has the files of the last release, and a test reads them.
- A mistake in the settings is reported with its line and key, never with the value.

## Panels

Each panel is a file in `panels/` with its size in dots and inches, palette, pins, buttons, light, times and the steps of a refresh. A **family** is the way in which a controller switches the high voltage, not a model. `crates/core/src/panel/steps.rs` turns the steps into a plan and refuses a file that breaks the rules of its family. [CONTRIBUTING.md](../CONTRIBUTING.md#add-a-panel) says how to add one.

- A plan is a list of operations for one picture: reset, command with data, pause, wait until ready. The list can be tested without hardware.
- A plan has a start, a refresh, which begins by switching the high voltage on, and closing operations. **After the start, the closing ones always run,** whatever has failed, because the voltage must not stay on.
- The program waits up to 40 seconds for a refresh, or longer if the file says so, since the cold makes it slower. A panel that never says that it is busy gets this time in full.
- Only the pins that the file names are touched. Buttons are not taken for granted: on some boards the same pin means something else.
- `tested = true` is only for a panel that somebody has seen working.
- **If the panel is missing** at the start or cannot be opened, the pages open all the same, with the size and colours of the panel that was chosen or recognised last. Nothing is sent to a panel that is not recognised. The program looks every 10 seconds, without requesting a pin, and starts itself anew once the panel is there. Before the first phone has signed in, and while a new version is tried, it ends with an error instead.
- **A mat** can cover the edge of the picture. A page is then as large as what the mat leaves, so everything that is drawn or cropped for the panel fits by itself, and `run` puts a white edge around the finished picture, before it is compared with the last one and shown on the phone. The sides are those that one sees and do not turn with the panel. Small panels have no margins: the code on Home would become too small to read, and nobody could sign in and take them back.
- When the program is stopped, it lets a refresh finish first.

## Tests

- `./verify` runs what a change must pass: the tests of what it touches. A release runs all of them.
- The core is tested with lists of events and the effects that they must have, also with jumps of the clock, presses while the panel draws, and 0 to 5 buttons.
- Pages are compared with reference pictures, with a small tolerance. They are made on Linux in a container only, because each system draws a little differently. Dithering is compared exactly.
- The plan of every panel is compared with a trace of the maker's own driver, in `tests/traces/`. A list in the test names the few places where Inkberry departs from it.
- There are plugins that hang, crash and eat memory, damaged files and archives, and sites and redirects that are not allowed. Tests cut the power at every step of an update, of a plugin and of Inkberry itself.
- The reference pictures show 800×480 and 480×800, every look, colour and black and white, and more than one language. 1600×1200 is only checked for errors. Home and the notices also have a layout for small panels, shown at 250×122. It is for pages less than 400 dots wide, or less than 320 if they are at least 480 high. Both are also checked for errors on upright panels of several shapes. Weather is also checked for errors at 480×600 and 300×400, and Home and the notices in what the largest margins leave of the smallest panel that can have them. On other sizes the pages shrink or grow, and nobody looks at them.
