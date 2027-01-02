# Look and wording of the phone pages

The site is a room by day and by night. The panel hangs on its wall in its frame, the plugins stand below as prints on a shelf, and the schedule is a day over which sheets are hung. The light is that of the hour. The rest is type, mouldings, ruled lines and few boxes.

There are four main pages: **Panel** (what is on it now), **Plugins** (add, set up, delete), **Schedule** (what comes when) and **Settings** (only what is about the whole device, and all problems).

What belongs to a plugin is set on the page of that plugin: its look, content, calendars, place, units, name and hours. That page is made from the plugin's manifest and is the same for every author.

## Fonts

| Font | For | Weights |
|---|---|---|
| Sofia Sans | headings, names of buttons and plugins, times | 650, 700, 800 |
| Onest | everything else | 400, 600 |

Both are variable, cut down to Latin and Cyrillic (32 and 53 KB), under the OFL. Text is 1.0625 rem with a line of 1.5, a lead 1.125, small 0.9. Headings are 2.25, 1.625 and 1.25 rem; from 56 em on the first is 3.5 and the second 2.

## Colours

| Name | Day | Night | For |
|---|---|---|---|
| `wall` | #bccbcf | #232e38 | page |
| `paper` | #f4f6f3 | #303c47 | fields, slips |
| `ink` | #1a2024 | #eef1ee | text |
| `quiet` | #3b464d | #b6c2c9 | second text |
| `line`, `edge` | #98a9af, #617077 | #43525e, #8495a0 | between rows; around fields and buttons |
| `berry`, `on-berry` | #37347a, #fff | #c9c7fa, #1d1b40 | what can be pressed; text on it |
| `flag` | #dec748 | same | on the panel now, taken in the hand |
| `bad`, `on-bad` | #8c2529, #fff | #ffb3ae, #3a0d0f | a problem, and what takes something away; the mark on it |
| `good` | #1f5a3c | #9bdcb8 | a success |

- Beside these, `shade` and `deep` are for shadows, `bright` for the sun and `dim` for pictures in the dark.
- Text has a contrast of at least 4.5:1 against wall and paper, edges 3:1. A colour never stands without words.
- Sheets of the schedule have the inks of the panel: Today white, Weather blue, Calendar red, Tasks green, Photos slate, Note yellow. Any other plugin gets one of the six by its id, always the same.
- Pictures of the panel have its inks as they were measured for photos, beside a lighter white. At night they are dimmed.

## The wall and its light

- `room.js` stands in the head and sets the light before the page is seen: sun through the window, low gold at its ends, lamp from about 18:30 to 23:00, moon after that. Shadows fall away from it.
- Night colours count before 06:30, from 18:45, and always if the device asks for dark. Without script only the device decides.
- The hour is that of the panel, not of the phone, which can be in another time zone. Only the setup takes that of the phone until there is a place. On the page Panel the sun can be dragged to another hour; the page then shows that hour and returns after 20 seconds.
- Light never carries a meaning, and text never stands in it with less contrast.
- With reduced motion nothing flies, swings or blinks.

## Layout

- One column, from 56 em (900 px) on two: the picture stays at the left, what one does is at the right. At most 76 rem wide, lines at most 36 rem.
- **A new section begins at a moulding** across the whole wall. Groups of settings are apart by space alone. A thin line stands only between the rows of a list.
- In a row with a name, a text and an action, the first lines of all three share one baseline.
- The four pages stand in a line at the bottom of a phone, at the top from 56 em on. Neither it nor the line with Save covers what has the focus.
- What can be pressed is at least 2.75 rem (44 px) high, except a link inside a sentence.
- All sizes are in `rem`. With text of double size rows wrap, and nothing runs off the side at 320 px.

## Components

| Name | What it is |
|---|---|
| panel | frame, lamp, picture. A new picture is there as soon as the board has it and blinks for two seconds, not as long as the panel takes. Until the panel has finished, the title only says what comes, and one quiet line says that it is still drawing |
| keys | the panel's buttons in their places. Letter and word in one line, centred under the middle of the button, without plate or frame. One without a use is quiet and not underlined |
| print | a picture in a white mount; on a nail beside its settings, or standing on a shelf with its name. A plugin that waits for a calendar, a place or the first text or photo has its sample everywhere, and only its name if there is none. So has one whose address needs a setting, while it is being added |
| shelf | what can be shown or added. A place whose print is on the panel stays empty and says so. A plugin that waits for something of yours leads to its page instead of being shown; one that cannot be drawn is grey |
| mark | an exclamation mark in a disc at the corner of a plugin's picture, 44 px to press. It opens a popover with the problem. In the line of pages it stands at Plugins for your plugins, at Settings for the panel itself |
| slip | a piece of paper for one important thing: a trial, a question, an answer |
| set | one group of settings with its heading |
| pick, looks | choices in words; choices as pictures, two or four of them in pairs. A plugin with one look or none has no choice. The four ways to hang the frame are drawings; in the setup a tap on one also goes on |
| clock, days | a typed time; the days of the week |
| search for a place | a field, found places with the time there, and "Find my place" with a few quiet words that name what is sent and to whom. Below it one line with links to who is asked; licences and credits are in full under "About". What it finds is a question with "Yes, this is it", never a setting; the search stays below it |
| slip for writing | paper with the coloured edge of the plugin: a note in its yellow, a list with ruled lines, the first task large as on the panel. An empty one shows an example on the print, not in the field |
| wall of photos | prints in two columns, the newest first, in the colours of the panel. A tap leads to the page of one photo. The one on the panel hangs above them in the frame, with "Move the photo" |
| placing a photo | the photo in the window of the panel, in its plain colours while it moves and in those of the panel 0.45 s after. Four choices in a line: Automatic, Whole, Fill the panel, By hand, with one sentence for the one that is on. Moving or scaling chooses By hand; only there two short lines with a drawing say how: fingers on a touch device, otherwise mouse and wheel. One finger moves, two scale; the arrow keys, `+` and `-` do the same. The window takes at most 62 percent of the height of a phone, so the page can be scrolled beside it. Without script the first three choices are there, with a button that shows the picture |
| save line | appears after a change: small picture, "Not on the panel yet", Undo, Save. On a phone the buttons stand below the words. Later it says what happened |
| day | the hours with sky and sheets: a strip on Panel, the full height on Schedule. A plugin that waits for a calendar, a place or the first text or photo is not in it, as it is not on the panel |
| fact | a row on Settings: small picture of the present value, name, value, the way to change it. The picture says nothing that the words do not say |
| offer | a plugin in a list: its picture on the left, name, "by …", one sentence and its button on the right; below each other where there is no room. The same for our plugins, those of others and the list. In the list a small "What it may do" above the button opens in a few plain words what that is and whether it needs a key, because **Install** there installs at once |
| categories | a row of links above the whole list, "All" first, then those that have entries, each with their number. It scrolls sideways on a phone and fades out at the edge |
| rights | what a plugin by somebody else may do: one line in large letters for each thing, below it in small ones what follows from it. What an update wants in addition stands before it on paper of its own |
| paper for a file | a field with a dashed edge; the whole of it takes a file that is dropped. Without script it is the browser's own field |
| dialog | the question before anything goes: what happens, the action in red, Cancel, which has the focus. A native popover over a dimmed page. What it confirms needs no Save |

One filled button per part of a page, the others outlined. A red outline is for what takes something away. Two such buttons stand side by side, without text of their own: the dialog explains them.

## Sentences

- The answer is the title: "“Weather” is on the panel". Then until when, and what comes then.
- Say panel, plugin, look, schedule, link, code. Never screen, display, theme, URL, token.
- **Delete is not take out.** "Delete this plugin" removes it with its settings. "Leave out today" and "Take out of the schedule" only change when it comes.
- Buttons name what happens: "Check the link", not "OK".
- After saving there are two sentences, and the choice matters: "The panel is drawing, about 20 seconds." only if its picture changes, otherwise "Nothing on the panel changes now."
- A plugin that never comes by itself is "Not in the schedule". The page names the one that has all the time and offers hours of its own, or to show it instead of that one.
- **A problem** says what happened and since when, what the panel shows meanwhile, and one thing to do. The mark, the list under Settings and the page of a calendar take their sentences from one place, by kind, for plugins of any author. Only the line for the author is in English.
- A text that speaks of buttons is shown only on a panel that has some. Otherwise word it so that it is true for both.
- Before asking for a calendar's link, say who can read the calendar. Never show the link again, and no password or key for a plugin either.
- Data whose licence asks for a name have it at the foot of the plugin's page.
- Times follow the clock that was chosen for the panel: 18:30 or 6:30 PM. Write them with `Visit::time_of_day`, or `hm` in `site.js`. Fields understand both, and the words of the language: `6`, `630`, `6.30`, `6,30` and `6:30` are read as 06:30, `6:30 PM`, `6.30pm` and `630p` as 18:30, `24:00` and `12 AM` as midnight. The settings file, addresses and queries keep HH:MM.
- No "please", "oops" or exclamation marks. Quotation marks are those of the language: “ ” in English, « » in Russian, which uses small «вы» and «ё».
- Quote a provider's own words as its help page writes them.
- **A plugin by somebody else:** the page says what the program knows and promises no more. "The makers of Inkberry have looked through this plugin", never "safe" or "tested". What it may do comes from its manifest and never from words of its author, on a card of the list as well. Where nothing shuts plugins in, the page says that instead of "Everything else is closed to it".

## Languages

- English is the main language. Until somebody has chosen one, everything is in English: the notice on the panel, sign-in, the first page of the setup. No page speaks two languages at once.
- The language is chosen in two places, the first step of the setup and Settings, Language, and nowhere else. Each stands there by its own name. Only the setup may put that of the browser first.
- The text of a plugin that lacks the language of the page has a `lang` attribute of its own.
- A sentence is one text, also with a link or bold values in it (`linked` and `bold` in `parts.html`), and scripts fill in values by name (`insert` in `site.js`). Dates and lists come from `Formats`, never from pieces in a template: Chinese and German have another order, and Chinese other commas.

## Script and the content policy

- **The program writes finished HTML.** Lists, times, sentences and states are in the page. Every page works without script, except for adding photos, which the phone has to make smaller; what is missing then is only comfort: the sun, dragging, holding a key, the picture that follows a choice.
- **A form is one change.** It posts, and the answer is a 303 to the page of that thing. Only a search and a preview use GET. No GET changes anything. Photos and the file of a plugin have addresses of their own, because they do not fit into an ordinary form.
- **What takes minutes has a page of its own.** Checking a plugin by somebody else leads at once to `/install/…`, which says that the panel is reading and loads itself again, without script too. The result is kept for 10 minutes, so a phone may go to sleep. While the board restarts or goes off, or Inkberry is updated, a page of this kind stands in place of Settings and About. The one for off stops loading itself as soon as root has the wish: it is the last thing that the board can show.
- **What people agree to is what the page showed.** The form carries the version that was installed then. If it has changed, the page comes again and says so.
- **A field that is saved at once** can stand inside a form, like the tick of a task. The script sends it alone, as a change of its own, and says right there that it is saved and how to take it back. It is no open change: Save does not appear for it, and Undo does not touch it. Without script it is a field like the others and goes with Save.
- **What a dialog confirms counts at once,** as a change of its own. Other changes on the page stay unsaved and are not lost, and Undo does not touch what was confirmed. On the schedule one dialog serves all rows; without script its button acts at once, and the row offers the way back.
- **Who leaves with open changes is asked.** The browser asks where it can. An iPhone does not, so `form.js` asks in the dialog when a link of the page is tapped, also about chosen photos. A page with such a form sets `leave` for `layout.html`. Safari's own Back button cannot be caught.
- A page that comes back from the browser's cache is loaded again, because Safari empties some of its fields. Changes that were not saved are gone then. A refused page cannot be loaded again and goes back to its first entries.
- What script gives the focus shows its ring only to the keyboard.
- The policy forbids styles, handlers and scripts inside the HTML, also `style="…"`. A place on the day is therefore a class in steps of 5 minutes: `a6 a_30 b9` is 06:30 to 09:00. Script may set a style through the DOM.
- `<script type="application/json">` holds data and sentences for script, never code. So no language stands in a `.js` file.
- What page and script both write, such as the sheets of a day, is compared by a test.
- **A page has at most 46,080 bytes of CSS and script,** counted as they are served, without fonts, pictures, its JSON and what stands in `<noscript>`. Each page links only the files it needs.
- Whatever goes asks first, in the dialog, and says what is lost: a plugin, a calendar, a photo, a phone, a day or a place in the schedule. So do switching the board off, restarting it and updating Inkberry. What brings something back never asks.
