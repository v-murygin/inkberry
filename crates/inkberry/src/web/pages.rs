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
mod panel;
mod plugins;
mod schedule;
mod settings;
mod start;
pub mod words;

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use axum::Router;
use inkberry_core::Map;
use inkberry_core::app::{Now, Page};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::i18n::{Texts, zone};
use inkberry_core::settings::Settings;
use jiff::civil::Date;
use minijinja::value::{Kwargs, Serde, Value};
use minijinja::{Environment, Error, ErrorKind, HtmlEscape, UndefinedBehavior, context};

use self::form::Form;
use super::auth::{Phone, Valid};
use super::live::Status;
use super::site::{Search, Site, State};
use crate::fetch::escape_all;
use crate::fetch::places::Found;
use crate::job::template::json;
use crate::languages::{LOCALES, texts};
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
const TEXTS: [&[(&str, &str)]; 7] = [
    texts!("crates/inkberry/pages/locales/shared"),
    texts!("crates/inkberry/pages/locales/panel"),
    texts!("crates/inkberry/pages/locales/plugins"),
    texts!("crates/inkberry/pages/locales/calendars"),
    texts!("crates/inkberry/pages/locales/schedule"),
    texts!("crates/inkberry/pages/locales/settings"),
    LOCALES,
];

/// What a page can show, as it was when the phone asked.
#[derive(Clone)]
pub struct Visit {
    pub lang: String,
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
}

/// The language that was chosen for the panel. Before that, the first that the browser wants and
/// the pages have.
pub(super) fn language(settings: &Settings, accepted: &str) -> String {
    let wanted = accepted.split([',', ';', '-']).map(str::trim);
    let mut known = wanted.filter(|wanted| is_language(wanted));
    let first = known.next().unwrap_or(settings.language());
    settings.lang.as_deref().unwrap_or(first).to_owned()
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
    pub(super) fn today(&self) -> Option<Date> {
        Some(self.state.setup.zone().to_datetime(self.now.wall?).date())
    }

    /// The fields that no one sees, for `hidden.html`. The change has only to be of the right kind,
    /// with its `id` and with those options that the form shows.
    pub fn hidden(&self, change: &Change) -> Vec<(String, String)> {
        form::hidden(change, &self.state.setup.settings, &self.path)
    }

    /// Fills a file of `TEMPLATES`.
    pub(super) fn render(&self, name: &str, values: Value) -> String {
        let page = context! { ..values, ..self.shared() };
        let template = PAGES.get_template(name);
        self.or_broken(name, template.and_then(|template| template.render(page)))
    }

    /// Fills a template that is no file: a macro of `parts.html`, or a page that a test makes up.
    pub fn fill(&self, source: &str, values: Value) -> Result<String, Error> {
        let page = context! { ..values, ..self.shared() };
        PAGES.render_named_str("part.html", source, page)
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
            here => &self.address,
            along => self.along(),
            other => self.other_language(),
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

    /// What the forms and links of a stranger add to their address, so that the chosen language
    /// stays: only the open page has it.
    fn along(&self) -> String {
        let lang = self.query.get("lang").filter(|lang| *lang == self.lang);
        match lang.filter(|_| self.phone.is_none()) {
            Some(lang) => format!("?lang={lang}"),
            None => String::new(),
        }
    }

    /// The language that the page can change to, with the hidden fields of the form for that.
    fn other_language(&self) -> Value {
        let mut others = languages().into_iter();
        let Some((lang, name)) = others.find(|(lang, _)| *lang != self.lang) else {
            return Value::default();
        };
        let change = Change::Language {
            lang: lang.to_owned(),
            imperial: None,
        };
        let mut hidden = self.hidden(&change);
        // The page of a calendar has it in its query.
        let query = self.query.get("name");
        let query = query.map(|name| format!("?name={}", escape_all(name)));
        let here = format!("{}{}", self.address, query.unwrap_or_default());
        hidden.push(("here".to_owned(), here));
        context! { lang, name, hidden }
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
        let first = path.split('/').next().unwrap_or_default();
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
            time => time.map(|time| time.strftime("%H:%M").to_string()),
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

static PAGES: LazyLock<Environment<'static>> = LazyLock::new(|| {
    let mut env = Environment::new();
    env.set_undefined_behavior(UndefinedBehavior::SemiStrict);
    let all = [
        TEMPLATES,
        panel::TEMPLATES,
        start::TEMPLATES,
        plugins::TEMPLATES,
        calendars::TEMPLATES,
        schedule::TEMPLATES,
        settings::TEMPLATES,
    ];
    for &(name, source) in all.into_iter().flatten() {
        env.add_template(name, source)
            .expect("the pages are tested");
    }
    env.add_function("t", t);
    env.add_function("value", value);
    env.add_function("chosen", chosen);
    env.add_function("complaint", complaint);
    env
});

/// By language, each with English behind it.
static ALL_TEXTS: LazyLock<BTreeMap<&str, Texts>> = LazyLock::new(|| {
    let layers = |lang: &str| {
        let layers = [lang, "en"].into_iter().flat_map(|lang| {
            let files = TEXTS.into_iter().flatten();
            files.filter(move |(name, _)| *name == lang)
        });
        let layers: Vec<_> = layers
            .map(|(lang, json)| (lang.to_string(), json.to_string()))
            .collect();
        Texts::new(&layers).expect("the texts are tested")
    };
    let langs = LOCALES.iter().map(|&(lang, _)| (lang, layers(lang)));
    langs.collect()
});

/// The name of every language, in that language.
pub(super) fn languages() -> Vec<(&'static str, String)> {
    let langs = LOCALES.iter().map(|&(lang, _)| lang);
    langs
        .map(|lang| (lang, own_text("language", lang)))
        .collect()
}

pub(super) fn text(key: &str, vars: &Map, lang: &str) -> Option<String> {
    ALL_TEXTS.get(lang)?.get(key, vars)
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
        PAGES.render_named_str("form.html", FORM, values).unwrap()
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
    fn every_page_has_its_texts_and_parts() {
        assert_eq!(ALL_TEXTS.len(), LOCALES.len());
        let langs: Vec<_> = languages().into_iter().map(|(_, name)| name).collect();
        assert_eq!(langs, ["English", "Русский"]);
        let days = |lang| {
            let count = Map::from_iter([("count".to_owned(), 3.into())]);
            text("hours.minutes", &count, lang).unwrap()
        };
        assert_eq!([days("en"), days("ru")], ["3 minutes", "3 минуты"]);
    }
}
