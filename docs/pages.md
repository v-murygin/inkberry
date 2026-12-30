# Look and wording of the phone pages

The site is a room by day and by night. The panel hangs on its wall in its frame, the plugins stand below as prints on a shelf, and the schedule is a day over which sheets are hung. The light is that of the hour. The rest is type, mouldings, ruled lines and few boxes.

There are four main pages: **Panel** (what is on it now), **Plugins** (add, set up, delete), **Schedule** (what comes when) and **Settings** (only what is about the whole device, and all problems).

What belongs to a plugin is set on the page of that plugin: its look, content, calendars, place, name and hours. That page is made from the plugin's manifest and is the same for every author.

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

- Text has a contrast of at least 4.5:1 against wall and paper, edges 3:1. A colour never stands without words.
- Sheets of the schedule have the inks of the panel: Today white, Weather blue, Calendar red, Tasks green, Photos slate, Note yellow. Any other plugin gets one of the six by its id, always the same.
- Pictures of the panel have its softened inks. At night they are dimmed.

## The wall and its light

- `room.js` stands in the head and sets the light before the page is seen: sun through the window, low gold at its ends, lamp from about 18:30 to 23:00, moon after that. Shadows fall away from it.
- Night colours count before 06:30, from 18:45, and always if the device asks for dark. Without script only the device decides.
- The hour is that of the device. On the page Panel the sun can be dragged to another hour; the page then shows that hour and returns after 20 seconds.
- Light never carries a meaning, and text never stands in it with less contrast.
- With reduced motion nothing flies, swings or blinks. The bar that shows how long the panel draws stays.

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
| panel | frame, lamp, picture; while it draws, the picture blinks and a bar runs as long as the panel takes |
| keys | the panel's buttons in their places. Letter and word in one line, centred under the middle of the button, without plate or frame. One without a use is quiet and not underlined |
| print | a picture in a white mount; on a nail beside its settings, or standing on a shelf with its name |
| shelf | what can be shown or added. A place whose print is on the panel stays empty and says so |
| mark | an exclamation mark in a disc at the corner of a plugin's picture, 44 px to press. It opens a popover with the problem. In the line of pages it stands at Plugins for your plugins, at Settings for the panel itself |
| slip | a piece of paper for one important thing: a trial, a question, an answer |
| set | one group of settings with its heading |
| pick, looks | choices in words; choices as pictures. A plugin with one look or none has no choice |
| clock, days | a typed time; the days of the week |
| search for a place | a field, found places with the time there, and "Find my place" with one quiet line that names what is sent and to whom. What it finds is a question with "Yes, this is it", never a setting; the search stays below it |
| save line | appears after a change: small picture, "Not on the panel yet", Undo, Save. Later it says what happened |
| day | the hours with sky and sheets: a strip on Panel, the full height on Schedule |
| fact | a row on Settings: small picture of the present value, name, value, the way to change it. The picture says nothing that the words do not say |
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
- Before asking for a calendar's link, say who can read the calendar. Never show the link again.
- Data whose licence asks for a name have it at the foot of the plugin's page.
- Times are always HH:MM. `6`, `630`, `6.30`, `6,30` and `6:30` are read as 06:30, `24:00` as midnight.
- No "please", "oops" or exclamation marks. English quotes are “ ”, Russian ones « »; Russian uses small «вы» and «ё».
- Quote a provider's own words as its help page writes them.

## Script and the content policy

- **The program writes finished HTML.** Lists, times, sentences and states are in the page. Every page works without script; what is missing then is only comfort: the sun, dragging, holding a key, the picture that follows a choice.
- **A form is one change.** It posts, and the answer is a 303 to the page of that thing. Only a search and a preview use GET. No GET changes anything.
- **What a dialog confirms counts at once,** as a change of its own. Other changes on the page stay unsaved and are not lost, and Undo does not touch what was confirmed. On the schedule one dialog serves all rows; without script its button acts at once, and the row offers the way back.
- The policy forbids styles, handlers and scripts inside the HTML, also `style="…"`. A place on the day is therefore a class in steps of 5 minutes: `a6 a_30 b9` is 06:30 to 09:00. Script may set a style through the DOM.
- `<script type="application/json">` holds data and sentences for script, never code. So no language stands in a `.js` file.
- What page and script both write, such as the sheets of a day, is compared by a test.
- **A page has at most 46,080 bytes of CSS and script,** counted as they are served, without fonts, pictures, its JSON and what stands in `<noscript>`. Each page links only the files it needs.
- Whatever goes asks first, in the dialog, and says what is lost: a plugin, a calendar, a photo, a phone, a day or a place in the schedule. What brings something back never asks.
