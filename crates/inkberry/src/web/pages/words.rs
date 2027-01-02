//! Settings in words, as they stand in rows and beside another version of them.

use std::collections::BTreeMap;
use std::iter;

use inkberry_core::Map;
use inkberry_core::app::{Feed, Setup, feeds, missing};
use inkberry_core::change::{Change, Refusal, offered};
use inkberry_core::manifest::SettingKind;
use inkberry_core::settings::{Hours, Margins, Role, Screen, Settings, Turn, Weekday, look};
use jiff::Timestamp;
use jiff::civil::time;
use minijinja::{Value, context};
use serde_json::json;

use super::day::days;
use super::form::{self, Form};
use super::{Visit, calendars, languages, others, text, time_of_day};
use crate::fetch::escape_all;
use crate::languages::formats;
use crate::plugins::{LONGEST_ABOUT, Plugin, cut, find_text, own_text, title};
use crate::problems::{self, Kind, Problem, Remedy, Topic, host, remedy, touches};
use crate::run::screen_title;
use crate::themes;
use crate::web::site::State;

/// The fields that no page shows, so that only the line at the top can say what is wrong.
const HIDDEN: [&str; 12] = [
    "change",
    "id",
    "order",
    "plugin",
    "region",
    "time_zone",
    "town",
    "rest",
    "wake",
    "out",
    "back",
    "fingerprint",
];
pub(super) const WEEK: [Weekday; 7] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
    Weekday::Sun,
];

/// A problem in the words of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub title: String,
    pub what: String,
    pub since: Option<String>,
    /// What the panel does until it is over.
    pub meanwhile: String,
    pub remedy: Option<Remedy>,
    /// In English, for the plugin's author.
    pub author: Option<String>,
}

/// The inks of the panel, for the sheets of the schedule.
const SHEETS: [(&str, &str); 6] = [
    ("today", "white"),
    ("weather", "blue"),
    ("calendar", "red"),
    ("tasks", "green"),
    ("photos", "slate"),
    ("note", "yellow"),
];

/// The colour of a plugin's sheet, always the same for the same id.
pub fn sheet(plugin: &str) -> &'static str {
    let own = SHEETS.iter().position(|(id, _)| *id == plugin);
    let sum: usize = plugin.bytes().map(usize::from).sum();
    SHEETS[own.unwrap_or(sum % SHEETS.len())].1
}

/// Pairs of what it is and how it is.
type Lines = Vec<(String, String)>;

impl Visit {
    /// A text of the pages without variables.
    pub(in crate::web) fn text(&self, key: &str) -> String {
        self.text_with(key, json!({}))
    }

    /// `vars` is an object.
    pub(in crate::web) fn text_with(&self, key: &str, vars: serde_json::Value) -> String {
        say(key, vars, &self.lang)
    }

    /// One after the other. Some languages have no space between them.
    pub(super) fn sentences(&self, first: &str, second: &str) -> String {
        [first, &self.text("space"), second].concat()
    }

    /// What is wrong and what to do about it, if the program runs without its panel.
    pub(super) fn no_panel(&self) -> Option<(String, String)> {
        let its = self.state.problems.iter().find(|its| its.lacks_panel())?;
        let words = problem(its, &self.state, &self.lang);
        Some((words.title, self.sentences(&words.what, &words.meanwhile)))
    }

    /// A name in the quotes of the language.
    pub fn quoted(&self, name: &str) -> String {
        self.text_with("quoted", json!({ "name": name }))
    }

    /// Words that are no sentence yet, with the point of the language.
    pub(super) fn sentence(&self, words: &str) -> String {
        self.text_with("sentence", json!({ "words": words }))
    }

    /// When a screen comes, or why it does not: "06:30–09:00, on weekdays".
    pub fn when(&self, screen: &Screen) -> String {
        let setup = &self.state.setup;
        let today = self.today();
        if screen.out || self.hidden_by(setup, &screen.id).is_some() {
            return self.text("hours.out");
        }
        if let Some(why) = self.lacks(screen) {
            return why;
        }
        match &screen.when {
            _ if today.is_some() && screen.rests_on == today => self.text("hours.rests"),
            None if setup.settings.change_every_minutes > 0 => self.text("hours.in_turn"),
            when => self.hours(when.as_ref()),
        }
    }

    /// What a screen waits for, so that it never comes: "No calendar connected".
    pub(in crate::web) fn lacks(&self, screen: &Screen) -> Option<String> {
        let setup = &self.state.setup;
        let manifest = setup.plugins.get(&screen.plugin)?;
        let missing = missing(&setup.settings, screen, manifest);
        let key = match missing.any() {
            true => missing.key(),
            false if self.is_blank(screen, manifest) => "blank",
            false => return None,
        };
        Some(self.text(&format!("shelf.{key}")))
    }

    /// "06:30–09:00, on weekdays". None: always.
    pub fn hours(&self, when: Option<&Hours>) -> String {
        let Some(hours) = when else {
            return self.text("hours.always");
        };
        let time = match hours.from == hours.to {
            true => self.text("hours.all_day"),
            false => self.span(hours),
        };
        let vars = json!({ "hours": time, "days": self.days(hours) });
        self.text_with("hours.both", vars)
    }

    /// "06:30–09:00".
    pub(super) fn span(&self, hours: &Hours) -> String {
        let [from, to] = [hours.from, hours.to].map(|time| self.time_of_day(time));
        let vars = json!({ "from": from, "to": to });
        self.text_with("hours.span", vars)
    }

    fn days(&self, hours: &Hours) -> String {
        let days: Vec<_> = days(hours).collect();
        if days == WEEK {
            return self.text("hours.every_day");
        }
        if days == WEEK[..5] {
            return self.text("hours.weekdays");
        }
        let names = WEEK.iter().zip(1..).filter(|(day, _)| days.contains(day));
        let names =
            names.map(|(_, number)| own_text(&format!("weekdays_short.{number}"), &self.lang));
        self.list(names)
    }

    /// The items side by side.
    pub(super) fn list(&self, items: impl IntoIterator<Item = impl Into<String>>) -> String {
        let items: Vec<_> = items.into_iter().map(Into::into).collect();
        self.formats().list(&items)
    }

    /// A length of time. `none` is the key of the text for 0.
    pub(super) fn minutes(&self, minutes: u32, none: &str) -> String {
        match minutes {
            0 => self.text(none),
            _ => minutes_in_words(minutes, &self.lang),
        }
    }

    pub(in crate::web) fn theme(&self, name: &str) -> String {
        self.text(&format!("looks.{name}"))
    }

    /// "°C and km/h".
    pub(super) fn units(&self, imperial: bool) -> String {
        self.text(match imperial {
            true => "units.imperial",
            false => "units.metric",
        })
    }

    /// "24 hours".
    pub(super) fn clock(&self, twelve_hours: bool) -> String {
        self.text(match twelve_hours {
            true => "clock.12",
            false => "clock.24",
        })
    }

    /// How the panel hangs: "Tall, turned to the right".
    pub(super) fn turn(&self, turn: Turn) -> String {
        let panel = &self.state.setup.panel;
        let now = self.state.setup.settings.rotation;
        let (width, height) = panel.whole();
        let (width, height) = now.size(width, height);
        let (width, height) = turn.size(width, height);
        let shape = if width < height { "tall" } else { "wide" };
        let shape = self.text(&format!("turns.{shape}"));
        let key = format!("turns.{}", form::degrees(turn));
        self.text_with(&key, json!({ "shape": shape }))
    }

    /// "Top 3 mm, Right 10 mm".
    fn margins(&self, margins: &Margins) -> String {
        let sides = form::SIDES.iter().zip(form::margins(margins));
        let sides = sides.filter(|(_, margin)| *margin > 0);
        let sides: Vec<_> = sides
            .map(|(side, margin)| {
                let side = self.text(&format!("sides.{side}"));
                format!("{side} {margin} {}", self.text("sides.mm"))
            })
            .collect();
        match sides.is_empty() {
            true => format!("0 {}", self.text("sides.mm")),
            false => self.list(sides),
        }
    }

    /// The title of a screen, or its id if it has gone.
    pub(in crate::web) fn title(&self, id: &str) -> String {
        title_of(&self.state, id)
    }

    /// What is wrong with what is in use: with plugins, and with the panel itself. For the macro
    /// `trouble`; `screens` has the ids of those concerned. A folder that no screen uses is not here.
    pub fn problems(&self) -> (Vec<Value>, Vec<Value>) {
        let setup = &self.state.setup;
        let (mut plugins, mut panel) = (Vec::new(), Vec::new());
        for problem in &self.state.problems {
            let screens = touches(problem, setup);
            let from = screens.first().map(|id| &**id);
            let words = self.trouble(problem, from);
            let trouble = context! { screens => &screens, ..words };
            match problem.topic {
                Topic::Screen(_) | Topic::Data(_) | Topic::Calendar(_) | Topic::Plugin(_) => {
                    if !screens.is_empty() {
                        plugins.push(trouble);
                    }
                }
                _ => panel.push(trouble),
            }
        }
        (plugins, panel)
    }

    /// Everything that has a mark, by its id: `screens` of the list, and `folders` of plugins that
    /// were refused or that the makers advise against. For the macros `mark` and `whys`.
    pub(super) fn marks(&self) -> Value {
        let problems = &self.state.problems;
        let mut number = 0;
        let mut mark = |name: String, troubles: Vec<Value>| {
            (!troubles.is_empty()).then(|| {
                number += 1;
                context! { number, name, troubles }
            })
        };
        let mut screens = BTreeMap::new();
        for screen in &self.state.setup.settings.screens {
            let its = |problem: &&Problem| touches(problem, &self.state.setup).contains(&screen.id);
            let its = problems.iter().filter(its);
            let troubles = its.map(|problem| self.trouble(problem, Some(&screen.id)));
            let mark = mark(self.title(&screen.id), troubles.collect());
            screens.extend(mark.map(|mark| (screen.id.clone(), mark)));
        }
        let mut folders = BTreeMap::new();
        let refused = self.state.refused.iter().map(|refused| &refused.id);
        for id in refused.chain(self.state.news.withdrawn.keys()) {
            let its = Topic::Plugin(id.clone());
            let its = problems.iter().filter(|problem| problem.topic == its);
            let troubles = its.map(|problem| self.trouble(problem, None)).collect();
            let mark = mark(others::name(self, id), troubles);
            folders.extend(mark.map(|mark| (id.clone(), mark)));
        }
        context! { screens, folders }
    }

    /// One problem for the macro `trouble`. `from`: the screen from which one looks at it, for the
    /// way back from a calendar.
    fn trouble(&self, its: &Problem, from: Option<&str>) -> Value {
        let words = problem(its, &self.state, &self.lang);
        let page = |id: &str| format!("/plugins/{}", escape_all(id));
        let act = words.remedy.as_ref().and_then(|remedy| {
            let label = |key: &str| self.text(&format!("problems.act.{key}"));
            let link = |address: String, key| context! { address, label => label(key) };
            let form = |address: &str, name: &str, value: &str, key| {
                context! { address, name, value, label => label(key) }
            };
            Some(match remedy {
                Remedy::Show(id) => form("/input", "show", id, "show"),
                Remedy::Settings(id) => link(page(id), "settings"),
                Remedy::Calendar(name) => link(calendars::address(from?, name), "calendar"),
                Remedy::Origin(id) => {
                    let label = self.text("others.manage_only");
                    context! { address => others::address(id), label }
                }
                Remedy::CheckAgain => form("/problems/again", "do", "again", "check"),
                Remedy::ReadAgain => form("/plugins/again", "do", "again", "check"),
                Remedy::DrawAgain => form("/input", "do", "refresh", "draw"),
                // site.js gives it the time of the phone.
                Remedy::TakeTime => {
                    let form = form("/clock?page", "now", "", "time");
                    context! { needs_script => true, ..form }
                }
            })
        });
        context! {
            title => words.title,
            what => words.what,
            since => words.since,
            meanwhile => words.meanwhile,
            author => words.author,
            fold => match its.topic {
                Topic::Panel => self.text("problems.report"),
                _ => self.text("problems.author"),
            },
            act,
        }
    }

    /// What is wrong with a field.
    pub(in crate::web) fn wrong(&self, field: &str, reason: &str) -> String {
        if field.starts_with("input.") {
            return self.wrong_input(field, reason);
        }
        let (key, vars) = match (reason, field) {
            ("too_long", "to") => (reason, json!({ "count": 40 })),
            ("no_name" | "taken" | "no_user" | "no_password" | "moved", _)
            | ("too_many", "name")
            | ("none", "calendar") => {
                return self.text(&format!("calendars.wrong.{reason}"));
            }
            ("too_long", "name") => (reason, json!({ "count": 40 })),
            ("no_secret", _) => (reason, json!({ "count": 2000 })),
            ("too_long", _) => (reason, json!({ "count": 1000 })),
            ("out_of_range", "change_every_minutes") => {
                let least = self.state.setup.panel.min_interval.as_secs().div_ceil(60);
                ("minutes", json!({ "from": least.max(1), "to": 720 }))
            }
            ("millimetres", _) => (
                reason,
                json!({ "most": self.state.setup.panel.most_margin }),
            ),
            ("out_of_range", "by_hand_minutes") => ("minutes", json!({ "from": 0, "to": 1440 })),
            ("no_time", _) => (reason, json!({ "example": self.time_example() })),
            _ => (reason, json!({})),
        };
        self.text_with(&format!("wrong.{key}"), vars)
    }

    /// How a time can be typed.
    pub(super) fn time_example(&self) -> String {
        self.time_of_day(time(6, 30, 0, 0))
    }

    fn yes(&self, is: bool) -> String {
        self.text(if is { "yes" } else { "no" })
    }

    /// The thing that a form changes, as it is in `settings`.
    fn lines(&self, change: &Change, settings: &Settings) -> Lines {
        let line = |key: &str, value: String| (self.text(&format!("things.{key}")), value);
        match change {
            Change::Language {
                imperial,
                twelve_hours,
                ..
            } => {
                let mut langs = languages().into_iter();
                let lang = langs.find(|(lang, _)| *lang == settings.language());
                let units = imperial.map(|_| line("units", self.units(settings.imperial)));
                let clock = twelve_hours.map(|_| line("clock", self.clock(settings.twelve_hours)));
                let lang = lang.map(|(_, name)| line("language", name));
                lang.into_iter().chain(units).chain(clock).collect()
            }
            Change::Zone(_) => {
                vec![line("zone", settings.time_zone.clone().unwrap_or_default())]
            }
            Change::Place { .. } => {
                let place = settings.place.as_ref().map(|place| place.name.clone());
                vec![line(
                    "place",
                    place.unwrap_or_else(|| self.text("settings.place.none")),
                )]
            }
            Change::Panel {
                fast,
                light,
                margins,
                ..
            } => {
                let margins = margins.map(|_| line("margins", self.margins(&settings.margins)));
                let fast = fast.map(|_| line("fast", self.yes(settings.fast)));
                let light = light.map(|_| line("light", self.yes(settings.light)));
                let turn = line("turn", self.turn(settings.rotation));
                let more = margins.into_iter().chain(fast).chain(light);
                iter::once(turn).chain(more).collect()
            }
            Change::Buttons { .. } => {
                let buttons = self.state.setup.panel.buttons.iter().skip(1);
                let roles = buttons.map(|button| {
                    let name = self.text_with("things.button", json!({ "name": button }));
                    (name, self.role(settings, button))
                });
                let labels = line("labels", self.yes(settings.labels));
                roles.chain([labels]).collect()
            }
            Change::Schedule { when, .. } => {
                let ids = settings.screens.iter().map(|screen| &screen.id);
                let titles: Vec<_> = ids.map(|id| self.title(id)).collect();
                let screens = settings.screens.iter();
                let screens = screens.filter(|screen| when.contains_key(&screen.id));
                let hours = screens.map(|its| (self.title(&its.id), self.hours(its.when.as_ref())));
                let lines = [
                    line("order", self.list(titles)),
                    line(
                        "turns",
                        self.minutes(settings.change_every_minutes, "hours.off"),
                    ),
                    line(
                        "by_hand",
                        self.minutes(settings.by_hand_minutes, "hours.until_choice"),
                    ),
                ];
                lines.into_iter().chain(hours).collect()
            }
            Change::Screen { id: Some(id), .. } | Change::Remove { id } => {
                self.screen_lines(settings, id)
            }
            Change::RenameCalendar { name, to } => {
                let mut names = [name, to].into_iter();
                let name = names.find(|name| settings.calendar(name).is_some());
                let name = name.cloned().unwrap_or_else(|| self.text("removed"));
                vec![line("name", name)]
            }
            Change::Screen { id: None, .. }
            | Change::Calendar { .. }
            | Change::Account { .. }
            | Change::RemoveCalendar { .. }
            | Change::Rest { .. }
            | Change::Out { .. }
            | Change::Trust { .. }
            | Change::Start
            | Change::Uninstall { .. } => Vec::new(),
        }
    }

    fn screen_lines(&self, settings: &Settings, id: &str) -> Lines {
        let screen = settings.screens.iter().find(|screen| screen.id == id);
        let Some(screen) = screen else {
            return vec![(self.text("things.screen"), self.text("removed"))];
        };
        let when = match screen.out {
            true => self.text("hours.out"),
            false => self.hours(screen.when.as_ref()),
        };
        let mut lines = vec![(self.text("things.when"), when)];
        let place = screen.place.as_ref().map(|place| place.name.clone());
        let units = screen.imperial.map(|imperial| self.units(imperial));
        for (key, value) in [
            ("name", screen.name.clone()),
            ("place", place),
            ("units", units),
        ] {
            lines.extend(value.map(|value| (self.text(&format!("things.{key}")), value)));
        }
        let Some(plugin) = self.state.plugins.get(&screen.plugin) else {
            return lines;
        };
        let look = look(screen, &plugin.manifest, &themes::names());
        lines.push((self.text("things.look"), self.theme(look)));
        let views = &plugin.manifest.views;
        if let [first, _, ..] = &views[..] {
            let chosen = screen.view.as_ref().filter(|view| views.contains(view));
            let view = self.view(plugin, chosen.unwrap_or(first));
            lines.push((self.text("things.view"), view));
        }
        let values = plugin.manifest.settings_with(&screen.settings);
        let offered = offered(&plugin.manifest, &self.state.setup.panel);
        for setting in offered.filter(|its| its.kind != SettingKind::Secret) {
            let label = setting.label.as_ref().unwrap_or(&setting.key);
            let value = match &values[&setting.key] {
                serde_json::Value::Bool(is) => self.yes(*is),
                serde_json::Value::Array(names) if names.is_empty() => self.text("things.all"),
                serde_json::Value::Array(names) => {
                    let names = names.iter().filter_map(|name| name.as_str());
                    self.list(names)
                }
                value => {
                    let value = value.as_str().unwrap_or_default();
                    let is_option = setting.options.iter().any(|option| option == value);
                    let name = format!("t:{}.{value}", setting.key);
                    match is_option {
                        true => title(plugin, &name, &self.lang),
                        false => value.to_owned(),
                    }
                }
            };
            lines.push((title(plugin, label, &self.lang), value));
        }
        lines
    }

    /// What a view is called where one chooses which comes first.
    pub(in crate::web) fn view(&self, plugin: &Plugin, view: &str) -> String {
        let text = |key| find_text(&plugin.texts, &format!("{key}.{view}"), &self.lang);
        let text = text("first").or_else(|_| text("views"));
        cut(text.as_deref().unwrap_or(view), LONGEST_ABOUT)
    }

    /// What a button does by itself.
    pub(super) fn role(&self, settings: &Settings, button: &str) -> String {
        match settings.buttons.get(button) {
            None => self.text("roles.offer"),
            Some(Role::Refresh) => self.text("roles.refresh"),
            Some(Role::Nothing) => self.text("roles.nothing"),
            Some(Role::Action(number)) => {
                self.text_with("roles.action", json!({ "number": number }))
            }
            Some(Role::Screen(id)) => self.title(id),
        }
    }
}

/// `vars` is an object.
fn say(key: &str, vars: serde_json::Value, lang: &str) -> String {
    let vars = match vars {
        serde_json::Value::Object(vars) => vars,
        _ => Map::new(),
    };
    let text = text(key, &vars, lang);
    debug_assert!(text.is_some(), "missing text: {key}");
    text.unwrap_or_default()
}

/// The title of a screen, or its id if it or its plugin has gone.
fn title_of(state: &State, id: &str) -> String {
    let mut screens = state.setup.settings.screens.iter();
    let screen = screens.find(|screen| screen.id == id);
    let plugin = screen.and_then(|screen| state.plugins.get(&screen.plugin));
    match screen.zip(plugin) {
        Some((screen, plugin)) => screen_title(&state.setup, screen, plugin),
        None => id.to_owned(),
    }
}

fn minutes_in_words(minutes: u32, lang: &str) -> String {
    let (key, count) = match minutes.is_multiple_of(60) {
        true => ("hours.hours", minutes / 60),
        false => ("hours.minutes", minutes),
    };
    say(key, json!({ "count": count }), lang)
}

/// The words for any problem: its title is made of the plugin's name and the kind, the rest of kind
/// and topic. No plugin has words of its own.
pub fn problem(problem: &Problem, state: &State, lang: &str) -> Trouble {
    let setup = &state.setup;
    let formats = formats(lang, setup.settings.twelve_hours);
    let (topic, kind) = (&problem.topic, problem.cause.kind);
    let own = match topic {
        Topic::Panel => Some(match kind {
            Kind::NotFound => "no_panel",
            Kind::OtherPanel => "other_panel",
            Kind::Taken => "taken",
            _ => "panel",
        }),
        Topic::Clock => Some("clock"),
        Topic::PhoneClock => Some("phone_clock"),
        Topic::Network => Some("network"),
        Topic::Saving => Some("saving"),
        Topic::Settings => Some("settings"),
        Topic::States => Some("states"),
        Topic::Screen(_) | Topic::Data(_) | Topic::Calendar(_) | Topic::Plugin(_) => None,
    };
    let say = |key: &str, vars| say(&format!("problems.{key}"), vars, lang);
    let moment = |key: &str, time: Timestamp| {
        let time = setup.zone().to_datetime(time);
        let date = formats.long_date(time.date());
        let clock = time_of_day(time.time(), &setup.settings, lang);
        say(key, json!({ "date": date, "time": clock }))
    };
    let (title, what, meanwhile) = match own {
        Some(own) => {
            let part = |part: &str| say(&format!("{own}.{part}"), json!({}));
            (part("title"), part("what"), part("meanwhile"))
        }
        None => {
            let word = word(topic, kind);
            let host = host(problem, setup);
            let host = host.unwrap_or_else(|| say("source", json!({})));
            let setting = match problems::setting(problem, setup) {
                Some((plugin, key)) => setting_label(state, &plugin, &key, lang),
                None => self::say("things.place", json!({}), lang),
            };
            let title = match topic {
                Topic::Calendar(name) => say("title.calendar", json!({ "name": name })),
                _ => {
                    let names = names(problem, state, lang).into_iter();
                    let names =
                        names.map(|name| self::say("quoted", json!({ "name": name }), lang));
                    let names = formats.list(&names.collect::<Vec<_>>());
                    let names = json!({ "names": names });
                    match kind {
                        Kind::Withdrawn => self::say("others.withdrawn.title", names, lang),
                        _ => say(&format!("title.{word}"), names),
                    }
                }
            };
            let what = match kind {
                Kind::NotConfined => self::say("others.not_shut", json!({}), lang),
                Kind::Withdrawn => self::say("others.withdrawn.what", json!({}), lang),
                _ if let Some(keys) = problems::keys(problem, setup) => {
                    let labels = keys.keys.iter().map(|key| {
                        let label = setting_label(state, &keys.plugin, key, lang);
                        self::say("quoted", json!({ "name": label }), lang)
                    });
                    let labels = formats.list_with_and(&labels.collect::<Vec<_>>());
                    let key = if keys.are_missing {
                        "no_key"
                    } else {
                        "wrong_key"
                    };
                    say(
                        &format!("what.{key}"),
                        json!({ "host": host, "settings": labels }),
                    )
                }
                _ => {
                    let word = match (topic, kind) {
                        (Topic::Calendar(_), Kind::Stranger) => "unknown",
                        _ => word,
                    };
                    let vars = json!({ "host": host, "setting": setting });
                    say(&format!("what.{word}"), vars)
                }
            };
            let meanwhile = match (topic, kind, problem.kept) {
                (Topic::Screen(_), Kind::Setting, _) => say("meanwhile.misfit", json!({})),
                (Topic::Screen(_), ..) => {
                    let pause = minutes_in_words(SCREEN_PAUSE, lang);
                    say("meanwhile.screen", json!({ "pause": pause }))
                }
                (Topic::Data(_), _, Some(kept)) => moment("meanwhile.old_data", kept),
                (Topic::Data(_), Kind::Setting, None) => say("meanwhile.no_setting", json!({})),
                (Topic::Data(_), Kind::NotConfined, None) => say("meanwhile.refused", json!({})),
                (Topic::Data(Feed::Air(_)), ..) => say("meanwhile.no_air", json!({})),
                (Topic::Data(_), ..) => say("meanwhile.no_data", json!({})),
                (Topic::Calendar(name), ..) => {
                    let pause = minutes_in_words(calendar_minutes(setup), lang);
                    let key = match state.opened.contains_key(name) {
                        true => "meanwhile.calendar",
                        false => "meanwhile.no_events",
                    };
                    say(key, json!({ "pause": pause }))
                }
                (_, Kind::Withdrawn, _) => self::say("others.withdrawn.meanwhile", json!({}), lang),
                (_, Kind::NeedsScripts, _) => say("meanwhile.needs_scripts", json!({})),
                _ => say("meanwhile.refused", json!({})),
            };
            (title, what, meanwhile)
        }
    };
    Trouble {
        title,
        what,
        since: problem.since.map(|since| moment("since", since)),
        meanwhile,
        // Without its panel nothing can be shown.
        remedy: remedy(problem, setup)
            .filter(|remedy| !matches!(remedy, Remedy::Show(_)) || !state.lacks_panel()),
        author: author(problem, setup),
    }
}

/// How long the schedule passes over a screen that fails, in minutes.
const SCREEN_PAUSE: u32 = 30;

fn calendar_minutes(setup: &Setup) -> u32 {
    let screens = setup.settings.screens.iter();
    let screens = screens.filter_map(|screen| setup.screen(&screen.id));
    let mut feeds = screens.flat_map(|(screen, manifest)| feeds(&setup.settings, screen, manifest));
    let calendars = feeds.find(|(feed, _)| *feed == Feed::Calendars);
    calendars.map_or(60, |(_, minutes)| minutes)
}

/// The end of the keys of a kind.
fn word(topic: &Topic, kind: Kind) -> &'static str {
    match kind {
        Kind::Setting if matches!(topic, Topic::Screen(_)) => "misfit",
        Kind::TookTooLong if matches!(topic, Topic::Data(_)) => "slow_data",
        Kind::Stopped if matches!(topic, Topic::Data(_)) => "stopped_data",
        Kind::TookTooLong => "took_too_long",
        Kind::TooMuchMemory => "too_much_memory",
        Kind::Stopped => "stopped",
        Kind::Mistake => "mistake",
        Kind::Setting => "setting",
        Kind::Refused => "refused",
        Kind::NeedsScripts | Kind::NotConfined => "needs_scripts",
        Kind::Withdrawn => "withdrawn",
        Kind::Gone => "gone",
        Kind::Forbidden => "forbidden",
        Kind::Stranger => "stranger",
        Kind::Unreadable => "unreadable",
        Kind::NoAnswer => "no_answer",
        Kind::NotFound | Kind::OtherPanel | Kind::Taken | Kind::Plain => "plain",
    }
}

/// The titles of everything that it touches; for a folder that cannot be used the plugin's name.
fn names(problem: &Problem, state: &State, lang: &str) -> Vec<String> {
    if let Topic::Plugin(id) = &problem.topic {
        let refused = state.refused.iter().find(|refused| refused.id == *id);
        let refused = refused.map(|refused| refused.title(lang));
        let name = refused.or_else(|| Some(state.plugins.get(id)?.name(lang)));
        return vec![name.unwrap_or_else(|| id.clone())];
    }
    let screens = touches(problem, &state.setup).into_iter();
    screens.map(|id| title_of(state, &id)).collect()
}

fn setting_label(state: &State, plugin: &str, key: &str, lang: &str) -> String {
    let plugin = state.plugins.get(plugin);
    let label = plugin.and_then(|plugin| {
        let mut settings = plugin.manifest.settings.iter();
        let setting = settings.find(|setting| setting.key == key)?;
        Some(title(plugin, setting.label.as_ref()?, lang))
    });
    label.unwrap_or_else(|| key.to_owned())
}

/// The line for whoever wrote the plugin or reports a missing panel, if that could help. It names no folder of the board.
fn author(problem: &Problem, setup: &Setup) -> Option<String> {
    let id = match (&problem.topic, problem.cause.kind) {
        (_, Kind::NoAnswer | Kind::NeedsScripts | Kind::Plain) => return None,
        (_, Kind::NotConfined | Kind::Withdrawn) => return None,
        (Topic::Data(_), Kind::Setting) => return None,
        (Topic::Plugin(id), _) => return Some(without_folder(id, &problem.cause.text)),
        (Topic::Panel, _) => return Some(problem.cause.text.clone()),
        (Topic::Screen(screen) | Topic::Data(Feed::Source { screen, .. }), _) => {
            &setup.screen(screen)?.0.plugin
        }
        _ => return None,
    };
    Some(format!("{id}: {}", problem.cause.text))
}

/// Why a folder was refused, without the way to it.
fn without_folder(id: &str, text: &str) -> String {
    let folder = format!("/{id}");
    let ends = text.match_indices(&folder);
    let ends = ends.map(|(start, _)| &text[start + folder.len()..]);
    let rest = ends.filter(|rest| rest.starts_with(['/', ':'])).last();
    let text = rest.map_or(text, |rest| rest.trim_start_matches(['/', ':', ' ']));
    format!("{id}: {text}")
}

/// Why a form was refused, for a script that stays on its page.
pub(super) fn sentence(visit: &Visit, form: &Form, refusal: &Refusal) -> String {
    match refusal {
        Refusal::Changed if let Some(gone) = gone(visit, form) => gone,
        Refusal::Changed if form.get("line").is_some() => visit.text("inputs.wrong.no_task"),
        Refusal::Changed => visit.text("refused.changed"),
        Refusal::Wrong { field, reason } => visit.wrong(field, reason),
        Refusal::NotSaved(_) => visit.text("refused.card"),
        Refusal::NoClock if form.get("change") == Some("now") => visit.wrong("", "no_clock"),
        Refusal::NoClock => visit.text("inputs.wrong.no_clock"),
        Refusal::Gone => visit.text("refused.gone"),
    }
}

/// What to say if the thing that a form changes is no longer there.
fn gone(visit: &Visit, form: &Form) -> Option<String> {
    let setup = &visit.state.setup;
    let calendar = form.calendar_name();
    if calendar.is_some_and(|name| setup.settings.calendar(name).is_none()) {
        return Some(visit.text("calendars.gone"));
    }
    let is_gone = form.screen().is_some_and(|id| setup.screen(id).is_none());
    is_gone.then(|| visit.text("refused.gone"))
}

/// What `refused.html` and `complaint` need.
pub(super) fn refused(visit: &Visit, form: &Form, refusal: &Refusal) -> Value {
    let is_lost = form.0.iter().any(|(name, _)| name.starts_with(form::AGAIN));
    let page = context! {
        title => heading(visit, form),
        page => format!("/{}", form.page()),
        is_lost,
    };
    let more = match refusal {
        Refusal::Changed if let Some(gone) = gone(visit, form) => {
            context! { kind => "gone", gone }
        }
        Refusal::Changed => {
            let (theirs, yours) = versions(visit, form);
            context! { kind => "changed", theirs, yours }
        }
        Refusal::Wrong { field, reason } => {
            let sentence = visit.wrong(field, reason);
            // The small form of the schedule has no fields to look at.
            let is_now = form.get("change") == Some("now");
            let is_text = field.starts_with("input.text") || field.starts_with("input.new");
            let is_input = field.starts_with("input");
            // Another phone has brought a version of the plugin without this field.
            let is_gone = field.starts_with("secret.") && *reason == "unknown";
            let is_hidden =
                is_now || is_gone || HIDDEN.contains(&field.as_str()) || is_input && !is_text;
            context! { kind => "wrong", field, sentence, is_hidden }
        }
        Refusal::NotSaved(_) => context! { kind => "not_saved" },
        Refusal::NoClock => {
            let sentence = sentence(visit, form, refusal);
            match form.get("change") {
                Some("now") => context! { kind => "wrong", sentence, is_hidden => true },
                _ => context! { kind => "not_saved", sentence },
            }
        }
        Refusal::Gone if form.get("change") == Some("photo") && gone(visit, form).is_none() => {
            let page = form
                .get("id")
                .map(|id| format!("/plugins/{}", escape_all(id)));
            context! { kind => "gone", gone => visit.text("photos.gone"), photos => &page, page }
        }
        Refusal::Gone => context! { kind => "gone", gone => visit.text("refused.gone") },
    };
    context! { ..more, ..page }
}

/// What the form is about.
fn heading(visit: &Visit, form: &Form) -> String {
    let kind = form.get("change").unwrap_or_default();
    let key = match kind {
        "panel" | "buttons" | "language" | "zone" | "place" => kind,
        "schedule" => "schedule",
        "account" => return visit.text("calendars.connect"),
        "calendar" | "calendar-name" | "calendar-remove" => {
            return match form.calendar_name() {
                Some(name) => {
                    let name = visit.quoted(name);
                    visit.text_with("calendars.one.title", json!({ "name": name }))
                }
                None => visit.text("calendars.connect"),
            };
        }
        "screen" | "remove" | "now" | "photo" => {
            return match form.screen() {
                Some(id) => visit.title(id),
                None => visit.text("things.new"),
            };
        }
        _ => "setup",
    };
    visit.text(&format!("things.{key}"))
}

/// The lines in which the saved version and that of the form differ.
fn versions(visit: &Visit, form: &Form) -> (Lines, Lines) {
    let state = &visit.state;
    let today = visit.today();
    let (Ok(edit), Ok(yours)) = (
        form::read(form, state, today),
        form::apply(form, state, today),
    ) else {
        return Default::default();
    };
    let theirs = visit.lines(&edit.change, &state.setup.settings);
    let yours = visit.lines(&edit.change, &yours);
    let is_same = |line: &(String, String), other: &Lines| other.contains(line);
    let (mut left, mut right) = (theirs.clone(), yours.clone());
    left.retain(|line| !is_same(line, &yours));
    right.retain(|line| !is_same(line, &theirs));
    if let Some((label, theirs, yours)) = visit.both_messages(form) {
        left.insert(0, (label.clone(), theirs));
        right.insert(0, (label, yours));
    }
    (left, right)
}
