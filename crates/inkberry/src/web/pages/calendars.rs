//! The calendars of the user, below every plugin that shows events: connecting one by its link, and
//! the page of each. All plugins share one list. The plugin in the address, `from` in a form, says
//! where one came from and which way leads back.
//!
//! The forms with a link of a calendar, beside those of `form` and `sources`:
//!
//! - `/calendars/try`: `link` and, if it is a new one for a calendar, `replace`, its name
//! - `/calendars/add`: `tried`, the number of what was found; `name`; `in`, the id of each plugin
//!   that shall show it
//! - `/calendars/new-link`: `tried` and `replace`; also for a source that is no link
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
use inkberry_core::i18n::lower;
use inkberry_core::settings::{Calendar, Fingerprint, Link, Screen, Source};
use jiff::Timestamp;
use jiff::civil::Date;
use minijinja::context;
use minijinja::value::{Serde, Value};
use serde_json::json;
use tokio::sync::oneshot;
use tokio::time::sleep;

use super::form::Form;
use super::sources::{self, Attempt, Uploaded};
use super::{Visit, again, missing, words};
use crate::fetch::device::Stranger;
use crate::fetch::escape_all;
use crate::fetch::ical::{Fault, SHOWN_DAYS, Trial};
use crate::plugins::{LONGEST_NAME, cut};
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

/// What a phone can save, but has not yet.
pub(in crate::web) struct Waiting<T> {
    /// Its name in the form.
    pub number: String,
    /// The one that has sent it, and nobody else can save it.
    phone: u32,
    at: Duration,
    pub what: T,
}

/// A calendar that opens.
pub(super) struct Tried {
    pub source: Source,
    pub name: String,
    events: Vec<CalendarEvent>,
    /// The name of the calendar that gets the source, and what its change has seen.
    replaces: Option<(String, u64)>,
    /// That of the source. Without being saved it goes with this.
    file: Option<Uploaded>,
}

/// The last look at a saved calendar.
struct Checked {
    source: Source,
    at: Duration,
    /// None: it is still going on.
    result: Option<Result<(), Fault>>,
}

/// What the program has seen of calendars, on the clock of `Now::steady`.
#[derive(Default)]
pub struct Trials {
    tried: Vec<Waiting<Tried>>,
    /// Sign-ins, with their passwords.
    attempts: Vec<Waiting<Attempt>>,
    /// The certificates to which somebody has just agreed for a program.
    agreed: Vec<Waiting<Stranger>>,
    /// By the names of the calendars.
    checked: BTreeMap<String, Checked>,
}

impl<T> Waiting<T> {
    pub fn new(site: &Site, phone: u32, what: T) -> Waiting<T> {
        Waiting {
            number: hex(&random::<16>()),
            phone,
            at: (site.links.now)().steady,
            what,
        }
    }
}

impl Trials {
    fn tried(&mut self) -> &mut Vec<Waiting<Tried>> {
        &mut self.tried
    }

    pub(in crate::web) fn attempts(&mut self) -> &mut Vec<Waiting<Attempt>> {
        &mut self.attempts
    }

    pub(in crate::web) fn agreed(&mut self) -> &mut Vec<Waiting<Stranger>> {
        &mut self.agreed
    }

    /// The certificate of this site to which this one has agreed last.
    pub(in crate::web) fn agreed_by(
        &mut self,
        phone: u32,
        site: &str,
        now: Duration,
    ) -> Option<Fingerprint> {
        forget_old(&mut self.agreed, now);
        let mut agreed = self.agreed.iter().rev();
        let its = agreed.find(|its| its.phone == phone && its.what.site.name() == site)?;
        Some(its.what.fingerprint)
    }

    fn forget_old(&mut self, now: Duration) {
        forget_old(&mut self.tried, now);
        forget_old(&mut self.attempts, now);
        forget_old(&mut self.agreed, now);
    }

    /// What came of the last look, or None after noting that a new one begins.
    fn check(&mut self, name: &str, source: &Source, now: Duration) -> Option<Checked> {
        self.checked
            .retain(|_, its| now.saturating_sub(its.at) < CHECK_EVERY);
        if let Some(Checked {
            source: old,
            at,
            result,
        }) = self.checked.get(name)
            && old == source
        {
            let source = source.clone();
            return Some(Checked {
                source,
                at: *at,
                result: *result,
            });
        }
        let begun = Checked {
            source: source.clone(),
            at: now,
            result: None,
        };
        self.checked.insert(name.to_owned(), begun);
        None
    }
}

fn forget_old<T>(all: &mut Vec<Waiting<T>>, now: Duration) {
    all.retain(|its| now.saturating_sub(its.at) < KEEP);
}

/// Until its time is over, although nobody opens a page then: it can have a password, or a file on
/// the card.
pub(in crate::web) fn keep<T>(
    site: &Arc<Site>,
    list: fn(&mut Trials) -> &mut Vec<Waiting<T>>,
    one: Waiting<T>,
) {
    let mut trials = lock(&site.trials);
    let all = list(&mut trials);
    forget_old(all, one.at);
    all.push(one);
    let old = all.len().saturating_sub(MOST);
    all.drain(..old);
    let site = site.clone();
    tokio::spawn(async move {
        sleep(KEEP).await;
        let now = (site.links.now)().steady;
        lock(&site.trials).forget_old(now);
    });
}

pub(in crate::web) fn take<T>(
    all: &mut Vec<Waiting<T>>,
    number: &str,
    phone: u32,
    now: Duration,
) -> Option<Waiting<T>> {
    forget_old(all, now);
    let mut each = all.iter();
    let place = each.position(|its| its.number == number && its.phone == phone)?;
    Some(all.remove(place))
}

pub(super) fn routes() -> Router<Arc<Site>> {
    sources::routes()
        .route("/calendars/try", post(try_link))
        .route("/calendars/add", post(save))
        .route("/calendars/new-link", post(save))
        .route("/calendars/again", post(check_now))
}

/// The page of a calendar below a plugin.
pub(super) fn address(from: &str, name: &str) -> String {
    format!("{}/calendar?name={}", plugin(from), escape_all(name))
}

/// The page with the form for this kind of source, if that is not the one for a link.
fn source_address(from: &str, source: &Source) -> Option<String> {
    let page = match kind(source) {
        "link" => return None,
        "account" => "sign-in",
        kind => kind,
    };
    Some(format!("{}/calendars/add/{page}", plugin(from)))
}

/// As the keys of texts have it.
fn kind(source: &Source) -> &'static str {
    match source {
        Source::Link(_) => "link",
        Source::Account(_) => "account",
        Source::File(_) => "file",
        Source::Holidays(_) => "holidays",
    }
}

pub(super) fn plugin(from: &str) -> String {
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
        [
            "calendars",
            "add",
            source @ ("sign-in" | "file" | "holidays"),
        ] => visit.source_page(from, source),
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
pub(super) fn begin(
    site: &Site,
    phone: Phone,
    headers: &HeaderMap,
    uri: &Uri,
    mut form: Form,
) -> Result<(Form, Visit), Response> {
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

/// Why a link is not taken.
enum NotTaken {
    /// The name of the calendar that has it already.
    Connected(String),
    /// The key of the texts, and all that they may show of the link.
    Link(&'static str, String),
}

/// The link in what somebody has pasted. `replace`: the calendar that may have it already. Nothing is
/// asked.
fn read_link(
    pasted: &str,
    calendars: &[Calendar],
    replace: Option<&str>,
) -> Result<Link, NotTaken> {
    let link = advice::address(pasted).and_then(|link| Link::new(&link).ok());
    let link = link.ok_or_else(|| NotTaken::Link("no_address", String::new()))?;
    let mut all = calendars.iter();
    let same = all.find(|its| its.source.link() == Some(&link));
    if let Some(same) = same.filter(|same| replace != Some(&same.name)) {
        return Err(NotTaken::Connected(same.name.clone()));
    }
    match advice(&link, None) {
        Some(key) => Err(NotTaken::Link(key, host(&link).to_owned())),
        None => Ok(link),
    }
}

/// The key of the texts for a link that did not open.
fn unopened(link: &Link, fault: &Fault) -> &'static str {
    advice(link, Some(fault)).unwrap_or("no_answer")
}

/// Why a program does not get a calendar: the key of the texts, and a sentence or two.
pub(in crate::web) type Told = (&'static str, String);

/// Opens a link and shows what is there. Nothing is saved.
async fn try_link(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let (form, visit) = match begin(&site, phone, &headers, &uri, Form::parse(&body)) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let (from, replace) = (form.get("from").unwrap_or_default(), form.get("replace"));
    let refuse = |answer| {
        let page = visit.link_page(from, replace, answer);
        (StatusCode::UNPROCESSABLE_ENTITY, Html(page)).into_response()
    };
    let calendars = &visit.state.setup.settings.calendars;
    let link = match read_link(form.get("link").unwrap_or_default(), calendars, replace) {
        Ok(link) => link,
        Err(NotTaken::Connected(name)) => return refuse(visit.connected(from, &name)),
        Err(NotTaken::Link(key, host)) => return refuse(visit.answer(key, from, &host, None)),
    };
    let source = Source::Link(link.clone());
    match look(&site, &visit, id, (from, replace), source, None).await {
        Ok(page) => Html(page).into_response(),
        Err(fault) => {
            let key = unopened(&link, &fault);
            refuse(visit.answer(key, from, host(&link), Some(fault)))
        }
    }
}

/// Opens a calendar and keeps it for the page that shows what is there. With a name that page
/// replaces the source of this calendar.
pub(super) async fn look(
    site: &Arc<Site>,
    visit: &Visit,
    phone: u32,
    (from, replace): (&str, Option<&str>),
    source: Source,
    file: Option<Uploaded>,
) -> Result<String, Fault> {
    let trial = open(site, &source).await?;
    let replaces = replace.map(|name| {
        let change = Change::RemoveCalendar {
            name: name.to_owned(),
        };
        (name.to_owned(), change.seen(&visit.state.setup.settings))
    });
    let mut events = trial.events;
    events.truncate(EVENTS);
    let proposed = visit.proposed(&source, trial.name, file.as_ref());
    let tried = Tried {
        source,
        name: proposed,
        events,
        replaces,
        file,
    };
    let tried = Waiting::new(site, phone, tried);
    let page = visit.found(from, &tried);
    keep(site, Trials::tried, tried);
    Ok(page)
}

pub(in crate::web) async fn open(site: &Site, source: &Source) -> Result<Trial, Fault> {
    let (answer, tried) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.try_calendar)((source.clone(), answer));
    tried.await.unwrap_or(Err(Fault::NoAnswer))
}

/// Saves what was found: a new calendar, or a new source of one.
async fn save(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let (form, mut visit) = match begin(&site, phone, &headers, &uri, Form::parse(&body)) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let from = form.get("from").unwrap_or_default().to_owned();
    let replace = form.get("replace").map(str::to_owned);
    let number = form.get("tried").unwrap_or_default();
    let now = (site.links.now)().steady;
    let tried = take(&mut lock(&site.trials).tried, number, id, now);
    let tried = tried.filter(|its| {
        let replaces = its.what.replaces.as_ref();
        replaces.map(|(name, _)| name) == replace.as_ref()
    });
    let Some(mut tried) = tried else {
        let answer = visit.answer("old", &from, "", None);
        let page = visit.link_page(&from, replace.as_deref(), answer);
        return (StatusCode::UNPROCESSABLE_ENTITY, Html(page)).into_response();
    };
    let name = replace.as_deref().or(form.get("name"));
    let change = Change::Calendar {
        calendar: Calendar {
            name: name.unwrap_or_default().to_owned(),
            source: tried.what.source.clone(),
        },
        replaces: replace.is_some(),
        shown_by: form.all("in").map(str::to_owned).collect(),
    };
    let seen = match &tried.what.replaces {
        Some((_, seen)) => *seen,
        None => change.seen(&visit.state.setup.settings),
    };
    let edit = Edit {
        change: change.clone(),
        seen,
    };
    let saving = {
        let site = site.clone();
        async move { site.save(edit).await }
    };
    let (saved, file) = save_with(tried.what.file.take(), saving).await;
    tried.what.file = file;
    match saved {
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
            if let Some((_, seen)) = &mut tried.what.replaces {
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
            keep(&site, Trials::tried, tried);
            (status, Html(page)).into_response()
        }
    }
}

/// Saves the calendar of a file. It goes on if who asks for it goes: the file has to stay once the
/// settings name it.
pub(in crate::web) async fn save_with<T, E>(
    mut file: Option<Uploaded>,
    saving: impl Future<Output = Result<T, E>> + Send + 'static,
) -> (Result<T, E>, Option<Uploaded>)
where
    T: Send + 'static,
    E: Send + 'static,
{
    let saving = tokio::spawn(async move {
        let saved = saving.await;
        if let (Ok(_), Some(file)) = (&saved, &mut file) {
            file.stays();
        }
        (saved, file)
    });
    saving.await.expect("nobody stops it")
}

/// The button "Check now".
async fn check_now(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let (form, mut visit) = match begin(&site, phone, &headers, &uri, Form::parse(&body)) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let from = form.get("from").unwrap_or_default();
    let name = form.get("name").unwrap_or_default();
    let calendar = visit.state.setup.settings.calendar(name).cloned();
    let Some(Calendar { source, .. }) = calendar else {
        return Redirect::to(&plugin(from)).into_response();
    };
    let (result, _) = check(&site, &mut visit, name, &source).await;
    let checked = result.map(|result| result.is_ok());
    let said = Said {
        checked,
        ..Said::default()
    };
    let page = visit.calendar(from, name, &said);
    Html(page.unwrap_or_else(|| missing(&visit))).into_response()
}

/// Opens a saved calendar now, at most once a minute. None: somebody else's look is still going on.
/// Also says whether the events come anew.
pub(in crate::web) async fn check(
    site: &Site,
    visit: &mut Visit,
    name: &str,
    source: &Source,
) -> (Option<Result<(), Fault>>, bool) {
    let last = lock(&site.trials).check(name, source, (site.links.now)().steady);
    let (result, renews) = match last {
        Some(last) => (last.result, false),
        None => {
            let result = open(site, source).await.map(|_| ());
            if let Some(checked) = lock(&site.trials).checked.get_mut(name) {
                checked.result = Some(result);
            }
            if result.is_ok() {
                (site.links.send)(Event::Renew(Feed::Calendars));
            }
            (Some(result), result.is_ok())
        }
    };
    match result {
        Some(Ok(())) => works(site, visit, name),
        Some(Err(fault)) => fails(site, visit, name, fault),
        None => {}
    }
    (result, renews)
}

/// Its problem is over. The loop says the same as soon as it has fetched the events.
pub(in crate::web) fn works(site: &Site, visit: &mut Visit, name: &str) {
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
    pub(in crate::web) fn has_events(&self, id: &str) -> bool {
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
        let rows = settings.calendars.iter().map(|Calendar { name, source }| {
            let problem = self.calendar_problem(name);
            let is_broken = problem.is_some();
            let next = self.events_of(name).next().map(|event| self.next(event));
            context! {
                name,
                source => self.origin(source),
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
        self.list(names)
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

    /// The day on which it begins, or today if it has begun.
    fn event_day(&self, event: &CalendarEvent) -> String {
        let today = self.today();
        self.day_name(today.map_or(event.first, |today| event.first.max(today)))
    }

    /// "Today", or "Wed 30". A month later its name stands there, too.
    fn day_name(&self, day: Date) -> String {
        let today = self.today();
        if today == Some(day) {
            return self.text("event.today");
        }
        let formats = self.formats();
        match today.is_none_or(|today| (day - today).get_days() >= 28) {
            true => formats.weekday_day_month(day),
            false => formats.weekday_day(day),
        }
    }

    /// When it begins, or until when it goes on if it has begun on another day.
    fn event_time(&self, event: &CalendarEvent) -> Option<String> {
        let clock = |time: Timestamp| {
            let time = self.state.setup.zone().to_datetime(time);
            self.time_of_day(time.time())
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
            day = lower(&day, &self.lang);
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

    /// The same for a program, with the last day of those that go on for several.
    pub(in crate::web) fn events_told<'a>(
        &self,
        events: impl Iterator<Item = &'a CalendarEvent>,
    ) -> Vec<serde_json::Value> {
        let events: Vec<_> = events.take(EVENTS).collect();
        let rows = self.event_rows(events.iter().copied()).into_iter();
        let told = rows.zip(events).map(|(row, event)| {
            let mut row = json!(row);
            if event.last > event.first {
                row["until"] = self.day_name(event.last).into();
            }
            row
        });
        told.collect()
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
        let date = self.formats().long_date(time.date());
        let clock = self.time_of_day(time.time());
        let vars = json!({ "date": date, "time": clock });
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
    pub(super) fn link_page(&self, from: &str, replace: Option<&str>, answer: Value) -> String {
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

    /// Why a calendar was not taken, and what helps. `host` is the site, or the name of a file.
    pub(super) fn answer(&self, key: &str, from: &str, host: &str, fault: Option<Fault>) -> Value {
        let guide = match key {
            "google" | "google_public" => Some("/google"),
            "outlook" => Some("/outlook"),
            "icloud" => Some("/icloud"),
            "forbidden" => Some("/sign-in"),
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
                name => self.text(if key == "forbidden" { "calendars.sign_in.act" } else { "calendars.no.where" }),
            }),
        }
    }

    /// Why a program does not get a calendar. `host`: as for `answer`.
    pub(in crate::web) fn untaken(&self, key: &'static str, host: &str) -> Told {
        self.told(key, &json!({ "host": host }))
    }

    fn told(&self, key: &'static str, vars: &serde_json::Value) -> Told {
        let text = |part: &str| self.text_with(&format!("calendars.no.{key}.{part}"), vars.clone());
        (key, format!("{}. {}", text("title"), text("text")))
    }

    /// The calendar behind the link that a program sends, before it is saved. `replace`: the one that
    /// gets it.
    pub(in crate::web) async fn open_link(
        &self,
        site: &Site,
        pasted: &str,
        replace: Option<&str>,
    ) -> Result<(Source, Trial), Told> {
        let calendars = &self.state.setup.settings.calendars;
        let link = read_link(pasted, calendars, replace).map_err(|no| match no {
            NotTaken::Connected(name) => {
                self.told("connected", &json!({ "name": self.quoted(&name) }))
            }
            NotTaken::Link(key, host) => self.untaken(key, &host),
        })?;
        let source = Source::Link(link.clone());
        let trial = open(site, &source).await;
        let trial = trial.map_err(|fault| self.untaken(unopened(&link, &fault), host(&link)))?;
        Ok((source, trial))
    }

    /// What a new calendar is called until somebody gives it another name. `own`: what it calls itself.
    pub(in crate::web) fn proposed(
        &self,
        source: &Source,
        own: Option<String>,
        file: Option<&Uploaded>,
    ) -> String {
        let name = match source {
            Source::Holidays(_) => Some(self.text("calendars.sources.holidays.name")),
            _ => own.or_else(|| file?.title()),
        };
        name.unwrap_or_else(|| self.origin(source))
    }

    /// All calendars, for a program. Made key by key: a `Calendar` would write its link.
    pub(in crate::web) fn calendars_told(&self) -> Vec<serde_json::Value> {
        let calendars = self.state.setup.settings.calendars.iter();
        let calendars = calendars.map(|Calendar { name, source }| {
            let mut its = json!({
                "name": name,
                "kind": kind(source),
                "source": self.origin(source),
                "opened": self.state.opened.get(name),
                "shown_by": self.shows(name).map(|screen| &screen.id).collect::<Vec<_>>(),
                "events": self.events_told(self.events_of(name)),
            });
            if let Some(problem) = self.calendar_trouble(name) {
                its["problem"] = problem.into();
            }
            if let Source::Holidays(days) = source {
                its["holidays"] = json!({
                    "country": days.country,
                    "region": sources::region_id(&days.region, &days.group),
                    "school": days.school,
                });
            }
            its
        });
        calendars.collect()
    }

    /// Why a calendar does not open, for a program, and what gives it back.
    pub(in crate::web) fn calendar_trouble(&self, name: &str) -> Option<String> {
        let problem = self.calendar_problem(name)?;
        let what = words::problem(problem, &self.state, &self.lang).what;
        let source = &self.state.setup.settings.calendar(name)?.source;
        let helps = match (source, problem.cause.kind) {
            (Source::Account(_), Kind::Forbidden) => {
                " Its password has probably changed. Ask the person for the new one. POST \
                 /api/calendars/account with `sign_in` takes it, and then `choose` saves it."
            }
            (Source::Link(_), Kind::Forbidden | Kind::Gone) => {
                " Ask the person for a new link. POST /api/calendars with `replaces` takes it."
            }
            _ => "",
        };
        Some(what + helps)
    }

    /// The plugins that show a calendar.
    fn shows(&self, name: &str) -> impl Iterator<Item = &Screen> {
        let setup = &self.state.setup;
        setup.settings.screens.iter().filter(move |screen| {
            let its = setup.screen(&screen.id);
            its.is_some_and(|(screen, manifest)| shows_calendar(screen, manifest, name))
        })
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

    /// What is in a calendar, before it is saved.
    fn found(&self, from: &str, tried: &Waiting<Tried>) -> String {
        let (number, tried) = (&tried.number, &tried.what);
        let settings = &self.state.setup.settings;
        let replaces = tried.replaces.as_ref().map(|(name, _)| name);
        let screens = self.choosing();
        let form = self.refused.as_ref().map(|(form, _)| form);
        let mut typed = form.map(Form::by_name);
        if let Some(typed) = &mut typed {
            typed.entry("in").or_default(); // no box is ticked
        }
        let old = replaces.and_then(|name| settings.calendar(name));
        let drawn = old.map(|old| {
            context! { theirs => self.origin(&old.source), yours => self.origin(&tried.source) }
        });
        let name = replaces.map(|name| self.quoted(name));
        let page = context! {
            from,
            back => match (source_address(from, &tried.source), replaces) {
                (Some(page), Some(name)) => format!("{page}?replace={}", escape_all(name)),
                (Some(page), None) => page,
                (None, Some(name)) => address(from, name),
                (None, None) => format!("{}/calendars/add", plugin(from)),
            },
            kind => kind(&tried.source),
            number,
            replaces,
            name,
            was_broken => replaces.is_some_and(|name| self.calendar_problem(name).is_some()),
            proposed => self.free_name(&tried.name, &[]),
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

    /// The plugins that show chosen calendars, not all. They are asked about a new one.
    pub(super) fn choosing(&self) -> Vec<Value> {
        let ids = self.choosers();
        ids.map(|id| context! { id, title => self.title(id) })
            .collect()
    }

    /// Their ids.
    pub(in crate::web) fn choosers(&self) -> impl Iterator<Item = &String> {
        let screens = self.state.setup.settings.screens.iter().filter(|screen| {
            let its = self.state.setup.screen(&screen.id);
            its.is_some_and(|(screen, manifest)| !manifest.calendars(&screen.settings).is_empty())
        });
        screens.map(|screen| &screen.id)
    }

    /// Whose it is, for a person.
    fn origin(&self, its: &Source) -> String {
        match its {
            Source::Link(link) => source(link).to_owned(),
            Source::Account(its) => source(&its.address).to_owned(),
            Source::File(_) => self.text("calendars.sources.file.name"),
            Source::Holidays(its) => self.country(&its.country),
        }
    }

    /// The name, or with a number if a calendar or one of the `others` has it already.
    pub(in crate::web) fn free_name(&self, name: &str, others: &[String]) -> String {
        let later = (2..).map(|number| {
            let number = format!(" {number}");
            cut(name, LONGEST_NAME - number.len()) + &number
        });
        let mut names = iter::once(cut(name, LONGEST_NAME)).chain(later);
        let settings = &self.state.setup.settings;
        let is_free = |name: &String| settings.calendar(name).is_none() && !others.contains(name);
        names.find(is_free).expect("the list has an end")
    }

    /// The page of one calendar.
    fn calendar(&self, from: &str, name: &str, said: &Said) -> Option<String> {
        let setup = &self.state.setup;
        let Calendar { source, .. } = setup.settings.calendar(name)?;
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
        let origin = self.origin(source);
        let opened = self
            .state
            .opened
            .get(name)
            .map(|&opened| self.moment(opened));
        let lead = match opened {
            _ if matches!(source, Source::File(_)) => self.text("calendars.one.file"),
            Some((day, mut vars)) => {
                vars["source"] = json!(origin);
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
            None => self.text_with("calendars.one.new", json!({ "source": origin })),
        };
        let shown_by = self
            .shows(name)
            .map(|its| self.quoted(&self.title(&its.id)));
        let shown_by: Vec<_> = shown_by.collect();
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
            kind => kind(source),
            // Where it gets another source, except a link.
            anew => match source {
                Source::Account(its) => {
                    source_address(from, source).map(|page| format!("{page}?account={}", escape_all(&its.id)))
                }
                _ => source_address(from, source)
                    .map(|page| format!("{page}?replace={}", escape_all(&name))),
            },
            events => self.event_rows(self.events_of(&name)),
            has_events => self.state.calendars.names.contains(&name),
            days => SHOWN_DAYS,
            hidden => self.hidden(&rename),
            disconnect,
            shown_by => self.list(shown_by),
            answer => &said.answer,
            checked => said.checked,
        };
        Some(self.render("calendar.html", page))
    }
}
