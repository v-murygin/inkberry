//! Reads what a form sends. Every form has the hidden fields `change`, its kind, and `seen`; those
//! of the setup have `setup` as well. Its other fields:
//!
//! - `language`: `lang`; `units`, `metric` or `imperial`, and `clock`, `12` or `24`, if it shows them
//! - `zone`: `time_zone`
//! - `place`: `place`, as `place` gives it
//! - `panel`: `rotation` in degrees; if the form shows them the boxes `fast` and `light`, each also
//!   once empty, so that one that is off is not missing
//! - `buttons`: `buttons.B` and so on, as `role` gives it, or `offer` for what the screen offers; the
//!   box `labels`
//! - `schedule`: `order` for each screen, in order; for each of them `when.ID`, `always`, `chosen` or
//!   `off`, `day.ID` for each day, `from.ID` and `to.ID`; `turns`, `0` or `1`, and
//!   `change_every_minutes`, which counts only with `1`; `by_hand_minutes`; the buttons `up` and
//!   `down`, which move the screen that they name, `instead`, which moves it above the one that leaves
//!   it no time, and `give`, which gives it hours of its own as well
//! - `screen`: `id` unless it is a new one; `plugin`; `settings.key` for each setting that the panel
//!   can use, for each calendar again, and once empty so that none can be chosen; `secret.key` for
//!   each secret, empty if it stays, and the box `forget.key`, which takes it away: neither ever
//!   comes back to a page; if the form shows them `when`, `day`, `from` and `to` as above, `theme`,
//!   `view`, `name`, which may be empty, `place`, `panel` or `own`, with `town`, as `place` gives it, and `units`, `home`, `metric` or
//!   `imperial`
//!
//!   What people type into a plugin is in the same form, and `read_entry` reads it. For a text:
//!   `input.text`; `input.seen`, when the message was sent that the form showed, or empty; the button
//!   `input.erase`. For a list, in the order of the page: `input.line` with the id of each line;
//!   `input.seen.ID`, `mark/done/place` as `Seen` has them, with `done` 0 or 1; `input.text.ID` if the
//!   line is open; `input.done` with the id of each ticked one; `input.new` for each new one; the
//!   buttons `input.up`, `input.down` and `input.delete` with an id
//! - `now`: one of the buttons `rest`, for today, `wake`, `out` and `back`, each with the id of a
//!   screen
//! - `trust`: `id`; `site`, the host and port of a device, and its `fingerprint`, as the page shows them
//! - `remove`: `id`
//! - `calendar-name`: `name`, `to` and, for the way back, `from`, the id of a plugin
//! - `calendar-remove`: `name` and `from`
//! - `start`: nothing
//! - `photo`, which `/photos/…` takes: `id`, `photo`, its name, and `fit`, see `typed` there
//!
//! A box is `on`, or missing if it is off. `off` says that a screen is not in the schedule: its hours
//! stay as they are. The form of a screen also takes it out with that, and the others put it back.
//! A form with a link of a calendar goes through `calendars`, which names its fields.

use std::collections::BTreeMap;

use inkberry_core::Map;
use inkberry_core::change::{Change, Edit, Refusal, offered};
use inkberry_core::data::Place;
use inkberry_core::home::whole;
use inkberry_core::input::{Entry, LineButton, Seen, SentLine};
use inkberry_core::manifest::{InputKind, Manifest, Setting, SettingKind};
use inkberry_core::schedule::hidden_by;
use inkberry_core::settings::{Hours, Margins, Role, Secret, Settings, Turn};
use jiff::civil::{Date, Time};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::day::USUAL;
use super::time_of_day;
use super::words::WEEK;
use crate::fetch::escape_all;
use crate::fetch::places::Found;
use crate::languages::LOCALES;
use crate::themes;
use crate::web::site::{Saved, State};

/// The buttons of the schedule that change its other fields.
const ARROWS: [&str; 4] = ["up", "down", "give", "instead"];
/// Those of `now`.
const NOW: [&str; 4] = ["rest", "wake", "out", "back"];

/// How the fields with secrets begin.
const SECRET: &str = "secret.";
/// And those that say that one was typed and has to be typed again.
pub(super) const AGAIN: &str = "again.";

/// The fields of a form or an address, in order. A name can come more than once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form(pub(super) Vec<(String, String)>);

impl Form {
    pub fn parse(text: &[u8]) -> Form {
        Form(form_urlencoded::parse(text).into_owned().collect())
    }

    /// The first with this name.
    pub fn get(&self, name: &str) -> Option<&str> {
        let field = self.0.iter().find(|(field, _)| field == name)?;
        Some(&field.1)
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let fields = self.0.iter().filter(move |(field, _)| field == name);
        fields.map(|(_, value)| value.as_str())
    }

    pub(in crate::web) fn fields(&self) -> Vec<(String, String)> {
        self.0.clone()
    }

    pub(super) fn by_name(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut values: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (name, value) in &self.0 {
            values.entry(name).or_default().push(value);
        }
        values
    }

    pub(in crate::web) fn set(&mut self, name: &str, values: impl IntoIterator<Item = String>) {
        self.0.retain(|(field, _)| field != name);
        let values = values.into_iter().map(|value| (name.to_owned(), value));
        self.0.extend(values);
    }

    /// What a page gives on with its other fields when it searches for a place.
    pub fn carried(&self) -> Vec<(String, String)> {
        let own = ["q", "locate"];
        let fields = self.0.iter().filter(|(name, _)| !own.contains(&&**name));
        fields.cloned().collect()
    }

    /// Whether it says how a plugin is set.
    pub(in crate::web) fn has_settings(&self) -> bool {
        self.0.iter().any(|(name, _)| name.starts_with("settings."))
    }

    /// Nobody may read a secret from a page or from a preview. What is left says that one was typed.
    pub(in crate::web) fn drop_secrets(&mut self) {
        for (name, value) in &mut self.0 {
            if let Some(key) = name.strip_prefix(SECRET)
                && !value.trim().is_empty()
            {
                (*name, *value) = (format!("{AGAIN}{key}"), "on".to_owned());
            }
        }
        self.0.retain(|(name, _)| !name.starts_with(SECRET));
    }

    /// Before it comes again: the person has now seen how things are, and arrows have done their
    /// work. A list gets the screens that have come meanwhile, and loses those that have gone.
    /// Without the new time of a message its text would be refused for ever.
    pub fn renew(&mut self, state: &State, today: Option<Date>) {
        if self.get("change") == Some("schedule") {
            *self = self.pressed(state);
            let screens = &state.setup.settings.screens;
            let mut order: Vec<_> = self.all("order").map(str::to_owned).collect();
            order.retain(|id| screens.iter().any(|screen| screen.id == *id));
            let new = screens.iter().filter(|screen| !order.contains(&screen.id));
            let new: Vec<_> = new.map(|screen| screen.id.clone()).collect();
            self.set("order", order.into_iter().chain(new));
        }
        self.drop_secrets();
        if let Ok(edit) = read(self, state, today) {
            let seen = edit.change.seen(&state.setup.settings);
            self.set("seen", [seen.to_string()]);
        }
        if self.has("input.seen") {
            self.set("input.seen", [self.sent(state)]);
        }
    }

    /// When the message was sent that the screen has now, or empty.
    fn sent(&self, state: &State) -> String {
        let sent = self.get("id").and_then(|id| {
            let (_, manifest) = state.setup.screen(id)?;
            let message = state.states.get(id)?.get(&manifest.inputs.first()?.key)?;
            message.get("sent")?.as_str()
        });
        sent.unwrap_or_default().to_owned()
    }

    /// Makes it the form on the page of a photo.
    pub(in crate::web) fn of_photo(&mut self, screen: String, name: String) {
        self.set("change", ["photo".to_owned()]);
        self.set("id", [screen]);
        self.set("photo", [name]);
    }

    /// One box of a list, and the screen that has it.
    pub(in crate::web) fn tick(&self) -> Result<(String, Entry), Refusal> {
        let tick = Entry::Tick {
            line: self.number("line")?,
            done: self.has("done"),
        };
        Ok((self.read("screen", |id| Some(id.to_owned()))?, tick))
    }

    /// The id of the screen that it is about.
    pub(super) fn screen(&self) -> Option<&str> {
        let is_now = self.get("change") == Some("now");
        let mut buttons = NOW.into_iter().filter(|_| is_now);
        let named = buttons.find_map(|button| self.get(button));
        named.or(self.get("id"))
    }

    /// The name of the calendar that it is about; none if it brings a new one.
    pub(super) fn calendar_name(&self) -> Option<&str> {
        match self.get("change")? {
            "calendar" => self.get("replace"),
            "calendar-name" | "calendar-remove" => self.get("name"),
            _ => None,
        }
    }

    /// The address of the page that has this form, without its first `/`.
    pub(super) fn page(&self) -> String {
        let id = || escape_all(self.get("id").unwrap_or_default());
        let kind = self.get("change").unwrap_or_default();
        if self.get("setup").is_some() {
            return match kind {
                "language" => "setup/language",
                "panel" => "setup/hangs",
                "start" => "setup/ready",
                _ => "setup/place",
            }
            .to_owned();
        }
        match kind {
            "language" => "settings/language".to_owned(),
            "zone" | "place" => "settings/place".to_owned(),
            "panel" => "settings/panel".to_owned(),
            "buttons" => "settings/buttons".to_owned(),
            "schedule" | "now" => "schedule".to_owned(),
            "screen" if self.get("id").is_none() => {
                let plugin = self.get("plugin").unwrap_or_default();
                format!("plugins/add/{}", escape_all(plugin))
            }
            "screen" | "trust" | "remove" => format!("plugins/{}", id()),
            "photo" => {
                let photo = self.get("photo").unwrap_or_default();
                format!("plugins/{}/photos/{}", id(), escape_all(photo))
            }
            "calendar" | "calendar-name" | "calendar-remove" => self.calendar(self.calendar_name()),
            "account" => format!("{}/sign-in", self.calendar(None)),
            _ => String::new(),
        }
    }

    /// The page of a calendar below the plugin from which one came; without one that to connect it.
    fn calendar(&self, name: Option<&str>) -> String {
        let from = escape_all(self.get("from").unwrap_or_default());
        match name {
            Some(name) => format!("plugins/{from}/calendar?name={}", escape_all(name)),
            None => format!("plugins/{from}/calendars/add"),
        }
    }

    /// The address to go on with when the change is saved.
    pub(in crate::web) fn next(&self, change: &Change, saved: &Saved) -> String {
        let is_setup = self.get("setup").is_some();
        let page = match (change, &saved.screen) {
            (Change::Start, _) => return "/setup/done".to_owned(),
            (Change::Panel { .. }, _) if is_setup => return "/setup/ready".to_owned(),
            // It knows the next step.
            _ if is_setup => return "/setup".to_owned(),
            (Change::Screen { id: None, .. }, Some(id)) => {
                format!("plugins/{}/added", escape_all(id))
            }
            (Change::Screen { id: None, .. }, _) => "plugins".to_owned(),
            (Change::Remove { .. }, _) => "plugins?deleted".to_owned(),
            (Change::RenameCalendar { to, .. }, _) => self.calendar(Some(to.trim())),
            (
                Change::RemoveCalendar { .. }
                | Change::Account { .. }
                | Change::Calendar {
                    replaces: false, ..
                },
                _,
            ) => {
                // It leads on to the list.
                let from = self.get("from").unwrap_or_default();
                format!("plugins/{}/calendars", escape_all(from))
            }
            _ => self.page(),
        };
        let draws = match saved.draws {
            Some(true) => "=draws",
            Some(false) => "=still",
            None => "",
        };
        let and = if page.contains('?') { '&' } else { '?' };
        format!("/{page}{and}saved{draws}")
    }

    /// The same form after its arrows without script have changed the other fields.
    fn pressed(&self, state: &State) -> Form {
        let mut order: Vec<_> = self.all("order").map(str::to_owned).collect();
        // Those that are out keep their place, so an arrow passes over them.
        let is_in = |id: &str| state.setup.screen(id).is_some_and(|(its, _)| !its.out);
        let here: Vec<_> = (0..order.len())
            .filter(|&place| is_in(&order[place]))
            .collect();
        let is = |place: usize, button| self.get(button) == Some(&*order[place]);
        let mut pairs = here.windows(2).map(|pair| (pair[0], pair[1]));
        if let Some((upper, lower)) = pairs.find(|&(a, b)| is(a, "down") || is(b, "up")) {
            order.swap(upper, lower);
        }
        let mut form = self.clone();
        if let Some(id) = self.get("instead").or(self.get("give"))
            && let Some(above) = self.above(id, &order, state)
        {
            order.retain(|other| other != id);
            order.insert(above, id.to_owned());
        }
        let has_hours = |id: &&str| self.get(&format!("when.{id}")) == Some("chosen");
        if let Some(id) = self.get("give").filter(|id| !has_hours(id)) {
            let settings = &state.setup.settings;
            let [from, to] = USUAL.map(|time| time_of_day(time, settings, settings.language()));
            for (name, value) in [("when", "chosen".to_owned()), ("from", from), ("to", to)] {
                form.set(&format!("{name}.{id}"), [value]);
            }
            let week = WEEK.map(|day| json!(day).as_str().unwrap_or_default().to_owned());
            form.set(&format!("day.{id}"), week);
        }
        form.set("order", order);
        form.0.retain(|(name, _)| !ARROWS.contains(&name.as_str()));
        form
    }

    /// The place of the screen that leaves this one no time, as the form has them now.
    fn above(&self, id: &str, order: &[String], state: &State) -> Option<usize> {
        let mut setup = state.setup.clone();
        let place = |id: &str| order.iter().position(|other| other == id);
        setup.settings = self.draw(&setup.settings);
        setup.settings.change_every_minutes = 0;
        place(&hidden_by(&setup, id, |_| true)?.id)
    }

    /// The schedule as the form has it now, but for hours and numbers that cannot be read.
    pub(super) fn draw(&self, settings: &Settings) -> Settings {
        let mut settings = settings.clone();
        let lang = settings.language().to_owned();
        let place = |id: &str| self.all("order").position(|other| other == id);
        settings
            .screens
            .sort_by_key(|screen| place(&screen.id).unwrap_or(usize::MAX));
        for screen in &mut settings.screens {
            if let Ok(Some(when)) = hours(self, &format!(".{}", screen.id), &lang) {
                screen.when = when;
            }
        }
        let number = |name| self.get(name)?.trim().parse().ok();
        settings.change_every_minutes = match self.get("turns") {
            Some("1") => number("change_every_minutes").unwrap_or(30),
            _ => 0,
        };
        settings.by_hand_minutes = number("by_hand_minutes").unwrap_or(settings.by_hand_minutes);
        settings
    }

    /// Reads a field that has to be there.
    fn read<T>(&self, name: &str, read: impl Fn(&str) -> Option<T>) -> Result<T, Refusal> {
        self.get(name).and_then(read).ok_or_else(|| Refusal::Wrong {
            field: name.to_owned(),
            reason: "unknown",
        })
    }

    fn number(&self, name: &str) -> Result<u64, Refusal> {
        self.read(name, |number| number.parse().ok())
    }

    fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Whether a box is on. None: the form does not show it.
    fn shown(&self, name: &str) -> Option<bool> {
        self.has(name)
            .then(|| self.all(name).any(|value| value == "on"))
    }
}

/// As the names of the fields and of the texts have them, in the order of CSS.
pub(super) const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

/// In the order of `SIDES`.
pub(super) fn margins(its: &Margins) -> [u32; 4] {
    [its.top, its.right, its.bottom, its.left]
}

/// None: the form does not show them. An empty field is 0.
fn read_margins(form: &Form) -> Result<Option<Margins>, Refusal> {
    let mut sides = [0; 4];
    for (name, side) in SIDES.iter().zip(&mut sides) {
        let field = format!("margin.{name}");
        let Some(typed) = form.get(&field) else {
            return Ok(None);
        };
        let typed = typed.trim();
        if !typed.is_empty() {
            let wrong = |_| Refusal::Wrong {
                field,
                reason: "millimetres",
            };
            *side = typed.parse().map_err(wrong)?;
        }
    }
    let [top, right, bottom, left] = sides;
    Ok(Some(Margins {
        top,
        right,
        bottom,
        left,
    }))
}

/// What a form wants to change. `Edit::apply` checks the rest. `today` is the day of the board; none
/// if its clock is not set.
pub fn read(form: &Form, state: &State, today: Option<Date>) -> Result<Edit, Refusal> {
    let text = |name| form.read(name, |text| Some(text.to_owned()));
    let minutes = |name: &str, least| {
        let number = form.get(name).and_then(|number| number.trim().parse().ok());
        number
            .filter(|&number| number >= least)
            .ok_or_else(|| Refusal::Wrong {
                field: name.to_owned(),
                reason: "out_of_range",
            })
    };
    let panel = &state.setup.panel;
    let lang = state.setup.settings.language();
    let change = match form.get("change").unwrap_or_default() {
        "language" => Change::Language {
            lang: text("lang")?,
            imperial: form.get("units").map(|units| units == "imperial"),
            twelve_hours: form.get("clock").map(|clock| clock == "12"),
        },
        "zone" => Change::Zone(text("time_zone")?),
        "place" => {
            let (place, region) = form.read("place", found)?;
            Change::Place { place, region }
        }
        "panel" => Change::Panel {
            rotation: form.read("rotation", |turn| from_json(&turn.parse::<i64>().ok()?))?,
            fast: panel.fast.and_then(|_| form.shown("fast")),
            light: form.shown("light").filter(|_| panel.light),
            margins: match panel.most_margin {
                0 => None,
                _ => read_margins(form)?,
            },
        },
        "buttons" => Change::Buttons {
            roles: roles(form)?,
            labels: form.has("labels"),
        },
        "schedule" => {
            let form = form.pressed(state);
            let order: Vec<_> = form.all("order").map(str::to_owned).collect();
            let mut when = BTreeMap::new();
            for id in &order {
                let hours = hours(&form, &format!(".{id}"), lang)?;
                when.extend(hours.map(|hours| (id.clone(), hours)));
            }
            let turns = form.read("turns", |turns| match turns {
                "0" => Some(false),
                "1" => Some(true),
                _ => None,
            })?;
            Change::Schedule {
                order,
                when,
                change_every_minutes: match turns {
                    true => minutes("change_every_minutes", 1)?,
                    false => 0,
                },
                by_hand_minutes: minutes("by_hand_minutes", 0)?,
            }
        }
        "now" => now(form, today)?,
        "screen" => {
            let plugin = text("plugin")?;
            Change::Screen {
                id: form.get("id").map(str::to_owned),
                name: form.get("name").map(str::to_owned),
                view: form.get("view").map(str::to_owned),
                out: form.get("when").map(|when| when == "off"),
                when: hours(form, "", lang)?,
                theme: form.get("theme").map(str::to_owned),
                place: own_place(form)?,
                imperial: own_units(form)?,
                settings: settings(form, &plugin, state),
                secrets: secrets(form, &plugin, state)?,
                plugin,
            }
        }
        "trust" => {
            let (id, site) = (text("id")?, text("site")?);
            let fingerprint = form.read("fingerprint", |text| text.parse().ok())?;
            let (screen, _) = state.setup.screen(&id).ok_or(Refusal::Changed)?;
            // Only what the panel has met itself. Who presses twice has agreed already.
            let met = state.stranger(&id);
            let is_met =
                met.is_some_and(|its| its.site.name() == site && its.fingerprint == fingerprint);
            if !is_met && screen.trusted.get(&site) != Some(&fingerprint) {
                return Err(Refusal::Wrong {
                    field: "fingerprint".to_owned(),
                    reason: "other_certificate",
                });
            }
            Change::Trust {
                id,
                site,
                fingerprint,
            }
        }
        "remove" => Change::Remove { id: text("id")? },
        "start" => Change::Start,
        "calendar-name" => Change::RenameCalendar {
            name: text("name")?,
            to: text("to")?,
        },
        "calendar-remove" => Change::RemoveCalendar {
            name: text("name")?,
        },
        _ => return form.read("change", |_| None),
    };
    // Without a right number nobody knows what the form has shown, so it counts as an old one.
    let seen = form.get("seen").and_then(|seen| seen.parse().ok());
    Ok(Edit {
        seen: seen.unwrap_or_default(),
        change,
    })
}

/// What somebody has typed into this plugin. None: the form has no fields for it.
pub fn read_entry(form: &Form, manifest: &Manifest) -> Result<Option<Entry>, Refusal> {
    if !form.0.iter().any(|(name, _)| name.starts_with("input.")) {
        return Ok(None);
    }
    let input = manifest.inputs.first().ok_or_else(|| Refusal::Wrong {
        field: "input".to_owned(),
        reason: "unknown",
    })?;
    let entry = match input.kind {
        InputKind::Text => message(form),
        InputKind::List => list(form),
    };
    entry.map(Some)
}

/// What somebody has typed into the plugin of this form, and its manifest.
pub(in crate::web) fn typed<'a>(
    form: &Form,
    state: &'a State,
) -> Result<Option<(&'a Manifest, Entry)>, Refusal> {
    let plugin = form.get("plugin");
    let plugin = plugin.filter(|_| form.get("change") == Some("screen"));
    let Some(manifest) = plugin.and_then(|plugin| state.setup.plugins.get(plugin)) else {
        return Ok(None);
    };
    let entry = read_entry(form, manifest)?;
    Ok(entry.map(|entry| (&**manifest, entry)))
}

fn message(form: &Form) -> Result<Entry, Refusal> {
    let time = || form.read("input.seen", |time| time.parse().ok());
    if form.has("input.erase") {
        return Ok(Entry::Clear { seen: time()? });
    }
    let has_seen = form.get("input.seen").is_some_and(|time| !time.is_empty());
    Ok(Entry::Text {
        text: form.read("input.text", |text| Some(text.to_owned()))?,
        seen: has_seen.then(time).transpose()?,
    })
}

fn list(form: &Form) -> Result<Entry, Refusal> {
    let ids = |name: &str| -> Result<Vec<u64>, Refusal> {
        let ids = form.all(name).map(|id| id.parse());
        ids.collect::<Result<_, _>>().map_err(|_| Refusal::Wrong {
            field: name.to_owned(),
            reason: "unknown",
        })
    };
    let done = ids("input.done")?;
    let lines = ids("input.line")?.into_iter().map(|id| {
        let text = form.get(&format!("input.text.{id}"));
        Ok(SentLine {
            id,
            text: text.map(str::to_owned),
            done: done.contains(&id),
            seen: form.read(&format!("input.seen.{id}"), seen)?,
        })
    });
    let lines = lines.collect::<Result<_, Refusal>>()?;
    let button = if form.has("input.up") {
        Some(LineButton::Up(form.number("input.up")?))
    } else if form.has("input.down") {
        Some(LineButton::Down(form.number("input.down")?))
    } else if form.has("input.delete") {
        Some(LineButton::Delete(form.number("input.delete")?))
    } else {
        None
    };
    Ok(Entry::List {
        lines,
        new: form.all("input.new").map(str::to_owned).collect(),
        button,
    })
}

/// Reads `mark/done/place`.
fn seen(text: &str) -> Option<Seen> {
    let mut parts = text.split('/');
    let seen = Seen {
        mark: parts.next()?.parse().ok()?,
        done: match parts.next()? {
            "0" => false,
            "1" => true,
            _ => return None,
        },
        place: parts.next()?.parse().ok()?,
    };
    parts.next().is_none().then_some(seen)
}

fn from_json<T: DeserializeOwned>(value: &(impl Clone + Into<Value>)) -> Option<T> {
    serde_json::from_value(value.clone().into()).ok()
}

/// `end` follows the names of the fields, like `.weather`. `lang` is that of the page. None: they stay.
fn hours(form: &Form, end: &str, lang: &str) -> Result<Option<Option<Hours>>, Refusal> {
    let name = |field: &str| format!("{field}{end}");
    let when = name("when");
    if !form.has(&when) {
        return Ok(None);
    }
    let chosen = form.read(&when, |when| match when {
        "always" => Some(Some(false)),
        "chosen" => Some(Some(true)),
        "off" => Some(None),
        _ => None,
    })?;
    match chosen {
        None => Ok(None),
        Some(false) => Ok(Some(None)),
        Some(true) => {
            let days = name("day");
            let days = form.all(&days).filter_map(|day| from_json(&day)).collect();
            let time = |field: &str| {
                let field = name(field);
                let time = form.get(&field).and_then(|text| time_of(text, lang));
                time.ok_or(Refusal::Wrong {
                    field,
                    reason: "no_time",
                })
            };
            let (from, to) = (time("from")?, time("to")?);
            Ok(Some(Some(Hours { days, from, to })))
        }
    }
}

/// As people type it: 6, 06, 630, 0630, 6:30, 6.30, 6,30 or 6 30, also as 6:30 PM, 6.30pm, 6p or with
/// the words of the page. Without such a word it has 24 hours, and 24:00 is midnight. `minutes` in
/// form.js reads the same.
fn time_of(text: &str, lang: &str) -> Option<Time> {
    let is_digit = |letter: char| letter.is_ascii_digit();
    let (first, last) = (text.find(is_digit)?, text.rfind(is_digit)?);
    let (number, after) = text[first..].split_at(last + 1 - first);
    let (hour, minute) = match number.split_once([':', '：', '.', ',', ' ']) {
        Some(parts) => parts,
        None if number.len() > 2 => number.split_at_checked(number.len() - 2)?,
        None => (number, "00"),
    };
    let is_number = |digits: &str| digits.chars().all(is_digit);
    if hour.len() > 2 || minute.len() != 2 || !is_number(hour) || !is_number(minute) {
        return None;
    }
    let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);

    let plain = |text: &str| {
        let letters = text.to_lowercase();
        let letters = letters.chars();
        let letters = letters.filter(|letter| !letter.is_whitespace() && *letter != '.');
        letters.collect::<String>()
    };
    let none = ["hour", "period"].map(|name| (name.to_owned(), "".into()));
    let none = Map::from_iter(none);
    let own = |key: &str| plain(&super::text(key, &none, lang).unwrap_or_default());
    // Chinese has a sign for the hour.
    let word = plain(&[&text[..first], after].concat()).replace(&own("hour_12"), "");
    let noon = match &*word {
        "" if (hour, minute) == (24, 0) => return Some(Time::midnight()),
        "" => return Time::new(hour, minute, 0, 0).ok(),
        "a" | "am" => 0,
        "p" | "pm" => 12,
        _ if word == own("periods.am") => 0,
        _ if word == own("periods.pm") => 12,
        _ => return None,
    };
    let is_there = (1..=12).contains(&hour);
    is_there.then(|| Time::new(hour % 12 + noon, minute, 0, 0).ok())?
}

/// None: the form does not show it.
fn own_place(form: &Form) -> Result<Option<Option<Place>>, Refusal> {
    let is_own = |place: &str| match place {
        "panel" => Some(false),
        "own" => Some(true),
        _ => None,
    };
    if !form.has("place") {
        return Ok(None);
    }
    let town = form.get("town").filter(|town| !town.is_empty());
    if !form.read("place", is_own)? || town.is_none() {
        return Ok(Some(None));
    }
    let (place, _) = form.read("town", found)?;
    Ok(Some(Some(place)))
}

/// None: the form does not show them.
fn own_units(form: &Form) -> Result<Option<Option<bool>>, Refusal> {
    let read = |units: &str| match units {
        "home" => Some(None),
        "metric" => Some(Some(false)),
        "imperial" => Some(Some(true)),
        _ => None,
    };
    let units = form.has("units").then(|| form.read("units", read));
    units.transpose()
}

/// Reads what `place` writes: the place, and the country that it is in.
pub(super) fn found(json: &str) -> Option<(Place, Option<String>)> {
    serde_json::from_str(json).ok()
}

fn now(form: &Form, today: Option<Date>) -> Result<Change, Refusal> {
    let button = NOW.into_iter().find(|button| form.has(button));
    let button = button.unwrap_or(NOW[0]);
    let id = form.read(button, |id| Some(id.to_owned()))?;
    Ok(match button {
        "rest" => Change::Rest {
            id,
            day: Some(today.ok_or(Refusal::Wrong {
                field: button.to_owned(),
                reason: "no_clock",
            })?),
        },
        "wake" => Change::Rest { id, day: None },
        _ => Change::Out {
            id,
            out: button == "out",
        },
    })
}

/// Of a setting that this panel can use, a missing box is off. Another missing one stays as it is.
fn settings(form: &Form, plugin: &str, state: &State) -> Map {
    let Some(manifest) = state.setup.plugins.get(plugin) else {
        return Map::new();
    };
    let settings = offered(manifest, &state.setup.panel).filter_map(|setting| {
        let name = format!("settings.{}", setting.key);
        let value = form.get(&name);
        let value = match setting.kind {
            SettingKind::Bool => value.is_some().into(),
            SettingKind::Text | SettingKind::Date | SettingKind::Choice => value?.into(),
            SettingKind::Address => address(value?).into(),
            SettingKind::Secret => return None, // see `secrets`
            SettingKind::Calendar => {
                value?;
                let names = form.all(&name).filter(|name| !name.is_empty());
                calendars(names.collect(), &state.setup.settings).into()
            }
        };
        Some((setting.key.clone(), value))
    });
    settings.collect()
}

/// What a setting becomes with this address, which people type without its beginning.
pub(in crate::web) fn address(typed: &str) -> String {
    match typed.trim() {
        "" => String::new(),
        typed => whole(typed).unwrap_or_else(|| typed.to_owned()),
    }
}

/// The secrets that somebody has typed or taken away.
fn secrets(
    form: &Form,
    plugin: &str,
    state: &State,
) -> Result<BTreeMap<String, Option<Secret>>, Refusal> {
    let Some(manifest) = state.setup.plugins.get(plugin) else {
        return Ok(BTreeMap::new());
    };
    let mut secrets = BTreeMap::new();
    for Setting { key, .. } in manifest.secrets() {
        let field = format!("{SECRET}{key}");
        let typed = form.get(&field).map(str::trim).unwrap_or_default();
        if !typed.is_empty() {
            let secret = Secret::new(typed).map_err(|_| Refusal::Wrong {
                field,
                reason: "no_secret",
            })?;
            secrets.insert(key.clone(), Some(secret));
        } else if form.has(&format!("forget.{key}")) {
            secrets.insert(key.clone(), None);
        }
    }
    Ok(secrets)
}

/// What a setting becomes with these names: all calendars are none, so that later ones are shown,
/// too. Names that are all gone stay, and with them nothing is shown.
pub(in crate::web) fn calendars(mut names: Vec<&str>, settings: &Settings) -> Vec<String> {
    let is_there = |name: &&str| settings.calendar(name).is_some();
    if names.iter().any(is_there) {
        names.retain(is_there);
        if names.len() == settings.calendars.len() {
            names.clear();
        }
    }
    names.into_iter().map(str::to_owned).collect()
}

fn roles(form: &Form) -> Result<BTreeMap<String, Role>, Refusal> {
    let mut roles = BTreeMap::new();
    for (name, value) in &form.0 {
        if let Some(button) = name.strip_prefix("buttons.")
            && value != "offer"
        {
            let role = form.read(name, |value| match value.split_once('.') {
                Some(("screen", id)) => Some(Role::Screen(id.to_owned())),
                Some(("action", number)) => number.parse().ok().map(Role::Action),
                _ => from_json(&value),
            })?;
            roles.insert(button.to_owned(), role);
        }
    }
    Ok(roles)
}

/// How a form writes the role of a button.
pub fn role(role: Option<&Role>) -> String {
    match role {
        None => "offer".to_owned(),
        Some(Role::Refresh) => "refresh".to_owned(),
        Some(Role::Nothing) => "nothing".to_owned(),
        Some(Role::Action(number)) => format!("action.{number}"),
        Some(Role::Screen(id)) => format!("screen.{id}"),
    }
}

/// How a form writes a place that was found.
pub fn place(found: &Found) -> String {
    json!([found.place, found.region]).to_string()
}

/// The hidden fields of a form on the page at `path`.
pub(super) fn hidden(change: &Change, settings: &Settings, path: &str) -> Vec<(String, String)> {
    let print;
    let own: &[(&str, &String)] = match change {
        Change::Screen {
            id: Some(id),
            plugin,
            ..
        } => &[("id", id), ("plugin", plugin)],
        Change::Screen { plugin, .. } => &[("plugin", plugin)],
        Change::Trust {
            id,
            site,
            fingerprint,
        } => {
            print = fingerprint.to_string();
            &[("id", id), ("site", site), ("fingerprint", &print)]
        }
        Change::Remove { id } => &[("id", id)],
        Change::RenameCalendar { name, .. } | Change::RemoveCalendar { name } => &[("name", name)],
        _ => &[],
    };
    let kind = match change {
        Change::Language { .. } => "language",
        Change::Zone(_) => "zone",
        Change::Place { .. } => "place",
        Change::Panel { .. } => "panel",
        Change::Buttons { .. } => "buttons",
        Change::Schedule { .. } => "schedule",
        Change::Rest { .. } | Change::Out { .. } => "now",
        Change::Screen { .. } => "screen",
        Change::Trust { .. } => "trust",
        Change::Remove { .. } => "remove",
        Change::Start => "start",
        Change::Calendar { .. } => "calendar",
        Change::Account { .. } => "account", // it has a form of its own
        Change::RenameCalendar { .. } => "calendar-name",
        Change::RemoveCalendar { .. } => "calendar-remove",
        Change::Uninstall { .. } => "uninstall", // no form of `/change` has it
    };
    let mut fields = vec![
        ("change".to_owned(), kind.to_owned()),
        ("seen".to_owned(), change.seen(settings).to_string()),
    ];
    if path.starts_with("setup") {
        fields.push(("setup".to_owned(), String::new()));
    }
    let own = own
        .iter()
        .map(|&(name, value)| (name.to_owned(), value.clone()));
    fields.extend(own);
    fields
}

/// The settings that a form would make, whatever it has seen.
pub(super) fn apply(form: &Form, state: &State, today: Option<Date>) -> Result<Settings, Refusal> {
    let change = read(form, state, today)?.change;
    let seen = change.seen(&state.setup.settings);
    made(Edit { change, seen }, state)
}

/// The settings that a change would make.
pub(in crate::web) fn made(edit: Edit, state: &State) -> Result<Settings, Refusal> {
    let langs: Vec<_> = LOCALES.iter().map(|(lang, _)| *lang).collect();
    edit.apply(&state.setup, &langs, &themes::names())
}

/// For a preview: the settings that a form would make, and the screen that shows them best: that of
/// the form, the one that its field `show` names, the one on the panel, or the first.
pub(in crate::web) fn propose(
    form: &Form,
    state: &State,
    today: Option<Date>,
    on_panel: Option<String>,
) -> Result<(Settings, Option<String>), Refusal> {
    let mut form = form.clone();
    form.drop_secrets(); // half a key would be tried on its site with every letter
    let form = &form;
    let settings = apply(form, state, today)?;
    let mut ids = settings.screens.iter().map(|screen| &screen.id);
    let old = &state.setup.settings.screens;
    let is_new = |id: &str| old.iter().all(|screen| screen.id != id);
    let is_screen = form.get("change") == Some("screen");
    let screen = match form.get("id").filter(|_| is_screen) {
        Some(id) => Some(id.to_owned()),
        None if is_screen => ids.find(|id| is_new(id)).cloned(),
        None => {
            let named = form.get("show").map(str::to_owned);
            let mut wanted = [named, on_panel].into_iter().flatten();
            let wanted = wanted.find(|id| ids.clone().any(|known| known == id));
            wanted.or_else(|| ids.next().cloned())
        }
    };
    Ok((settings, screen))
}

/// The degrees that a form writes for a turn.
pub fn degrees(turn: Turn) -> String {
    json!(turn).to_string()
}
