//! Makes the pages for phones and reads their forms.
//!
//! Each module has its pages in `page`, which knows them by their addresses, and their files in
//! `TEMPLATES`. A page extends `layout.html`, which says what a page can give it, and takes its parts
//! from `parts.html`. Its form has the id `edit`, includes `hidden.html` and gives its fields with
//! `value`, `chosen` and `complaint`: so it can come again with everything that was typed, below the
//! box of `refused.html`. `form::read` names the fields.

pub(super) mod calendars;
mod day;
pub mod form;
mod input;
pub mod others;
mod panel;
mod photos;
mod plugins;
mod schedule;
mod settings;
pub(super) mod sources;
mod start;
pub mod words;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use inkberry_core::Map;
use inkberry_core::app::{Now, Page};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::i18n::{Formats, Texts, zone};
use inkberry_core::settings::Settings;
use jiff::civil::{Date, Time};
use minijinja::value::{Kwargs, Serde, Value};
use minijinja::{Environment, Error, ErrorKind, HtmlEscape, UndefinedBehavior, context};

pub(super) use self::day::days;
use self::form::Form;
use self::others::Check;
pub(super) use self::photos::photo_page;
use super::auth::{Phone, Valid};
use super::live::Status;
use super::site::{Search, Site, State};
use crate::fetch::places::Found;
use crate::job::template::json;
use crate::languages::{CLDR, LOCALES, base, formats, texts};
use crate::memory;
use crate::plugins::own_text;
use crate::release::Version;

/// The address of the phones that are signed in.
pub(super) const PHONES: &str = "/settings/phones";
const TEMPLATES: &[(&str, &str)] = &[
    ("layout.html", include_str!("../../pages/layout.html")),
    ("parts.html", include_str!("../../pages/parts.html")),
    ("hidden.html", include_str!("../../pages/hidden.html")),
    ("refused.html", include_str!("../../pages/refused.html")),
    ("again.html", include_str!("../../pages/again.html")),
    ("missing.html", include_str!("../../pages/missing.html")),
];
/// They are searched in this order. No name of a text is in two of them.
const TEXTS: [&[(&str, &str)]; 12] = [
    texts!("crates/inkberry/pages/locales/shared"),
    texts!("crates/inkberry/pages/locales/panel"),
    texts!("crates/inkberry/pages/locales/plugins"),
    texts!("crates/inkberry/pages/locales/inputs"),
    texts!("crates/inkberry/pages/locales/photos"),
    texts!("crates/inkberry/pages/locales/calendars"),
    texts!("crates/inkberry/pages/locales/schedule"),
    texts!("crates/inkberry/pages/locales/settings"),
    texts!("crates/inkberry/pages/locales/others"),
    texts!("crates/inkberry/pages/locales/countries"),
    LOCALES,
    CLDR,
];

/// What a page can show, as it was when the phone asked.
#[derive(Clone)]
pub struct Visit {
    pub lang: String,
    /// The language of the browser, if it can be chosen.
    pub wanted: Option<&'static str>,
    pub state: State,
    /// What is on the panel.
    pub page: Option<Page>,
    pub status: Status,
    pub phones: Vec<Phone>,
    /// The one that asks; none for a stranger.
    pub phone: Option<Phone>,
    /// Whether a code counts for the address of who asks.
    pub code: Option<Valid>,
    pub now: Now,
    /// The address without its first `/`.
    pub path: String,
    /// The same as the browser wrote it, without its query.
    pub address: String,
    pub query: Form,
    /// The answer to `searched`.
    pub found: Option<Search>,
    /// The answer to `locates`: where the board seems to be, the nearest first.
    pub located: Option<Search>,
    /// The form that comes again.
    pub refused: Option<(Form, Refusal)>,
    /// The form of a plugin on its way through the search for a place. Nothing of it is saved.
    pub carried: Option<Form>,
    /// The latest version that is out, for the page that names ours.
    pub newest: Option<Version>,
    /// The way back to a plugin by somebody else that is being read or has been.
    pub check: Option<Check>,
}

/// The first language in a browser's list that the pages have, if only for another country.
pub(super) fn wanted(accepted: &str) -> Option<&'static str> {
    let langs = || LOCALES.iter().map(|(lang, _)| *lang);
    accepted.split(',').find_map(|wanted| {
        let wanted = wanted.split(';').next()?.trim();
        let same = langs().find(|lang| lang.eq_ignore_ascii_case(wanted));
        same.or_else(|| langs().find(|lang| base(lang).eq_ignore_ascii_case(base(wanted))))
    })
}

/// Whether the pages have this language.
pub(super) fn is_language(lang: &str) -> bool {
    LOCALES.iter().any(|(its, _)| *its == lang)
}

/// What a stranger may do.
pub(super) fn open_routes() -> Router<Arc<Site>> {
    start::open_routes()
}

/// The forms of the calendars, beside `/change`.
pub(super) fn routes() -> Router<Arc<Site>> {
    calendars::routes()
}

/// Those with a file, see `uploads::long_routes`.
pub(super) fn long_routes() -> Router<Arc<Site>> {
    sources::long_routes()
}

/// What a stranger sees, whatever the address.
pub(super) fn sign_in(visit: &Visit) -> String {
    start::sign_in(visit)
}

/// Where this address leads instead of having a page now.
pub(super) fn leads(visit: &Visit) -> Option<String> {
    let first = start::leads(visit).map(str::to_owned);
    first.or_else(|| calendars::leads_to(visit))
}

/// The page at this address, if there is one.
pub(super) fn show(visit: &Visit) -> Option<String> {
    let pages = [
        panel::page,
        start::page,
        plugins::page,
        photos::page,
        calendars::page,
        schedule::page,
        settings::page,
    ];
    pages.into_iter().find_map(|page| page(visit))
}

pub(super) fn missing(visit: &Visit) -> String {
    visit.render("missing.html", context! {})
}

/// The form of `visit.refused`: on its own page, or on one that has everything of it hidden.
pub(super) fn again(visit: &Visit) -> String {
    show(visit).unwrap_or_else(|| {
        let form = visit.refused.as_ref().map(|(form, _)| form);
        let fields = form.map(Form::fields).unwrap_or_default();
        visit.render("again.html", context! { hidden => fields })
    })
}

/// Why the form of `visit.refused` was refused, in one sentence.
pub(super) fn sentence(visit: &Visit) -> String {
    let refused = visit.refused.as_ref();
    refused.map_or_else(String::new, |(form, refusal)| {
        words::sentence(visit, form, refusal)
    })
}

impl Visit {
    /// The name to look for on a page that searches places.
    pub(super) fn searched(&self) -> Option<String> {
        let form = self.carried.as_ref().unwrap_or(&self.query);
        let text = form.get("q").map(str::trim);
        let text = text.filter(|text| !text.is_empty() && self.path.ends_with("place"));
        text.map(str::to_owned)
    }

    /// Whether somebody has pressed "Find my place" on such a page. Only a POST has a form.
    pub(super) fn locates(&self) -> bool {
        let form = self.carried.as_ref();
        form.is_some_and(|form| form.get("locate").is_some()) && self.path.ends_with("place")
    }

    /// Turns it into a visit of the page that has the form.
    pub(super) fn refuse(&mut self, mut form: Form, refusal: Refusal) {
        form.renew(&self.state, self.today());
        let page = form.page();
        let (path, query) = page.split_once('?').unwrap_or((&page, ""));
        self.path = path.to_owned();
        self.query = Form::parse(query.as_bytes());
        self.address = format!("/{}", self.path);
        self.refused = Some((form, refusal));
    }

    /// The day of the board; none if its clock is not set.
    pub(in crate::web) fn today(&self) -> Option<Date> {
        Some(self.state.setup.zone().to_datetime(self.now.wall?).date())
    }

    /// Dates and lists, in the language of the page.
    fn formats(&self) -> Formats {
        formats(&self.lang, self.state.setup.settings.twelve_hours)
    }

    /// The time of day as the panel writes it.
    fn time_of_day(&self, time: Time) -> String {
        time_of_day(time, &self.state.setup.settings, &self.lang)
    }

    /// The fields that no one sees, for `hidden.html`. The change has only to be of the right kind,
    /// with its `id` and with those options that the form shows.
    pub fn hidden(&self, change: &Change) -> Vec<(String, String)> {
        form::hidden(change, &self.state.setup.settings, &self.path)
    }

    /// Fills a file of `TEMPLATES`, or of `others::SELDOM`.
    pub(super) fn render(&self, name: &str, values: Value) -> String {
        let page = context! { ..values, ..self.shared() };
        let ready = ready();
        let pages = &ready.templates;
        let html = match others::SELDOM.iter().find(|(its, _)| *its == name) {
            Some((_, source)) => pages.render_named_str(name, source, page),
            None => pages
                .get_template(name)
                .and_then(|template| template.render(page)),
        };
        self.or_broken(name, html)
    }

    /// Fills a template that is no file: a macro of `parts.html`, or a page that a test makes up.
    pub fn fill(&self, source: &str, values: Value) -> Result<String, Error> {
        let page = context! { ..values, ..self.shared() };
        ready()
            .templates
            .render_named_str("part.html", source, page)
    }

    fn or_broken(&self, name: &str, html: Result<String, Error>) -> String {
        html.unwrap_or_else(|error| {
            // The panel goes on, so the program does, too.
            debug_assert!(false, "{name}: {error:#}");
            eprintln!("inkberry: {name}: {error:#}");
            text("broken", &Map::new(), &self.lang).unwrap_or_default()
        })
    }

    /// What every page and part has beside its own values.
    fn shared(&self) -> Value {
        let (typed, refused) = match &self.refused {
            Some((form, refusal)) => (
                Value::from(Serde(form.by_name())),
                words::refused(self, form, refusal),
            ),
            None => {
                let carried = self.carried.as_ref();
                let typed = carried.map(|form| Value::from(Serde(form.by_name())));
                (typed.unwrap_or_default(), Value::default())
            }
        };
        let saved = self.query.get("saved").map(|saved| match saved {
            "draws" | "still" => saved,
            _ => "perhaps",
        });
        context! {
            lang => &self.lang,
            is_signed_in => self.phone.is_some(),
            clock => self.state.clock,
            lacks_panel => self.state.lacks_panel(),
            twelve_hours => self.state.setup.settings.twelve_hours,
            panel_minute => self.panel_minute(),
            here => &self.address,
            nav => self.nav(),
            marks => self.marks(),
            search => self.search(),
            saved,
            seconds => self.state.setup.panel.normal.as_secs_f64().round() as u64,
            version => self.status.version,
            typed,
            refused,
        }
    }

    /// The minute of the day at the panel, with a decimal. None: its clock is not set, or the setup
    /// does not know the time zone yet.
    fn panel_minute(&self) -> Option<f64> {
        let setup = &self.state.setup;
        let Settings {
            place, time_zone, ..
        } = &setup.settings;
        if place.is_none() && time_zone.is_none() && setup.settings.screens.is_empty() {
            return None;
        }
        let time = setup.zone().to_datetime(self.now.wall?);
        let seconds = f64::from(time.hour()) * 3600.0
            + f64::from(time.minute()) * 60.0
            + f64::from(time.second());
        Some((seconds / 6.0).round() / 10.0)
    }

    /// The four main pages; none for a stranger and in the setup, until it is done.
    fn nav(&self) -> Vec<Value> {
        let path = match &*self.path {
            "setup/done" => "",
            path => path,
        };
        if self.phone.is_none() || path.starts_with("setup") {
            return Vec::new();
        }
        let first = match path.split('/').next().unwrap_or_default() {
            "install" | "origin" | "catalog" => "plugins",
            first => first,
        };
        let (plugins, panel) = self.problems();
        let pages = [
            ("panel", "", 0),
            ("plugins", "plugins", plugins.len()),
            ("schedule", "schedule", 0),
            ("settings", "settings", panel.len()),
        ];
        let pages = pages.map(|(key, path, bad)| {
            context! { key, address => format!("/{path}"), is_here => path == first, bad }
        });
        pages.to_vec()
    }

    /// What the macro `find` shows.
    fn search(&self) -> Value {
        let places =
            |found: &[Found]| -> Vec<_> { found.iter().map(|its| self.found_place(its)).collect() };
        let found = self.found.as_ref();
        let located = self.located.as_ref();
        let here = located.and_then(|here| here.as_ref().ok());
        let here = here.map(|here| places(here)).unwrap_or_default();
        context! {
            text => self.searched().unwrap_or_default(),
            is_silent => found.is_some_and(Result::is_err),
            found => found.and_then(|found| found.as_ref().ok()).map(|found| places(found)),
            is_lost => located.is_some() && here.is_empty(),
            here,
        }
    }

    fn found_place(&self, found: &Found) -> Value {
        let zone = zone(&found.place.time_zone).ok();
        let time = self
            .now
            .wall
            .zip(zone)
            .map(|(now, zone)| zone.to_datetime(now));
        let sky = time.map(|time| sky(time.hour()));
        context! {
            value => form::place(found),
            name => &found.place.name,
            detail => &found.detail,
            zone => &found.place.time_zone,
            time => time.map(|time| self.time_of_day(time.time())),
            sky,
        }
    }
}

/// The class of a window with the sky of this hour.
fn sky(hour: i8) -> &'static str {
    match hour {
        0..6 | 20.. => "night",
        6..9 => "dawn",
        9..17 => "",
        _ => "dusk",
    }
}

/// What every page needs. It is most of what the program holds between two pictures, so it goes when
/// nobody has opened a page for `KEPT`, and is made again within a moment.
struct Ready {
    templates: Environment<'static>,
    /// By language, each with English behind it. Most are never read, so each is made when it is
    /// needed.
    texts: BTreeMap<&'static str, OnceLock<Texts>>,
}

static READY: Mutex<Option<(Arc<Ready>, Instant)>> = Mutex::new(None);
const KEPT: Duration = Duration::from_secs(5 * 60);

fn ready() -> Arc<Ready> {
    let mut kept = READY.lock().unwrap_or_else(PoisonError::into_inner);
    let (ready, used) = kept.get_or_insert_with(|| (Arc::new(make_ready()), Instant::now()));
    *used = Instant::now();
    Arc::clone(ready)
}

/// Lets go of it if it was not used for so long.
fn forget(unused: Duration) {
    let mut kept = READY.lock().unwrap_or_else(PoisonError::into_inner);
    if kept.take_if(|(_, used)| used.elapsed() >= unused).is_some() {
        drop(kept);
        memory::trim();
    }
}

/// Never ends. Belongs beside the server.
pub(super) async fn forget_unused() {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        forget(KEPT);
    }
}

fn make_ready() -> Ready {
    let mut env = Environment::new();
    env.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    let all = [
        TEMPLATES,
        panel::TEMPLATES,
        start::TEMPLATES,
        plugins::TEMPLATES,
        input::TEMPLATES,
        photos::TEMPLATES,
        calendars::TEMPLATES,
        sources::TEMPLATES,
        schedule::TEMPLATES,
        settings::TEMPLATES,
        others::TEMPLATES,
    ];
    for &(name, source) in all.into_iter().flatten() {
        env.add_template(name, source)
            .expect("the pages are tested");
    }
    env.add_function("t", t);
    env.add_function("value", value);
    env.add_function("chosen", chosen);
    env.add_function("complaint", complaint);
    let texts = LOCALES.iter().map(|&(lang, _)| (lang, OnceLock::new()));
    Ready {
        templates: env,
        texts: texts.collect(),
    }
}

fn texts_in(lang: &str) -> Texts {
    let english = (lang != "en").then_some("en");
    let layers = [lang].into_iter().chain(english).flat_map(|lang| {
        let files = TEXTS.into_iter().flatten();
        files.filter(move |(name, _)| *name == lang)
    });
    let layers: Vec<_> = layers
        .map(|(lang, json)| (lang.to_string(), json.to_string()))
        .collect();
    Texts::new(&layers).expect("the texts are tested")
}

/// The name of every language, in that language.
pub(in crate::web) fn languages() -> Vec<(&'static str, String)> {
    let langs = LOCALES.iter().map(|&(lang, _)| lang);
    langs
        .map(|lang| (lang, own_text("language", lang)))
        .collect()
}

pub(super) fn text(key: &str, vars: &Map, lang: &str) -> Option<String> {
    let ready = ready();
    let texts = ready.texts.get(lang)?.get_or_init(|| texts_in(lang));
    // After "6 p. m." a sentence has no point of its own. `insert` in site.js does the same.
    let ends = vars.values().filter_map(|value| value.as_str());
    let ends = ends.filter(|value| value.ends_with('.'));
    let text = texts.get(key, vars)?;
    Some(ends.fold(text, |text, end| text.replace(&format!("{end}."), end)))
}

/// Without a visit, for the words of a problem.
fn time_of_day(time: Time, settings: &Settings, lang: &str) -> String {
    let ready = ready();
    let texts = ready.texts.get(lang);
    let texts = texts.map(|texts| texts.get_or_init(|| texts_in(lang)));
    texts.map_or_else(String::new, |texts| {
        texts.clock(time, settings.twelve_hours)
    })
}

/// Whole parts of the texts, with their variables, for a script.
fn whole_texts(parts: &[&str], lang: &str) -> Map {
    let files = TEXTS.into_iter().flatten();
    let files = files.filter(|(its, _)| *its == lang);
    let all = files.flat_map(|(_, json)| {
        let texts: Map = serde_json::from_str(json).expect("the texts are tested");
        texts
    });
    all.filter(|(part, _)| parts.contains(&&**part)).collect()
}

/// `t(key, …)`: a text of the pages, in their language.
fn t(state: &minijinja::State, key: &str, vars: Kwargs) -> Result<String, Error> {
    let lang = state.lookup("lang").unwrap_or_default();
    let vars = json(&vars)?;
    let text = text(key, &vars, lang.as_str().unwrap_or("en"));
    text.ok_or_else(|| Error::new(ErrorKind::InvalidOperation, format!("missing text: {key}")))
}

/// What was typed into a field; none if this form does not come again.
fn typed(state: &minijinja::State, name: &str) -> Option<Vec<String>> {
    let typed = state.lookup("typed")?;
    let values = typed.get_item(&Value::from(name)).ok()?;
    let values = values.try_iter().into_iter().flatten();
    Some(values.map(|value| value.to_string()).collect())
}

/// `value(name, saved)`: what a field contains.
fn value(state: &minijinja::State, name: &str, saved: Value) -> Value {
    let last = typed(state, name).and_then(|mut values| values.pop());
    last.map_or(saved, Value::from)
}

/// `chosen(name, value, saved)`: whether a box, a round button or an option is chosen.
fn chosen(state: &minijinja::State, name: &str, value: &str, saved: bool) -> bool {
    typed(state, name).map_or(saved, |values| values.iter().any(|typed| typed == value))
}

/// `complaint(name)`: a line below a field that says what is wrong with it, or nothing.
fn complaint(state: &minijinja::State, name: &str) -> Value {
    let refused = state.lookup("refused").unwrap_or_default();
    let part = |part| refused.get_attr(part).unwrap_or_default();
    if part("field").as_str() != Some(name) {
        return Value::from("");
    }
    let sentence = part("sentence").to_string();
    let sentence = HtmlEscape(&sentence);
    let line = format!("<p class=\"wrong\" id=\"wrong\" role=\"alert\">{sentence}</p>");
    Value::from_safe_string(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A form with a field, two round buttons and a box, as pages write them.
    const FORM: &str = "{{ value('text', 'saved') }}\
        |{{ chosen('when', 'always', true) }}|{{ chosen('when', 'chosen', false) }}\
        |{{ chosen('fast', 'on', true) }}|{{ complaint('text') }}|{{ complaint('when') }}";

    fn fill(values: Value) -> String {
        ready()
            .templates
            .render_named_str("form.html", FORM, values)
            .unwrap()
    }

    #[test]
    fn a_form_comes_again_as_it_was_typed() {
        assert_eq!(fill(context! {}), "saved|True|False|True||");
        let form = Form::parse(b"text=A+%26+B&when=chosen");
        let refused = context! { field => "text", sentence => "Too <long>" };
        let again = context! { typed => Serde(form.by_name()), refused };
        let expected = "A &amp; B|False|True|False\
            |<p class=\"wrong\" id=\"wrong\" role=\"alert\">Too &lt;long&gt;</p>|";
        assert_eq!(fill(again), expected);
    }

    #[test]
    fn a_browser_wants_a_language() {
        for (accepted, expected) in [
            ("ru", Some("ru")),
            ("RU-ru, en;q=0.8", Some("ru")),
            ("xx, en-GB;q=0.9, ru;q=0.8", Some("en")),
            ("xx", None),
            ("", None),
        ] {
            assert_eq!(wanted(accepted), expected, "{accepted}");
        }
    }

    #[test]
    fn what_was_forgotten_is_made_again() {
        let page = || {
            text(
                "hours.minutes",
                &Map::from_iter([("count".to_owned(), 3.into())]),
                "en",
            )
        };
        let first = (Arc::downgrade(&ready()), page());
        forget(KEPT);
        assert!(first.0.upgrade().is_some(), "it is still in use");
        forget(Duration::ZERO);
        assert_eq!(page(), first.1);
        assert!(!first.0.ptr_eq(&Arc::downgrade(&ready())));
    }

    #[test]
    fn every_page_has_its_texts_and_parts() {
        assert_eq!(ready().texts.len(), LOCALES.len());
        assert_eq!(languages()[0], ("en", "English".to_owned()));
        let days = |lang| {
            let count = Map::from_iter([("count".to_owned(), 3.into())]);
            text("hours.minutes", &count, lang).unwrap()
        };
        assert_eq!([days("en"), days("ru")], ["3 minutes", "3 минуты"]);
    }
}
