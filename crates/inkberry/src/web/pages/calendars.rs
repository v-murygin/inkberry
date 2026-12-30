//! The calendars of the user, below every plugin that shows events: connecting one by its link, and
//! the page of each. All plugins share one list. The plugin in the address, `from` in a form, says
//! where one came from and which way leads back.
//!
//! The forms with a link of a calendar, beside those of `form`:
//!
//! - `/calendars/try`: `link` and, if it is a new one for a calendar, `replace`, its name
//! - `/calendars/add`: `tried`, the number of what was found; `name`; `in`, the id of each plugin
//!   that shall show it
//! - `/calendars/new-link`: `tried` and `replace`
//! - `/calendars/again`: `name`

use std::collections::BTreeMap;
use std::iter;
use std::sync::Arc;
use std::time::Duration;

use axum::Extension;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State as Of;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::post;
use inkberry_core::app::{Event, Feed};
use inkberry_core::change::{Change, Edit};
use inkberry_core::data::{CalendarEvent, Shared};
use inkberry_core::settings::{Calendar, Link};
use jiff::Timestamp;
use jiff::civil::Date;
use minijinja::context;
use minijinja::value::{Serde, Value};
use serde_json::json;
use tokio::sync::oneshot;

use super::form::Form;
use super::{Visit, again, missing, words};
use crate::fetch::escape_all;
use crate::fetch::ical::{Fault, SHOWN_DAYS};
use crate::plugins::{LONGEST_NAME, cut, own_text};
use crate::problems::{Cause, Kind, Problem, Topic, shows_calendar};
use crate::web::advice::{self, advice, host, source};
use crate::web::auth::{Phone, hex, random};
use crate::web::live::lock;
use crate::web::site::{Site, status};

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    ("link.html", include_str!("../../../pages/link.html")),
    ("connect.html", include_str!("../../../pages/connect.html")),
    ("steps.html", include_str!("../../../pages/steps.html")),
    ("found.html", include_str!("../../../pages/found.html")),
    (
        "calendar.html",
        include_str!("../../../pages/calendar.html"),
    ),
];
const PROVIDERS: [&str; 5] = ["google", "apple", "icloud", "outlook", "other"];
/// Of a calendar, on every page.
const EVENTS: usize = 5;

/// How long a link that was tried can be saved, and how many wait for that.
const KEEP: Duration = Duration::from_secs(600);
const MOST: usize = 10;
/// Between two looks at the same calendar.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// What was found behind a link that is not saved yet.
pub struct Tried {
    /// Its name in the form.
    number: String,
    /// The one that has sent it, and nobody else can save it.
    phone: u32,
    at: Duration,
    link: Link,
    name: Option<String>,
    events: Vec<CalendarEvent>,
    /// The name of the calendar that gets the link, and what its change has seen.
    replaces: Option<(String, u64)>,
}

/// The last look at a saved calendar.
struct Checked {
    link: Link,
    at: Duration,
    /// None: it is still going on.
    result: Option<Result<(), Fault>>,
}

/// What the program has seen behind links, on the clock of `Now::steady`.
#[derive(Default)]
pub struct Trials {
    tried: Vec<Tried>,
    /// By the names of the calendars.
    checked: BTreeMap<String, Checked>,
}

impl Trials {
    fn keep(&mut self, tried: Tried) {
        self.tried.push(tried);
        let old = self.tried.len().saturating_sub(MOST);
        self.tried.drain(..old);
    }

    fn take(&mut self, number: &str, phone: u32, now: Duration) -> Option<Tried> {
        self.tried.retain(|its| now.saturating_sub(its.at) < KEEP);
        let mut all = self.tried.iter();
        let place = all.position(|its| its.number == number && its.phone == phone)?;
        Some(self.tried.remove(place))
    }

    /// What came of the last look, or None after noting that a new one begins.
    fn check(&mut self, name: &str, link: &Link, now: Duration) -> Option<Checked> {
        self.checked
            .retain(|_, its| now.saturating_sub(its.at) < CHECK_EVERY);
        if let Some(Checked {
            link: old,
            at,
            result,
        }) = self.checked.get(name)
            && old == link
        {
            let link = link.clone();
            return Some(Checked {
                link,
                at: *at,
                result: *result,
            });
        }
        let begun = Checked {
            link: link.clone(),
            at: now,
            result: None,
        };
        self.checked.insert(name.to_owned(), begun);
        None
    }
}

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/calendars/try", post(try_link))
        .route("/calendars/add", post(save))
        .route("/calendars/new-link", post(save))
        .route("/calendars/again", post(check_now))
}

/// The page of a calendar below a plugin.
pub(super) fn address(from: &str, name: &str) -> String {
    format!("{}/calendar?name={}", plugin(from), escape_all(name))
}

fn plugin(from: &str) -> String {
    format!("/plugins/{}", escape_all(from))
}

/// The list of calendars is a part of the plugin's page. Below a plugin that is gone or shows no
/// events there is nothing.
pub(super) fn leads_to(visit: &Visit) -> Option<String> {
    let mut parts = visit.path.split('/');
    if parts.next() != Some("plugins") {
        return None;
    }
    let from = parts.next().filter(|from| *from != "add")?;
    let rest: Vec<_> = parts.collect();
    match rest[..] {
        ["calendar"] | ["calendars", ..] if !visit.has_events(from) => Some("/plugins".to_owned()),
        ["calendars"] => {
            let saved = visit.query.get("saved").map(escape_all);
            let saved = saved.map(|saved| format!("?saved={saved}"));
            Some(format!(
                "{}{}#calendars",
                plugin(from),
                saved.unwrap_or_default()
            ))
        }
        _ => None,
    }
}

pub(super) fn page(visit: &Visit) -> Option<String> {
    let parts: Vec<_> = visit.path.split('/').collect();
    let ["plugins", from, ref rest @ ..] = parts[..] else {
        return None;
    };
    if !visit.has_events(from) {
        return None;
    }
    match *rest {
        ["calendar"] => visit.calendar(from, visit.query.get("name")?, &Said::default()),
        ["calendars", "add"] => Some(visit.connect(from, None)),
        ["calendars", "add", provider] if PROVIDERS.contains(&provider) => {
            Some(visit.steps(from, provider))
        }
        _ => None,
    }
}

/// What a page of a calendar says beside its own words.
#[derive(Default)]
struct Said {
    /// Why a new link was not taken.
    answer: Option<Value>,
    /// What came of "Check now": whether it opens.
    checked: Option<bool>,
}

/// Reads a form of a calendar. The visit is that of the page which had it.
fn begin(
    site: &Site,
    phone: Phone,
    headers: &HeaderMap,
    uri: &Uri,
    body: &[u8],
) -> Result<(Form, Visit), Response> {
    let mut form = Form::parse(body);
    form.set("change", ["calendar".to_owned()]);
    let from = form.get("from").unwrap_or_default();
    let mut visit = site.visit(Some(phone), headers, uri, String::new());
    if !visit.has_events(from) {
        return Err(Redirect::to("/plugins").into_response());
    }
    let name = form
        .get("replace")
        .or(form.get("name").filter(|_| form.get("tried").is_none()));
    let page = match name {
        Some(_) => "calendar",
        None => "calendars/add",
    };
    if let Some(name) = name {
        if visit.state.setup.settings.calendar(name).is_none() {
            return Err((StatusCode::NOT_FOUND, Html(missing(&visit))).into_response());
        }
        visit.query.set("name", [name.to_owned()]);
    }
    visit.address = format!("{}/{page}", plugin(from));
    visit.path = visit.address[1..].to_owned();
    Ok((form, visit))
}

/// Opens a link and shows what is there. Nothing is saved.
async fn try_link(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let (form, visit) = match begin(&site, phone, &headers, &uri, &body) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let (from, replace) = (form.get("from").unwrap_or_default(), form.get("replace"));
    let refuse = |answer| {
        let page = visit.link_page(from, replace, answer);
        (StatusCode::UNPROCESSABLE_ENTITY, Html(page)).into_response()
    };
    let link = advice::address(form.get("link").unwrap_or_default());
    let Some(link) = link.and_then(|link| Link::new(&link).ok()) else {
        return refuse(visit.answer("no_address", from, None, None));
    };
    let calendars = &visit.state.setup.settings.calendars;
    let same = calendars.iter().find(|calendar| calendar.link == link);
    if let Some(same) = same.filter(|same| replace != Some(&same.name)) {
        return refuse(visit.connected(from, &same.name));
    }
    if let Some(key) = advice(&link, None) {
        return refuse(visit.answer(key, from, Some(&link), None));
    }
    let tried = match open(&site, &link).await {
        Ok(trial) => trial,
        Err(fault) => {
            let key = advice(&link, Some(&fault)).unwrap_or("no_answer");
            return refuse(visit.answer(key, from, Some(&link), Some(fault)));
        }
    };
    let replaces = replace.map(|name| {
        let change = Change::RemoveCalendar {
            name: name.to_owned(),
        };
        (name.to_owned(), change.seen(&visit.state.setup.settings))
    });
    let mut events = tried.events;
    events.truncate(EVENTS);
    let tried = Tried {
        number: hex(&random::<16>()),
        phone: id,
        at: (site.links.now)().steady,
        link,
        name: tried.name,
        events,
        replaces,
    };
    let page = visit.found(from, &tried);
    lock(&site.trials).keep(tried);
    Html(page).into_response()
}

async fn open(site: &Site, link: &Link) -> Result<crate::fetch::ical::Trial, Fault> {
    let (answer, tried) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.try_link)((link.clone(), answer));
    tried.await.unwrap_or(Err(Fault::NoAnswer))
}

/// Saves what was found behind a link: a new calendar, or a new link of one.
async fn save(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let (form, mut visit) = match begin(&site, phone, &headers, &uri, &body) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let from = form.get("from").unwrap_or_default().to_owned();
    let replace = form.get("replace").map(str::to_owned);
    let number = form.get("tried").unwrap_or_default();
    let now = (site.links.now)().steady;
    let tried = lock(&site.trials).take(number, id, now);
    let tried =
        tried.filter(|tried| tried.replaces.as_ref().map(|(name, _)| name) == replace.as_ref());
    let Some(mut tried) = tried else {
        let answer = visit.answer("old", &from, None, None);
        let page = visit.link_page(&from, replace.as_deref(), answer);
        return (StatusCode::UNPROCESSABLE_ENTITY, Html(page)).into_response();
    };
    let name = replace.as_deref().or(form.get("name"));
    let change = Change::Calendar {
        calendar: Calendar {
            name: name.unwrap_or_default().to_owned(),
            link: tried.link.clone(),
        },
        replaces: replace.is_some(),
        shown_by: form.all("in").map(str::to_owned).collect(),
    };
    let seen = match &tried.replaces {
        Some((_, seen)) => *seen,
        None => change.seen(&visit.state.setup.settings),
    };
    let edit = Edit {
        change: change.clone(),
        seen,
    };
    match site.save(edit).await {
        Ok(saved) => {
            if let Some(name) = replace {
                works(&site, &mut visit, &name); // or it says so again
            }
            Redirect::to(&form.next(&change, &saved)).into_response()
        }
        Err(refusal) => {
            let settings = lock(&site.state).setup.settings.clone();
            visit.state.setup.settings = settings;
            // The person sees now how things are.
            if let Some((_, seen)) = &mut tried.replaces {
                *seen = change.seen(&visit.state.setup.settings);
            }
            let status = status(&refusal);
            visit.refused = Some((form, refusal));
            let is_there =
                replace.is_none_or(|name| visit.state.setup.settings.calendar(&name).is_some());
            let page = match is_there {
                true => visit.found(&from, &tried),
                false => again(&visit),
            };
            lock(&site.trials).keep(tried);
            (status, Html(page)).into_response()
        }
    }
}

/// Opens the link of a saved calendar now, at most once a minute.
async fn check_now(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let (form, mut visit) = match begin(&site, phone, &headers, &uri, &body) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let from = form.get("from").unwrap_or_default();
    let name = form.get("name").unwrap_or_default();
    let calendar = visit.state.setup.settings.calendar(name).cloned();
    let Some(Calendar { link, .. }) = calendar else {
        return Redirect::to(&plugin(from)).into_response();
    };
    let last = lock(&site.trials).check(name, &link, (site.links.now)().steady);
    let result = match last {
        Some(last) => last.result,
        None => {
            let result = open(&site, &link).await.map(|_| ());
            if let Some(checked) = lock(&site.trials).checked.get_mut(name) {
                checked.result = Some(result);
            }
            if result.is_ok() {
                (site.links.send)(Event::Renew(Feed::Calendars));
            }
            Some(result)
        }
    };
    match result {
        Some(Ok(())) => works(&site, &mut visit, name),
        Some(Err(fault)) => fails(&site, &mut visit, name, fault),
        None => {}
    }
    let checked = result.map(|result| result.is_ok());
    let said = Said {
        checked,
        ..Said::default()
    };
    let page = visit.calendar(from, name, &said);
    Html(page.unwrap_or_else(|| missing(&visit))).into_response()
}

/// Its problem is over. The loop says the same as soon as it has fetched the events.
fn works(site: &Site, visit: &mut Visit, name: &str) {
    let topic = Topic::Calendar(name.to_owned());
    for state in [&mut *lock(&site.state), &mut visit.state] {
        state.problems.retain(|problem| problem.topic != topic);
        let now = visit.now.wall.map(|now| (name.to_owned(), now));
        state.opened.extend(now);
    }
}

/// The reason may be a new one. A problem that the loop does not know stays with this page, or
/// nobody would ever end it.
fn fails(site: &Site, visit: &mut Visit, name: &str, fault: Fault) {
    let topic = Topic::Calendar(name.to_owned());
    let cause = Cause::from((fault, String::new()));
    for problem in &mut lock(&site.state).problems {
        if problem.topic == topic {
            problem.cause.kind = cause.kind;
        }
    }
    let problems = &mut visit.state.problems;
    match problems.iter_mut().find(|problem| problem.topic == topic) {
        Some(problem) => problem.cause.kind = cause.kind,
        None => problems.push(Problem {
            topic,
            cause,
            since: visit.now.wall,
            kept: None,
        }),
    }
}

impl Visit {
    /// Whether a plugin of the list shows events.
    pub(super) fn has_events(&self, id: &str) -> bool {
        let screen = self.state.setup.screen(id);
        screen.is_some_and(|(_, manifest)| manifest.uses.contains(&Shared::Calendars))
    }

    /// The part of a plugin's page for one setting of the type `calendar`. `from`: its id; none while
    /// it is being added.
    pub(super) fn calendar_boxes(&self, from: Option<&str>, field: &str, form: &Form) -> Value {
        let settings = &self.state.setup.settings;
        let names: Vec<_> = form.all(field).filter(|name| !name.is_empty()).collect();
        let is_none = names.iter().all(|name| settings.calendar(name).is_none());
        let is_none = is_none && !names.is_empty();
        // Hidden fields tell a form without any box ticked from one without the setting.
        let gone = names.into_iter().filter(|_| is_none).map(str::to_owned);
        let gone: Vec<_> = gone.chain((!is_none).then(String::new)).collect();
        let rows = settings.calendars.iter().map(|Calendar { name, link }| {
            let problem = self.calendar_problem(name);
            let is_broken = problem.is_some();
            let next = self.events_of(name).next().map(|event| self.next(event));
            context! {
                name,
                source => source(link),
                next,
                bad => problem.map(|problem| self.not_opened(problem.since)),
                address => from.map(|from| address(from, name)),
                act => self.text(if is_broken { "calendars.repair" } else { "calendars.change" }),
            }
        });
        context! {
            field,
            gone,
            is_none,
            rows => rows.collect::<Vec<_>>(),
            connect => from.map(|from| format!("{}/calendars/add", plugin(from))),
            others => self.with_events(),
        }
    }

    /// The names of all plugins that show events.
    fn with_events(&self) -> String {
        let screens = self.state.setup.settings.screens.iter();
        let screens = screens.filter(|screen| self.has_events(&screen.id));
        let names = screens.map(|screen| self.quoted(&self.title(&screen.id)));
        names.collect::<Vec<_>>().join(", ")
    }

    fn calendar_problem(&self, name: &str) -> Option<&Problem> {
        let mut problems = self.state.problems.iter();
        problems.find(|problem| matches!(&problem.topic, Topic::Calendar(its) if its == name))
    }

    /// Those that are not over.
    fn events_of(&self, name: &str) -> impl Iterator<Item = &CalendarEvent> {
        let (now, today) = (self.now.wall, self.today());
        let events = self.state.calendars.events.iter();
        events.filter(move |event| {
            let is_over = match event.start {
                Some(start) => now.is_some_and(|now| start.max(event.end.unwrap_or(start)) < now),
                None => today.is_some_and(|today| event.last < today),
            };
            event.calendar == name && !is_over
        })
    }

    /// "Today", or "Wed 30". A month later its name stands there, too.
    fn event_day(&self, event: &CalendarEvent) -> String {
        let today = self.today();
        let day = today.map_or(event.first, |today| event.first.max(today));
        if today == Some(day) {
            return self.text("event.today");
        }
        let weekday = own_text(
            &format!("weekdays_short.{}", day.weekday().to_monday_one_offset()),
            &self.lang,
        );
        let is_far = today.is_none_or(|today| (day - today).get_days() >= 28);
        let month = is_far.then(|| own_text(&format!("months_short.{}", day.month()), &self.lang));
        let day = json!({ "weekday": weekday, "day": day.day(), "month": month });
        self.text_with(
            if is_far {
                "calendars.day.far"
            } else {
                "calendars.day.near"
            },
            day,
        )
    }

    /// When it begins, or until when it goes on if it has begun on another day.
    fn event_time(&self, event: &CalendarEvent) -> Option<String> {
        let clock = |time: Timestamp| {
            let time = self.state.setup.zone().to_datetime(time);
            time.strftime("%H:%M").to_string()
        };
        let has_begun = self.today().is_some_and(|today| event.first < today);
        let ends_today = self.today() == Some(event.last);
        match (event.start, event.end) {
            (Some(start), _) if !has_begun => Some(clock(start)),
            (Some(_), Some(end)) if ends_today => {
                Some(self.text_with("event.until", json!({ "to": clock(end) })))
            }
            _ => None,
        }
    }

    fn event_title(&self, event: &CalendarEvent) -> String {
        match event.title.is_empty() {
            true => self.text("calendars.busy"),
            false => event.title.clone(),
        }
    }

    /// "today at 10:00, Dentist".
    fn next(&self, event: &CalendarEvent) -> String {
        let mut day = self.event_day(event);
        if day == self.text("event.today") {
            day = day.to_lowercase();
        }
        let has_begun = self.today().is_some_and(|today| event.first < today);
        let time = self.event_time(event).filter(|_| !has_begun);
        let key = match time {
            Some(_) => "calendars.next.at",
            None => "calendars.next.on",
        };
        let vars = json!({ "day": day, "time": time, "title": self.event_title(event) });
        self.text_with(key, vars)
    }

    fn event_rows<'a>(&self, events: impl Iterator<Item = &'a CalendarEvent>) -> Vec<Value> {
        let rows = events.take(EVENTS).map(|event| {
            let time = self.event_time(event);
            let time = time.unwrap_or_else(|| self.text("event.all_day"));
            context! { day => self.event_day(event), time, title => self.event_title(event) }
        });
        rows.collect()
    }

    /// The day in the board's time, and the time.
    fn moment(&self, time: Timestamp) -> (Date, serde_json::Value) {
        let time = self.state.setup.zone().to_datetime(time);
        let month = own_text(&format!("months.{}", time.month()), &self.lang);
        let clock = time.strftime("%H:%M").to_string();
        let vars = json!({ "day": time.day(), "month": month, "time": clock });
        (time.date(), vars)
    }

    /// "Has not opened since yesterday".
    fn not_opened(&self, since: Option<Timestamp>) -> String {
        let Some((day, vars)) = since.map(|since| self.moment(since)) else {
            return self.text("calendars.bad.now");
        };
        let today = self.today();
        let yesterday = today.and_then(|today| today.yesterday().ok());
        let key = match Some(day) {
            day if day == today => "calendars.bad.today",
            day if day == yesterday => "calendars.bad.yesterday",
            _ => "calendars.bad.day",
        };
        self.text_with(key, vars)
    }

    /// The page with the field for a link: that of the calendar which gets a new one, or that to
    /// connect one.
    fn link_page(&self, from: &str, replace: Option<&str>, answer: Value) -> String {
        let answer = Some(answer);
        let page = replace.and_then(|name| {
            let said = Said {
                answer: answer.clone(),
                ..Said::default()
            };
            self.calendar(from, name, &said)
        });
        page.unwrap_or_else(|| self.connect(from, answer))
    }

    fn connect(&self, from: &str, answer: Option<Value>) -> String {
        let page = context! { from, title => self.title(from), back => plugin(from), answer };
        self.render("connect.html", page)
    }

    fn steps(&self, from: &str, provider: &str) -> String {
        let (address, name) = &self.state.door;
        let port = address.as_ref().and_then(|its| its.rsplit_once(':'));
        let page = context! {
            from,
            back => format!("{}/calendars/add", plugin(from)),
            provider,
            address,
            name => port.map(|(_, port)| format!("{name}.local:{port}")),
            button => self.state.setup.panel.buttons.first(),
        };
        self.render("steps.html", page)
    }

    /// Why a link was not taken, and what helps. It names the host at most.
    fn answer(&self, key: &str, from: &str, link: Option<&Link>, fault: Option<Fault>) -> Value {
        let host = link.map(host).unwrap_or_default();
        let guide = match key {
            "google" | "google_public" => Some("/google"),
            "outlook" => Some("/outlook"),
            "icloud" => Some("/icloud"),
            "forbidden" => Some(""),
            _ => None,
        };
        let status = match fault {
            Some(Fault::Status(status)) => Some(status),
            _ => None,
        };
        let vars = json!({ "host": host });
        context! {
            title => self.text_with(&format!("calendars.no.{key}.title"), vars.clone()),
            text => self.text_with(&format!("calendars.no.{key}.text"), vars),
            host,
            status,
            more => guide.map(|guide| context! {
                address => format!("{}/calendars/add{guide}", plugin(from)),
                name => self.text("calendars.no.where"),
            }),
        }
    }

    /// Why a link was not taken that is there already.
    fn connected(&self, from: &str, name: &str) -> Value {
        let vars = json!({ "name": self.quoted(name) });
        context! {
            title => self.text("calendars.no.connected.title"),
            text => self.text_with("calendars.no.connected.text", vars),
            more => context! { address => address(from, name), name => self.text("calendars.no.open") },
        }
    }

    /// What is behind a link, before it is saved.
    fn found(&self, from: &str, tried: &Tried) -> String {
        let settings = &self.state.setup.settings;
        let replaces = tried.replaces.as_ref().map(|(name, _)| name);
        let screens = settings.screens.iter().filter(|screen| {
            let its = self.state.setup.screen(&screen.id);
            its.is_some_and(|(screen, manifest)| !manifest.calendars(&screen.settings).is_empty())
        });
        let screens: Vec<_> = screens
            .map(|screen| context! { id => &screen.id, title => self.title(&screen.id) })
            .collect();
        let form = self.refused.as_ref().map(|(form, _)| form);
        let mut typed = form.map(Form::by_name);
        if let Some(typed) = &mut typed {
            typed.entry("in").or_default(); // no box is ticked
        }
        let old = replaces.and_then(|name| settings.calendar(name));
        let drawn = old.map(|old| {
            context! { theirs => source(&old.link), yours => source(&tried.link) }
        });
        let name = replaces.map(|name| self.quoted(name));
        let page = context! {
            from,
            back => match replaces {
                Some(name) => address(from, name),
                None => format!("{}/calendars/add", plugin(from)),
            },
            number => &tried.number,
            replaces,
            name,
            was_broken => replaces.is_some_and(|name| self.calendar_problem(name).is_some()),
            own_name => tried.name.is_some(),
            proposed => self.free_name(tried.name.as_deref().unwrap_or(source(&tried.link))),
            // Without another calendar a plugin can only show this one.
            asks => screens.len() > 1 && !settings.calendars.is_empty(),
            screens,
            events => self.event_rows(tried.events.iter()),
            days => SHOWN_DAYS,
            drawn,
            typed => typed.map(|typed| Value::from(Serde(typed))).unwrap_or_default(),
        };
        self.render("found.html", page)
    }

    /// The name, or with a number if a calendar has it already.
    fn free_name(&self, name: &str) -> String {
        let later = (2..).map(|number| {
            let number = format!(" {number}");
            cut(name, LONGEST_NAME - number.len()) + &number
        });
        let mut names = iter::once(cut(name, LONGEST_NAME)).chain(later);
        let is_free = |name: &String| self.state.setup.settings.calendar(name).is_none();
        names.find(is_free).expect("the list has an end")
    }

    /// The page of one calendar.
    fn calendar(&self, from: &str, name: &str, said: &Said) -> Option<String> {
        let setup = &self.state.setup;
        let Calendar { link, .. } = setup.settings.calendar(name)?;
        let problem = self.calendar_problem(name);
        let broken = problem.map(|problem| {
            let words = words::problem(problem, &self.state, &self.lang);
            context! {
                title => words.title,
                since => words.since,
                what => words.what,
                meanwhile => words.meanwhile,
                is_silent => problem.cause.kind == Kind::NoAnswer,
                is_gone => matches!(problem.cause.kind, Kind::Gone | Kind::Forbidden),
            }
        });
        let source = source(link);
        let opened = self
            .state
            .opened
            .get(name)
            .map(|&opened| self.moment(opened));
        let lead = match opened {
            Some((day, mut vars)) => {
                vars["source"] = json!(source);
                let is_today = Some(day) == self.today();
                self.text_with(
                    if is_today {
                        "calendars.one.today"
                    } else {
                        "calendars.one.day"
                    },
                    vars,
                )
            }
            None => self.text_with("calendars.one.new", json!({ "source": source })),
        };
        let screens = setup.settings.screens.iter().filter(|screen| {
            let its = setup.screen(&screen.id);
            its.is_some_and(|(screen, manifest)| shows_calendar(screen, manifest, name))
        });
        let shown_by: Vec<_> = screens
            .map(|its| self.quoted(&self.title(&its.id)))
            .collect();
        let name = name.to_owned();
        let rename = Change::RenameCalendar {
            name: name.clone(),
            to: String::new(),
        };
        let mut disconnect = self.hidden(&Change::RemoveCalendar { name: name.clone() });
        disconnect.push(("from".to_owned(), from.to_owned()));
        let page = context! {
            from,
            back => plugin(from),
            title => self.title(from),
            name => &name,
            quoted => self.quoted(&name),
            lead,
            broken,
            events => self.event_rows(self.events_of(&name)),
            has_events => self.state.calendars.names.contains(&name),
            days => SHOWN_DAYS,
            hidden => self.hidden(&rename),
            disconnect,
            shown_by => shown_by.join(", "),
            answer => &said.answer,
            checked => said.checked,
        };
        Some(self.render("calendar.html", page))
    }
}
