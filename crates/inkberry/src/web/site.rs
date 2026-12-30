//! The site for phones: its routes, and what they read and ask for.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, RawQuery, Request, State as Of};
use axum::http::header::{
    ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_TYPE, COOKIE, HeaderMap, HeaderValue,
    SET_COOKIE,
};
use axum::http::{StatusCode, Uri};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{AppendHeaders, Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use inkberry_core::app::{Event, Feed, Now, Setup, feeds, lacks_data};
use inkberry_core::change::{Edit, Refusal};
use inkberry_core::data::{Calendars, Shared};
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::{self, Screen, Settings};
use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::json;
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::auth::{Auth, Phone};
use super::live::{self, Inks, Input, Live, lock, soften};
use super::pages::calendars::Trials;
use super::pages::form::{self, Form};
use super::pages::{self, Visit};
use super::{Connection, whole};
use crate::fetch::ical::{Fault, Trial};
use crate::fetch::places::Found;
use crate::plugins::{Plugin, Refused};
use crate::problems::{Kind, Problem, Topic};
use crate::release::Version;
use crate::run::{Draft, Subject};

/// Pairs of address and content, as they stand below `pages`.
macro_rules! files {
    ($($path:literal)*) => {
        &[$((concat!("/", $path), include_bytes!(concat!("../../pages/", $path)))),*]
    };
}

/// The files of all pages, which show nothing private.
const FILES: &[(&str, &[u8])] = files![
    "css/site.css" "css/form.css" "css/parts.css" "css/shelf.css" "css/ask.css" "css/why.css"
    "css/still.css" "css/places.css" "css/refused.css" "css/panel.css" "css/home.css" "css/in.css"
    "css/plugin.css" "css/calendar.css" "css/broken.css" "css/schedule.css" "css/settings.css" "css/glance.css"
    "js/room.js" "js/site.js" "js/day.js" "js/form.js" "js/hours.js" "js/sheets.js" "js/panel.js"
    "js/panel-parts.js" "js/fly.js" "js/in.js" "js/plugin.js" "js/schedule.js" "js/buttons.js" "js/link.js"
    "live.js" "fonts/onest.woff2" "fonts/sofia.woff2" "img/plaster.webp" "img/sun.svg"
    "img/gold.svg" "img/moon.svg" "img/icon.svg" "img/code.svg" "img/units-c-en.png"
    "img/units-c-ru.png" "img/units-f-en.png" "img/units-f-ru.png"
];
/// Short, because a new version of the program brings new files.
const KEEP: HeaderValue = HeaderValue::from_static("max-age=600");
const PROBLEMS: &str = "/settings/problems";
const JSON: &str = "application/json";
/// Between two looks at what has a problem.
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// The page that names the version, and how long it waits for the newest one.
const ABOUT: &str = "settings/about";
const NEWEST_LIMIT: Duration = Duration::from_secs(3);
/// Holds the token of a phone.
const COOKIE_NAME: &str = "inkberry";
/// How long a phone stays signed in after its last visit, in seconds: 400 days, the most that
/// browsers allow.
pub(super) const STAYS: u32 = 400 * 24 * 60 * 60;

/// What the pages read. The loop and the keeper write it.
#[derive(Clone)]
pub struct State {
    pub setup: Setup,
    /// By their ids; also those that no screen uses.
    pub plugins: Arc<BTreeMap<String, Plugin>>,
    pub problems: Vec<Problem>,
    /// The board's address with its port, if it has a network, and its name.
    pub door: (Option<String>, String),
    /// Whether the clock is set.
    pub clock: bool,
    /// As `App::by_hand` says it.
    pub by_hand: Option<Option<Duration>>,
    /// The copied plugins that cannot be used.
    pub refused: Vec<Refused>,
    /// What the maker calls the panel.
    pub panel_name: String,
    /// What the loop has of the user's calendars, without what is over.
    pub calendars: Arc<Calendars>,
    /// When each of them last opened, by its name.
    pub opened: BTreeMap<String, Timestamp>,
}

impl State {
    /// Whether a plugin has a picture now. If not, the loop need not be asked for one.
    pub fn draws(&self, id: &str) -> bool {
        let its = self.setup.screen(id);
        let draws = its.is_some_and(|(screen, manifest)| !self.lacks_calendars(screen, manifest));
        draws && !self.is_stopped(id)
    }

    /// Whether a plugin shows nothing but events, and no calendar is connected.
    pub fn lacks_calendars(&self, screen: &Screen, manifest: &Manifest) -> bool {
        let settings = &self.setup.settings;
        manifest.uses.contains(&Shared::Calendars)
            && settings.calendars.is_empty()
            && feeds(settings, screen, manifest).is_empty()
    }

    /// Whether the schedule passes over a plugin because it cannot be drawn.
    pub fn is_stopped(&self, id: &str) -> bool {
        let Some((screen, manifest)) = self.setup.screen(id) else {
            return true;
        };
        let has = |is: &dyn Fn(&Problem) -> bool| self.problems.iter().any(is);
        let feeds = feeds(&self.setup.settings, screen, manifest).into_iter();
        let feeds: Vec<_> = feeds.map(|(feed, _)| feed).collect();
        has(&|its| its.topic == Topic::Screen(id.to_owned()) && its.cause.kind != Kind::Setting)
            || lacks_data(&feeds, |feed| match feed {
                Feed::Calendars => self.setup.settings.calendars.iter().all(|calendar| {
                    let topic = Topic::Calendar(calendar.name.clone());
                    !self.opened.contains_key(&calendar.name) && has(&|its| its.topic == topic)
                }),
                _ => has(&|its| its.topic == Topic::Data(feed.clone()) && its.kept.is_none()),
            })
    }
}

/// What a change has done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// The id of a new one.
    pub screen: Option<String>,
    /// Whether the picture on the panel changes. None if that was not known in time.
    pub draws: Option<bool>,
}

/// Gives a result to the page that waits for it. It must not wait.
pub type Answer<T> = Box<dyn FnOnce(T) + Send>;
type Link<A> = Box<dyn Fn(A) + Send + Sync>;

/// What a search for places finds.
pub type Search = Result<Vec<Found>, String>;

/// What the pages ask for. Each returns at once: the server has only one thread.
pub struct Links {
    pub now: Box<dyn Fn() -> Now + Send + Sync>,
    pub send: Link<Event>,
    /// Answers after `State` has the change.
    pub change: Link<(Edit, Answer<Result<Saved, Refusal>>)>,
    pub draw: Link<Draft>,
    /// Looks for places with this name, in this language.
    pub find: Link<(String, String, Answer<Search>)>,
    /// Looks for where the board is, by its address in the internet, as `whereabouts::find` does. The
    /// language is that of the names. Only a person who presses the button asks for it.
    pub locate: Link<(String, Answer<Search>)>,
    /// All phones, after a change that is worth saving.
    pub phones: Link<Vec<Phone>>,
    pub set_clock: Link<Timestamp>,
    /// Reads the folders of the plugins again. Answers after `State` has them.
    pub again: Link<Answer<()>>,
    /// The latest version that is out, if that is known.
    pub newest: Link<Answer<Option<Version>>>,
    /// Has the keeper save again what it could not.
    pub save_again: Box<dyn Fn() + Send + Sync>,
    /// Opens a link of a calendar once, as `ical::try_link` does. Nothing is saved.
    pub try_link: Link<(settings::Link, Answer<Result<Trial, Fault>>)>,
}

/// What every route has.
pub(super) struct Site {
    pub state: Arc<Mutex<State>>,
    live: Arc<Mutex<Live>>,
    pub auth: Arc<Mutex<Auth>>,
    pub links: Links,
    /// When somebody last had the problems checked, on the clock of `Now::steady`.
    checked: Mutex<Option<Duration>>,
    pub trials: Mutex<Trials>,
}

/// Goes into `for_phones`.
pub fn router(
    state: Arc<Mutex<State>>,
    live: Arc<Mutex<Live>>,
    auth: Arc<Mutex<Auth>>,
    links: Links,
) -> Router {
    let site = Arc::new(Site {
        state,
        live: live.clone(),
        auth,
        links,
        checked: Mutex::new(None),
        trials: Mutex::default(),
    });
    let own = site.clone();
    let send = move |input: Input| (own.links.send)(input.into());
    let private = Router::new()
        .route("/", get(page))
        .route("/{*path}", get(page).post(posted))
        .route("/change", post(change))
        .route("/preview", get(preview).post(preview))
        .route("/tiles/{id}", get(tile))
        .route("/samples/{plugin}", get(sample))
        .route("/clock", post(set_clock))
        .route("/problems/again", post(check_again))
        .route("/phones/remove", post(remove_phone))
        .route("/phones/remove-others", post(remove_other_phones))
        .merge(pages::routes())
        .with_state(site.clone())
        .merge(live::routes(live, Inks::Soft, send))
        .layer(from_fn(whole))
        .layer(from_fn_with_state(site.clone(), signed_in));
    let files = FILES
        .iter()
        .fold(Router::new(), |router, &(address, content)| {
            let kind = HeaderValue::from_static(kind(address));
            let headers = [(CONTENT_TYPE, kind), (CACHE_CONTROL, KEEP)];
            router.route(address, get(async move || (headers, content)))
        });
    let open = files.merge(pages::open_routes());
    open.with_state(site).merge(private)
}

fn kind(address: &str) -> &'static str {
    match address.rsplit('.').next() {
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("woff2") => "font/woff2",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => "image/png",
    }
}

/// Looks at the cookie, before anything else of a request is read.
async fn signed_in(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(phone) = site.phone(request.headers()) else {
        let visit = site.stranger(request.headers(), request.uri(), connection.from);
        return (StatusCode::UNAUTHORIZED, Html(pages::sign_in(&visit))).into_response();
    };
    request.extensions_mut().insert(phone);
    next.run(request).await
}

async fn page(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    Extension(phone): Extension<Phone>,
    path: Option<Path<String>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let path = path.map_or_else(String::new, |Path(path)| path);
    let mut visit = site.visit(Some(phone), &headers, &uri, path);
    visit.code = lock(&site.auth).valid(visit.now.steady, connection.from);
    if let Some(address) = pages::leads(&visit) {
        return Redirect::to(&address).into_response();
    }
    // With the first page the cookie starts anew.
    let again = token(&headers).filter(|_| visit.path.is_empty());
    let again = again.map(|token| AppendHeaders([(SET_COOKIE, cookie(token, STAYS))]));
    (again, site.show(visit).await).into_response()
}

/// Reads the folders of the plugins again. Any other address of a plugin gets its form, which goes
/// to the search for a place and comes back, and every page with that search can be asked for the
/// place of the board. Nothing of it is saved.
async fn posted(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    Path(path): Path<String>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    if path == "plugins/again" {
        let (answer, answered) = oneshot::channel();
        (site.links.again)(Box::new(|()| {
            let _ = answer.send(()); // the phone may have gone
        }));
        let _ = answered.await; // without an answer the page shows what is known
        return Redirect::to("/plugins?again").into_response();
    }
    let is_plugin = path.starts_with("plugins/");
    let mut visit = site.visit(Some(phone), &headers, &uri, path);
    visit.carried = Some(Form::parse(&body));
    if !is_plugin && !visit.locates() {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    site.show(visit).await
}

async fn change(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    // A script that stays on its page.
    let is_script = headers.get(ACCEPT).is_some_and(|kind| kind == JSON);
    let form = Form::parse(&body);
    let today = site.today();
    let edit = form::read(&form, &lock(&site.state), today);
    let refusal = match edit {
        Err(refusal) => refusal,
        Ok(edit) => {
            let change = edit.change.clone();
            match site.save(edit).await {
                Ok(saved) if is_script => {
                    let draws = json!({ "draws": saved.draws });
                    return ([(CONTENT_TYPE, JSON)], draws.to_string()).into_response();
                }
                Ok(saved) => return Redirect::to(&form.next(&change, &saved)).into_response(),
                Err(refusal) => refusal,
            }
        }
    };
    let status = status(&refusal);
    let mut visit = site.visit(Some(phone), &headers, &uri, String::new());
    visit.refuse(form, refusal);
    if is_script {
        return (status, pages::sentence(&visit)).into_response();
    }
    (status, Html(pages::again(&visit))).into_response()
}

pub(super) fn status(refusal: &Refusal) -> StatusCode {
    match refusal {
        Refusal::Changed => StatusCode::CONFLICT,
        Refusal::Wrong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
        Refusal::NotSaved(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// The fields of a form, in the body or, for a picture in a page, in the address. Saves nothing.
async fn preview(
    Of(site): Of<Arc<Site>>,
    RawQuery(query): RawQuery,
    body: Bytes,
) -> Result<Response, StatusCode> {
    let form = match query.filter(|_| body.is_empty()) {
        Some(query) => Form::parse(query.as_bytes()),
        None => Form::parse(&body),
    };
    let on_panel = lock(&site.live).status.screen.clone();
    let today = site.today();
    let proposed = form::propose(&form, &lock(&site.state), today, on_panel);
    let (settings, screen) = proposed.map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    let screen = screen.ok_or(StatusCode::NOT_FOUND)?;
    let of = Subject::Screen(screen);
    if body.is_empty() {
        return site.image(of, Some(settings)).await;
    }
    site.picture(|answer| Draft {
        settings: Some(Box::new(settings)),
        of,
        answer,
    })
    .await
}

async fn tile(Of(site): Of<Arc<Site>>, Path(screen): Path<String>) -> Result<Response, StatusCode> {
    {
        let state = lock(&site.state);
        if state.setup.screen(&screen).is_none() {
            return Err(StatusCode::NOT_FOUND);
        }
        if !state.draws(&screen) {
            return Ok(blank(&state));
        }
    }
    site.image(Subject::Screen(screen), None).await
}

/// A plugin by its first sample, whether or not it is in the list. With `?lang=` in another language
/// than that of the panel.
async fn sample(
    Of(site): Of<Arc<Site>>,
    Path(plugin): Path<String>,
    uri: Uri,
) -> Result<Response, StatusCode> {
    let settings = {
        let state = lock(&site.state);
        if !state.plugins.contains_key(&plugin) {
            return Err(StatusCode::NOT_FOUND);
        }
        let query = Form::parse(uri.query().unwrap_or_default().as_bytes());
        let lang = query.get("lang").filter(|lang| pages::is_language(lang));
        lang.map(|lang| {
            let mut settings = Box::new(state.setup.settings.clone());
            settings.lang = Some(lang.to_owned());
            settings
        })
    };
    site.picture(|answer| Draft {
        settings,
        of: Subject::Sample(plugin),
        answer,
    })
    .await
}

/// `now`: the phone's time in milliseconds since 1970. With `?page` it comes from a button and not
/// from a script, and the answer is the page with the problems.
async fn set_clock(Of(site): Of<Arc<Site>>, uri: Uri, body: Bytes) -> Response {
    let form = Form::parse(&body);
    let now = form.get("now").and_then(|now| now.parse().ok());
    let is_page = uri.query() == Some("page");
    match now.map(Timestamp::from_millisecond) {
        Some(Ok(now)) => (site.links.set_clock)(now),
        _ if is_page => {}
        _ => return StatusCode::BAD_REQUEST.into_response(),
    }
    match is_page {
        true => Redirect::to(PROBLEMS).into_response(),
        false => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Renews the data that have a problem and saves what could not be saved, at most once a minute.
async fn check_again(Of(site): Of<Arc<Site>>) -> Redirect {
    let now = (site.links.now)().steady;
    let last = lock(&site.checked).replace(now);
    if last.is_some_and(|last| now.saturating_sub(last) < CHECK_EVERY) {
        *lock(&site.checked) = last;
        return Redirect::to(PROBLEMS);
    }
    let problems = lock(&site.state).problems.clone();
    let feeds = problems.iter().filter_map(|problem| match &problem.topic {
        Topic::Data(feed) => Some(feed.clone()),
        Topic::Calendar(_) => Some(Feed::Calendars),
        _ => None,
    });
    for feed in feeds.collect::<BTreeSet<_>>() {
        (site.links.send)(Event::Renew(feed));
    }
    if problems.iter().any(|its| its.topic == Topic::Saving) {
        (site.links.save_again)();
    }
    Redirect::to(PROBLEMS)
}

/// `phone`: the number of the one that is signed out.
async fn remove_phone(
    Of(site): Of<Arc<Site>>,
    Extension(own): Extension<Phone>,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    let Some(id) = form.get("phone").and_then(|id| id.parse().ok()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    site.change_phones(|auth| auth.remove(id));
    match id == own.id {
        true => ([(SET_COOKIE, cookie("", 0))], Redirect::to("/")).into_response(),
        false => Redirect::to(pages::PHONES).into_response(),
    }
}

async fn remove_other_phones(
    Of(site): Of<Arc<Site>>,
    Extension(own): Extension<Phone>,
) -> Redirect {
    site.change_phones(|auth| auth.remove_others(own.id));
    Redirect::to(pages::PHONES)
}

impl Site {
    pub async fn save(&self, edit: Edit) -> Result<Saved, Refusal> {
        let (answer, answered) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (self.links.change)((edit, answer));
        let nobody = Refusal::NotSaved("nobody has answered".to_owned());
        answered.await.unwrap_or(Err(nobody))
    }

    /// Looks for places first, if the page wants some.
    async fn show(&self, mut visit: Visit) -> Response {
        let nobody = || Err("nobody has looked".to_owned());
        if visit.locates() {
            let (answer, found) = oneshot::channel();
            let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
            (self.links.locate)((visit.lang.clone(), answer));
            visit.located = Some(found.await.unwrap_or_else(|_| nobody()));
        } else if let Some(text) = visit.searched() {
            let (answer, found) = oneshot::channel();
            let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
            (self.links.find)((text, visit.lang.clone(), answer));
            visit.found = Some(found.await.unwrap_or_else(|_| nobody()));
        }
        if visit.path == ABOUT {
            let (answer, version) = oneshot::channel();
            (self.links.newest)(Box::new(|version| {
                let _ = answer.send(version); // it may be too late
            }));
            let version = timeout(NEWEST_LIMIT, version).await;
            visit.newest = version.ok().and_then(Result::ok).flatten();
        }
        match pages::show(&visit) {
            Some(page) => Html(page).into_response(),
            None => (StatusCode::NOT_FOUND, Html(pages::missing(&visit))).into_response(),
        }
    }

    pub fn phone(&self, headers: &HeaderMap) -> Option<Phone> {
        let token = token(headers)?;
        let today = self.today();
        let mut auth = lock(&self.auth);
        let (phone, is_new_day) = auth.phone(token, today)?;
        if is_new_day {
            (self.links.phones)(auth.phones().to_vec());
        }
        Some(phone)
    }

    /// None: the clock is not set.
    pub fn today(&self) -> Option<Date> {
        let now = (self.links.now)().wall?;
        Some(lock(&self.state).setup.zone().to_datetime(now).date())
    }

    /// What a page can show, as it is now. `path` is the address without its first `/`.
    pub fn visit(
        &self,
        phone: Option<Phone>,
        headers: &HeaderMap,
        uri: &Uri,
        path: String,
    ) -> Visit {
        let state = lock(&self.state).clone();
        let (page, status) = {
            let live = lock(&self.live);
            (live.page.clone(), live.status.clone())
        };
        let accepted = headers.get(ACCEPT_LANGUAGE);
        let accepted = accepted.and_then(|langs| langs.to_str().ok());
        let query = Form::parse(uri.query().unwrap_or_default().as_bytes());
        // A stranger can change no settings, only the page that is open.
        let chosen = query.get("lang").filter(|_| phone.is_none());
        let chosen = chosen.filter(|lang| pages::is_language(lang));
        let usual = || pages::language(&state.setup.settings, accepted.unwrap_or_default());
        Visit {
            lang: chosen.map_or_else(usual, str::to_owned),
            state,
            page,
            status,
            phones: lock(&self.auth).phones().to_vec(),
            phone,
            code: None,
            now: (self.links.now)(),
            path,
            address: uri.path().to_owned(),
            query,
            found: None,
            located: None,
            refused: None,
            carried: None,
            newest: None,
        }
    }

    /// The visit of someone who is not signed in, from this address.
    pub fn stranger(&self, headers: &HeaderMap, uri: &Uri, from: IpAddr) -> Visit {
        let mut visit = self.visit(None, headers, uri, String::new());
        visit.code = lock(&self.auth).valid(visit.now.steady, from);
        visit
    }

    async fn picture(
        &self,
        draft: impl FnOnce(Answer<Result<Vec<u8>, String>>) -> Draft,
    ) -> Result<Response, StatusCode> {
        let (answer, drawn) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (self.links.draw)(draft(answer));
        let Ok(Ok(mut picture)) = drawn.await else {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        };
        if picture.is_empty() {
            return Ok(StatusCode::NO_CONTENT.into_response());
        }
        soften(&mut picture);
        Ok(([(CONTENT_TYPE, "image/png")], picture).into_response())
    }

    /// For an image of a page, which would look broken without content.
    async fn image(&self, of: Subject, settings: Option<Settings>) -> Result<Response, StatusCode> {
        let settings = settings.map(Box::new);
        let answer = |answer| Draft {
            settings,
            of,
            answer,
        };
        let picture = self.picture(answer).await?;
        if picture.status() != StatusCode::NO_CONTENT {
            return Ok(picture);
        }
        Ok(blank(&lock(&self.state)))
    }

    fn change_phones(&self, change: impl FnOnce(&mut Auth)) {
        let mut auth = lock(&self.auth);
        change(&mut auth);
        (self.links.phones)(auth.phones().to_vec());
    }
}

/// A sheet with nothing on it.
fn blank(state: &State) -> Response {
    let mut blank = live::blank(&state.setup.panel);
    soften(&mut blank);
    ([(CONTENT_TYPE, "image/png")], blank).into_response()
}

/// The token of a phone that has signed in once.
pub(super) fn token(headers: &HeaderMap) -> Option<&str> {
    let cookies = headers.get_all(COOKIE).iter();
    let cookies = cookies.filter_map(|cookies| cookies.to_str().ok());
    let mut cookies = cookies.flat_map(|cookies| cookies.split(';'));
    cookies.find_map(|cookie| {
        let (name, token) = cookie.trim().split_once('=')?;
        (name == COOKIE_NAME).then_some(token)
    })
}

/// For `Set-Cookie`. No script can read it, and other websites cannot use it for changes.
pub(super) fn cookie(token: &str, seconds: u32) -> String {
    format!("{COOKIE_NAME}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={seconds}")
}
