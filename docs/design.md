# How Inkberry works, and why

This page is for people who change the program. It says how the parts work together, which rules they keep and what the rules are good for. [plugins/reference.md](plugins/reference.md), [plugins/themes.md](plugins/themes.md) and [pages.md](pages.md) hold the rules for plugins, looks and the phone pages.

- [What it is for](#what-it-is-for)
- [Choices](#choices)
- [The parts](#the-parts)
- [From an event to a picture](#from-an-event-to-a-picture)
- [What the panel shows](#what-the-panel-shows)
- [Buttons](#buttons)
- [Plugins](#plugins)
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
4. Someone without a board can write a plugin and see it at once.
5. The same program and the same plugins work on very different panels, with any number of buttons.

**It has failed if** a plugin can freeze it or trap the user on a screen, if a press seems to be ignored, if it loses settings when the power goes, or if a new panel or language needs changes all over the code.

It stays light: on a Raspberry Pi Zero 2 W with a panel of 800×480, a picture from data that are there takes at most 0.3 seconds, and all processes together need at most 40 MB at the peak and 15 MB idle.

It does not try to be everything. There is no server of the project, no account, no access from outside the home, no update that installs itself, no double press and no cursor that moves on the panel.

## Choices

| Question | Choice | Reason |
|---|---|---|
| Where it runs | one self-contained program on the board that has the panel | nothing else to install, and nothing that others have to keep running |
| Structure | two crates | logic that touches neither hardware nor network can be tested on any computer. More crates would only add ceremony |
| Drawing | HTML and CSS through [Takumi](https://github.com/kane50613/takumi), without a browser | a browser needs far more time and memory than a small board has |
| A picture | a short process of its own | it costs about 0.1 seconds, ends hangs and crashes, and gives its memory back |
| Code in plugins | JavaScript in QuickJS | most people know it. Engines have security holes, so it runs only in the short process |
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
  rights          what a plugin may do, read from its manifest
  image           palettes, dithering
  panel           descriptions, and the plan of a refresh
crates/inkberry/  the program
  run             main loop: carries out effects, turns results into events
  job             the short process: data, script, template, picture
  fetch           the only way out to the network
  others          plugins by other people: link, archive, folder, list
  keeper  store   changes and saves settings; files that survive a loss of power
  hw              the only code that touches pins (Linux)
  board  dev      the program on a board; the virtual panel for authors of plugins
  web             server, sign-in, pages
  own/  pages/    Home and notices; templates, styles and scripts of the phone pages
panels/  plugins/  themes/  locales/  fonts/
examples/         two plugins that others install by their link
catalog/          the list of plugins that every board reads
skills/           how an AI assistant makes a plugin
```

- `crates/core` forbids unsafe code. The program denies it except in three small files that cannot do without: `job/limit.rs`, an allocator that counts; `job/confine.rs`, the filter of the kernel; and `memory.rs`, a setting of the C library.
- Code blocks and runs on threads: the main loop, buttons, light, panel, files, web, and a short one for each job and each fetch, so that a slow site or a slow card holds up no picture. `async` stays inside `web`.
- There are three traits of our own, for what tests have to replace: `Fetch`, `Display`, and `Git` for the command that keeps the list of plugins.
- One list each names the languages (`languages.rs`), the themes (`themes.rs`) and the panels (`FILES` in `panel/files.rs`). Besides, the code names only the theme that counts without a choice, `calendar`.

## From an event to a picture

**One way in.** Buttons, phone, timers and results are events in one queue. `App` in the core gets the time and one event, and answers with effects: run a job, show the picture, light, blink, fetch, save a state. It never reads a clock and never waits, so tests need no waiting either. The time is a steady clock and the wall clock, which is absent until it is set.

**A job makes one picture.** The program starts itself as a short process and sends it the files of the plugin, the event, settings, state, data, language, time and panel over a pipe. Back come a picture, a new state and the item that each action refers to. The process needs no files and no network, and [cannot reach them](#plugins-by-other-people). It is stopped after 5 seconds or when it takes more than 32 MB. Only one job for the panel runs at a time.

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

**Home** is a picture with one short line for each screen, the address and the sign-in code. It closes after a minute, or stays up to 10 minutes for a phone that needs the code. **Notices** take the place of a screen before the setup, without a clock, without any data, and if everything fails.

**When it refreshes:** at the start, when the visible picture has really changed, and on a press. A refresh takes 10 to 20 seconds on a colour panel and flashes, so it must be worth it:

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
| 0 | everything from the phone | | |

- **Plugins declare actions by meaning, in the order of importance, never buttons.** So they work with any number of them. An action without a button is on the phone.
- **The first button belongs to the system** and cannot be given away, so no plugin can trap anyone. The user can give every other one an action, a screen, a refresh or nothing, and this beats the plugin.
- A short press counts on release, a hold after 0.8 seconds. There is no double press, because it would delay every single one.
- **The answer is at once,** although the picture is not: the light beside the panel goes on, and the phone says how long it takes. Two blinks mean that nothing can be done now.
- If a refresh takes longer than 5 seconds, the program waits one second for more presses of Next, so three quick presses move three screens in one refresh.
- While the panel draws, the last press is remembered, and an action only if it is marked with `repeat = true`. Any other action is refused: doing something like "Done" twice would be wrong.
- The phone sends the same commands as the buttons.

## Plugins

Built-in plugins are folders like all others and have no private powers. What they need, every plugin can have.

- **The program fetches, the plugin draws.** A manifest names sources and shared data. A script makes no requests and gets only what was fetched.
- **Shared data** are metric, sorted and the same for every provider, so that a provider can be replaced. Before each picture they are cut to the present: no past hour is called "Now".
- **Calendars** are one list behind all plugins that show events. Each screen chooses which it shows.
- **A plugin says nothing about its problems.** The program finds them, sorts them by general kinds, and one function writes the sentences for all pages.
- **A page on the phone** is made from the manifest, so a plugin by anybody gets the same one. If something is missing in the manifest, the page leaves it out, and `inkberry check` says so.
- **Looks** are fonts, colours by meaning and shared parts. A plugin that is built from the parts is right in every theme, also in one that comes later.
- **What people type** on the phone, a text or a list, is declared in the manifest as `[[input]]`. The program makes the page and keeps the entries in the state of the screen, so script and phone change the same object. Everything that concerns one screen is handled in order: a change from the phone waits for a running script and is applied to its result.
- **Photos** are turned and made smaller on the phone, without what the camera has noted. The board takes them in with a short process of its own and refuses anything larger.
- English is the main language. A text that a plugin lacks in the chosen one appears in English, and without English in the first language that has it. Dates and numbers follow the language in which the plugin appears.
- The fonts do not have every character. Signs that are missing are left out and words become "…", never empty boxes.
- Pages use only the pure colours of the panel: every other one becomes a pattern of dots, which looks dirty in text and areas. Only photos are meant to be dithered, and that to the measured colours of the panel.

## Plugins by other people

A plugin comes from its link, from a ZIP file or from the list, and all three go the same way. [plugins/share.md](plugins/share.md#give-it-to-others) says what authors have to do.

**Taking one in**

- A link leads to a public repository on GitHub, GitLab or Codeberg. The board asks for the newest commit in git's own protocol and fetches the archive of exactly this commit, so it needs neither git nor an account.
- The archive goes to the memory card and is read as a stream, with limits on size and number. **No path out of it is ever written:** only files with known names are taken, and the program puts their addresses together itself.
- A person sees the picture of the first sample and what the plugin may do, and then decides. That picture is drawn as every other one, so a plugin that cannot draw never replaces one that works. Agreed is what the page showed: if the installed version has changed since, the page comes again.
- **Nobody declares rights.** `rights` in the core reads them from the manifest: sites, devices at home, settings in addresses, calendars, place, photos, what people write, a script. A list by the author could differ from what the plugin does. A device at home needs a tick of its own.
- Files are written and synced in a folder beside, and then only renamed. So when the power goes, either the old or the new plugin is whole. `.source.json` in the folder of the plugin says where it came from, with a hash of its files.
- One check runs at a time, because two would need the memory twice. Of every plugin the templates, the script and the texts of two languages stay in memory, so there are limits for one and for all together; samples and other languages are read from the card when a page wants them.

**Shutting it in**

- The process that makes a picture sets a filter of the kernel (seccomp) before it reads anything of the plugin. From then on it cannot open files, use the network or start programs. This holds for our plugins too, so every test of a picture on such a computer tries it.
- It exists for Linux on 64-bit ARM. If the kernel refuses it, plugins by others that have a script are not drawn. The program for the old Zero W has no filter, but it has no scripts either. On other computers nothing shuts a plugin in, and the pages say so.
- The data come only from what the manifest names, see [Network and time](#network-and-time). Calendars, place and photos reach only a plugin that names them.
- A plugin that somebody copies to the board by hand counts as allowed, and is shut in like the others.
- What stays: a site learns the internet address of the home and the settings in its address, and a picture can say what is not true.

**Updating it**

- Nothing updates by itself. When somebody opens Plugins, the board asks once a day for the list and for the newest commit behind each link. If that is another one, it fetches the manifest and offers an update only for a higher `version`.
- If the new version may do more than the installed one, that stands first, and has to be allowed.
- A tag and a file have no new versions. What came from the list follows the list, not its repository.
- Settings, hours, photos and what was written stay.

**Listing it**

- The list is `catalog/` in this repository: a file and one picture for each plugin. The board fetches it from GitHub and keeps it; the phone asks only the board.
- An entry names a commit and the hash of the files, so nobody gets anything but what was looked through. Everything else in it is made from the files of the plugin, also its category, which is one of eleven words.
- An author asks with a form and gives the link. [CONTRIBUTING.md](../CONTRIBUTING.md#add-a-plugin-to-the-list) says what the makers look at, in the first version and in each later one. That is no promise that a plugin is safe, and the pages do not say so.
- `withdrawn` in the same file warns of a plugin by its link or its hash. Then nobody can install it any more, and who has it reads the warning. Nothing is deleted from a board.

## Phone pages

- The language is chosen in the first step of the setup and under Settings, and nowhere else. No page and no notice speaks two languages at once.
- Every page works without script, except for adding photos.
- **A form is one change.** It is compared with what its page showed, so that two phones do not overwrite each other. One thread applies the changes in order, saves them, and then tells the main loop.
- **Settings follow the panel.** Its description says what it can do, and the pages show only what applies. No code asks for a model by name. Settings that no longer fit are kept but hidden, so that going back loses nothing.
- **Nobody comes in without the panel.** Its code counts once and for 10 minutes. On a notice it counts as long as the picture stands, because a new one every ten minutes would flash all night.
- **Changes come only from signed-in devices and from our own pages,** and no GET changes anything. Host names that are not the board's are refused. Otherwise other websites could reach it through the browser, and a plugin through its sources.
- The port is 8080, because the program runs as an ordinary user, who may not open port 80.
- Traffic at home is not encrypted: no public authority certifies an address there. [phone.md](phone.md#what-to-know-about-safety) tells the user what follows from it.
- "Find my place" asks a service on the internet, because browsers tell a place only to pages over HTTPS. It asks only when someone presses the button, and sets nothing without a yes.
- There is no sign-in with an account of Google or others for calendars: it would need a server of the project. A link in the iCal format works with all of them.

## Network and time

- All requests go through `fetch`, with limits on size, time, type and the sites that may be asked, also after a redirect.
- `http` connects only to devices at home. `https` connects to sites, because the certificate proves the host, and to a device at home only if a person has typed its address or the manifest names one that can be nowhere else. Otherwise the owner of a name could lead it into the home. No source reaches the board itself.
- [phone.md](phone.md#whom-the-board-asks) lists everybody whom the program asks. A new address belongs there.
- Without a network the last good data stay, and the program tries again.
- The board has no clock that runs without power. Until the time is set, nothing is fetched and no schedule counts. If it stays so, a signed-in phone gives the time.
- **Links of calendars are secrets.** Their type never prints itself. They are not in logs, error messages, pages or pictures.

## Files

- Settings are TOML that a person can read, states are JSON. The folder is open only to the user of the program.
- A file is written beside the old one, flushed and then renamed. The last good copy stays as `.old`, a damaged file as `.bad`.
- Unknown keys are kept and written back, so that an older version or a plugin that is gone loses nothing.
- A mistake in the settings is reported with its line and key, never with the value.

## Panels

Each panel is a file in `panels/` with its size, palette, pins, buttons, light, times and the steps of a refresh. A **family** is the way in which a controller switches the high voltage, not a model. `crates/core/src/panel/steps.rs` turns the steps into a plan and refuses a file that breaks the rules of its family. [CONTRIBUTING.md](../CONTRIBUTING.md#add-a-panel) says how to add one.

- A plan is a list of operations for one picture: reset, command with data, pause, wait until ready. The list can be tested without hardware.
- A plan has a start, a refresh, which begins by switching the high voltage on, and closing operations. **After the start, the closing ones always run,** whatever has failed, because the voltage must not stay on.
- The program waits up to 40 seconds for a refresh, or longer if the file says so, since the cold makes it slower. A panel that never says that it is busy gets this time in full.
- Only the pins that the file names are touched. Buttons are not taken for granted: on some boards the same pin means something else.
- `tested = true` is only for a panel that somebody has seen working.
- When the program is stopped, it lets a refresh finish first.

## Tests

- `./verify` runs everything that a change must pass.
- The core is tested with lists of events and the effects that they must have, also with jumps of the clock, presses while the panel draws, and 0 to 5 buttons.
- Pages are compared with reference pictures, with a small tolerance. They are made on Linux in a container only, because each system draws a little differently. Dithering is compared exactly.
- The plan of every panel is compared with a trace of the maker's own driver, in `tests/traces/`. A list in the test names the few places where Inkberry departs from it.
- There are plugins that hang, crash and eat memory, damaged files and archives, and sites and redirects that are not allowed. A test cuts the power at every step of an update.
- The reference pictures show 800×480 and 480×800, every look, colour and black and white, and more than one language. 1600×1200 is only checked for errors. Home and the notices also have a layout for 250×122. Weather is also checked for errors at 480×600 and 300×400. On other sizes the pages shrink or grow, and nobody looks at them.
