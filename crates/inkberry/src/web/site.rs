//! The site for phones: its routes, and what they read and ask for.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, RawQuery, Request, State as Of};
use axum::http::header::{
    ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, CONTENT_TYPE, COOKIE, HOST, HeaderMap, HeaderValue,
    REFERER, SET_COOKIE, USER_AGENT,
};
use axum::http::{StatusCode, Uri};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{AppendHeaders, Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use inkberry_core::Map;
use inkberry_core::app::{
    Command, Done, Event, Feed, Now, Obstacle, Setup, feeds, lacks_data, missing,
};
use inkberry_core::change::{Change, Edit, Refusal};
use inkberry_core::data::Calendars;
use inkberry_core::input::{self, Entry, Note};
use inkberry_core::settings::{self, Account, Settings};
use jiff::Timestamp;
use jiff::civil::Date;
use serde_json::json;
use tokio::sync::{Semaphore, oneshot};
use tokio::time::{sleep, timeout};

use super::auth::{Ask, Auth, Denied, Phone};
use super::live::{self, Inks, Input, Live, lock, soften};
use super::others::Checked;
use super::pages::calendars::Trials;
use super::pages::form::{self, Form};
use super::pages::{self, Visit};
use super::{Connection, api, others, uploads, whole};
use crate::fetch::caldav::{self, Unfound};
use crate::fetch::device::Stranger;
use crate::fetch::for_script;
use crate::fetch::holidays::Region;
use crate::fetch::ical::{Fault, Trial};
use crate::fetch::places::Found;
use crate::others::{Fault as NoPlugin, Look, News, Seen, Source, Staged, Wanted};
use crate::photos::{self, Held};
use crate::plugins::{Plugins, Refused};
use crate::problems::{Kind, Problem, Topic};
use crate::release::{Version, own_version};
use crate::run::{Draft, Subject, Word};
use crate::system::{PATIENCE, System, Wish};

/// Pairs of address and content, as they stand below `pages`.
macro_rules! files {
    ($($path:literal)*) => {
        &[$((concat!("/", $path), include_bytes!(concat!("../../pages/", $path)))),*]
    };
}

/// The files of all pages, which show nothing private.
const FILES: &[(&str, &[u8])] = files![
    "css/site.css" "css/form.css" "css/parts.css" "css/shelf.css" "css/ask.css" "css/why.css"
    "css/still.css" "css/places.css" "css/refused.css" "css/panel.css" "css/keys.css"
    "css/home.css" "css/in.css" "css/plugin.css" "css/calendar.css" "css/broken.css"
    "css/schedule.css" "css/week.css" "css/settings.css" "css/glance.css"
    "css/date.css" "css/ways.css" "css/note.css" "css/tasks.css" "css/photos.css" "css/place.css"
    "css/install.css" "css/steps.css"
    "js/room.js" "js/site.js" "js/day.js" "js/form.js" "js/hours.js" "js/sheets.js" "js/panel.js"
    "js/panel-parts.js" "js/fly.js" "js/in.js" "js/plugin.js" "js/needs.js" "js/schedule.js" "js/buttons.js" "js/link.js"
    "js/language.js" "js/tasks.js" "js/photos.js" "js/place.js" "js/install.js" "js/trust.js" "photo.js"
    "live.js" "fonts/onest.woff2" "fonts/sofia.woff2" "img/plaster.webp" "img/sun.svg"
    "img/gold.svg" "img/moon.svg" "img/icon.svg" "img/code.svg"
];
/// Short, because a new version of the program brings new files.
const KEEP: HeaderValue = HeaderValue::from_static("max-age=600");
const PROBLEMS: &str = "/settings/problems";
pub(super) const JSON: &str = "application/json";
/// Between two looks at what has a problem.
const CHECK_EVERY: Duration = Duration::from_secs(60);
/// The page that names the version, and how long it waits for the newest one.
const ABOUT: &str = "settings/about";
const NEWEST_LIMIT: Duration = Duration::from_secs(3);
/// The page that looks for the list and for new versions, and how long it waits for them.
const PLUGINS: &str = "plugins";
const LOOK_LIMIT: Duration = Duration::from_secs(3);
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
    pub plugins: Arc<Plugins>,
    /// Where the copied plugins come from, the refused ones as well, by the names of their folders.
    /// None: copied by hand.
    pub sources: BTreeMap<String, Option<Source>>,
    pub news: Arc<News>,
    pub problems: Vec<Problem>,
    /// The board's address with its port, if it has a network, and its name.
    pub door: (Option<String>, String),
    /// Whether the clock is set.
    pub clock: bool,
    /// As `App::by_hand` says it.
    pub by_hand: Option<Option<Duration>>,
    /// As `App::waits` says it.
    pub waits: bool,
    /// The copied plugins that cannot be used.
    pub refused: Vec<Refused>,
    /// What the maker calls the panel.
    pub panel_name: String,
    /// What the loop has of the user's calendars, without what is over.
    pub calendars: Arc<Calendars>,
    /// When each of them last opened, by its name.
    pub opened: BTreeMap<String, Timestamp>,
    /// Those of the screens, by their ids, with what people have typed.
    pub states: BTreeMap<String, Map>,
    /// The names of the photos on every screen that uses some, in the order of adding.
    pub photos: BTreeMap<String, Vec<String>>,
    /// The name of the photo that is due on each of them, as `App::photo` says it.
    pub due: BTreeMap<String, String>,
    /// The screens that have nothing to show now, as `App::rests` says it.
    pub resting: BTreeSet<String>,
    /// The screen whose message has the panel, and until when.
    pub taken_over: Option<(String, Timestamp)>,
    /// The folder with the photos, for `Photos::new`.
    pub data: PathBuf,
    /// If the board can be switched off from here.
    pub system: Option<System>,
}

impl State {
    /// Whether the program runs without its panel, see `Problem::lacks_panel`.
    pub fn lacks_panel(&self) -> bool {
        self.problems.iter().any(Problem::lacks_panel)
    }

    /// The device that a plugin asks and whose certificate, as it is now, nobody has agreed to.
    pub fn stranger(&self, id: &str) -> Option<&Stranger> {
        let (screen, manifest) = self.setup.screen(id)?;
        let whom = for_script(manifest, screen);
        let problems = self.problems.iter().filter(|problem| {
            matches!(&problem.topic, Topic::Data(Feed::Source { screen, .. }) if screen == id)
        });
        let mut strangers = problems.filter_map(|problem| problem.cause.stranger.as_ref());
        strangers.find(|its| {
            // The address can be another one since the problem came up.
            let trusted = screen.trusted.get(&its.site.name());
            whom.has_typed(&its.site) && trusted != Some(&its.fingerprint)
        })
    }

    /// Whether a plugin has a picture now. If not, the loop need not be asked for one.
    pub fn draws(&self, id: &str) -> bool {
        let its = self.setup.screen(id);
        let draws = its.is_some_and(|(screen, manifest)| {
            let missing = missing(&self.setup.settings, screen, manifest);
            !missing.any()
        });
        draws && !self.is_stopped(id)
    }

    /// Whether the schedule passes over a plugin because it cannot be drawn.
    pub fn is_stopped(&self, id: &str) -> bool {
        self.stops_in(&self.setup, id)
    }

    /// The same with settings that are not saved.
    fn stops_in(&self, setup: &Setup, id: &str) -> bool {
        let Some((screen, manifest)) = setup.screen(id) else {
            return true;
        };
        let has = |is: &dyn Fn(&Problem) -> bool| self.problems.iter().any(is);
        let feeds = feeds(&setup.settings, screen, manifest).into_iter();
        let feeds: Vec<_> = feeds.map(|(feed, _)| feed).collect();
        has(&|its| its.topic == Topic::Screen(id.to_owned()) && its.cause.kind != Kind::Setting)
            || lacks_data(&feeds, |feed| match feed {
                Feed::Calendars => setup.settings.calendars.iter().all(|calendar| {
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

/// With a `Word`, as a program asks, the answer says nothing of the panel.
pub type Changing = (Vec<Edit>, Option<Word>, Answer<Result<Saved, Refusal>>);
/// Each begins with the id of a screen. The `Word` is that of `Message::Entry` and its like.
pub type Entering = (String, Entry, Option<Word>, Answer<Result<bool, Refusal>>);
pub type Uploading = (
    String,
    Held,
    Option<Word>,
    Answer<Result<String, photos::Refusal>>,
);
pub type Removing = (String, String, Option<Word>, Answer<Result<(), String>>);

/// What a program wants.
pub type Asking = (Command, Answer<Result<Done, Obstacle>>);

/// Who wants to sign in for calendars, and which ones there are.
pub type SigningIn = (Account, Answer<Result<caldav::Listed, Unfound>>);
/// The code of a country, and what it has.
pub type Regions = (String, Answer<Result<Vec<Region>, Fault>>);

pub type Checking = (Wanted, Answer<Result<Staged, NoPlugin>>);
/// An offer is named by its place among those of its check.
pub type Drawing = (Arc<Staged>, usize, Answer<Result<Option<Bytes>, NoPlugin>>);
/// With the installed version that the page has shown.
pub type Installing = (Arc<Staged>, usize, Seen, Answer<Result<(), NoPlugin>>);
pub type Uninstalling = (String, Answer<Result<(), NoPlugin>>);

/// What the pages ask for. Each returns at once: the server has only one thread.
pub struct Links {
    pub now: Box<dyn Fn() -> Now + Send + Sync>,
    pub send: Link<Event>,
    /// Makes all of these changes or none. Answers after `State` has them.
    pub change: Link<Changing>,
    /// What somebody has typed or chosen for a screen. Answers whether the panel draws, after it is
    /// saved.
    pub enter: Link<Entering>,
    /// Answers once it is known whether the panel draws. Its data may have to come first.
    pub ask: Link<Asking>,
    /// A photo for a screen. Answers with its name, after `State` has it.
    pub upload: Link<Uploading>,
    /// A photo of a screen, by its name. Answers when it has gone from the card and from `State`.
    pub remove_photo: Link<Removing>,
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
    /// Opens a calendar once, as `calendars::try_one` does. Nothing is saved.
    pub try_calendar: Link<(settings::Source, Answer<Result<Trial, Fault>>)>,
    /// Signs in and looks which calendars there are.
    pub find_calendars: Link<SigningIn>,
    /// What a country has of `holidays::Region`.
    pub regions: Link<Regions>,
    /// Gets a plugin by somebody else and reads it, which can take minutes. Nothing is installed.
    pub check_plugin: Link<Checking>,
    /// The picture of an offer. The first one who asks has it drawn.
    pub draw_offer: Link<Drawing>,
    /// Answers after `State` has the plugin.
    pub install: Link<Installing>,
    /// Takes a copied plugin off the board, with its screens. Answers after `State` is without it.
    pub uninstall: Link<Uninstalling>,
    /// Looks for the list and for new versions. Answers after `State` has what came of it.
    pub look: Link<(Look, Answer<()>)>,
    /// The picture of an entry in the list, by the name of its file.
    pub list_picture: Link<(String, Answer<Option<Bytes>>)>,
}

/// What every route has.
pub(super) struct Site {
    pub state: Arc<Mutex<State>>,
    pub live: Arc<Mutex<Live>>,
    pub auth: Arc<Mutex<Auth>>,
    pub links: Links,
    /// For photos on their way.
    pub places: Arc<Semaphore>,
    /// When somebody last had the problems checked, on the clock of `Now::steady`.
    checked: Mutex<Option<Duration>>,
    pub trials: Mutex<Trials>,
    /// For everything by which a program has the panel draw.
    pub bucket: Mutex<api::Bucket>,
    /// Of a plugin by somebody else.
    pub check: Mutex<Option<Checked>>,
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
        places: Arc::new(Semaphore::new(uploads::PLACES)),
        checked: Mutex::new(None),
        trials: Mutex::default(),
        bucket: Mutex::default(),
        check: Mutex::default(),
    });
    let own = site.clone();
    let send = move |input: Input| (own.links.send)(input.into());
    let private = Router::new()
        .route("/", get(page))
        .route("/{*path}", get(page).post(posted))
        .route("/change", post(change))
        .route("/enter", post(enter))
        .route("/preview", get(preview).post(preview))
        .route("/tiles/{id}", get(tile))
        .route("/samples/{plugin}", get(sample))
        .route("/clock", post(set_clock))
        .route("/problems/again", post(check_again))
        .route("/phones/remove", post(remove_phone))
        .route("/phones/remove-others", post(remove_other_phones))
        .route("/system", post(ask_system))
        .merge(pages::routes())
        .merge(uploads::routes())
        .merge(others::routes())
        .with_state(site.clone())
        .merge(live::routes(live, Inks::Soft, send))
        .layer(from_fn(whole))
        .merge(uploads::long_routes().with_state(site.clone()))
        .merge(others::long_routes().with_state(site.clone()))
        .merge(pages::long_routes().with_state(site.clone()))
        .merge(api::routes(site.clone()).with_state(site.clone()))
        .layer(from_fn_with_state(site.clone(), signed_in));
    let files = FILES
        .iter()
        .fold(Router::new(), |router, &(address, content)| {
            let kind = HeaderValue::from_static(kind(address));
            let headers = [(CONTENT_TYPE, kind), (CACHE_CONTROL, KEEP)];
            router.route(address, get(async move || (headers, content)))
        });
    let open = files.merge(pages::open_routes()).merge(api::open_routes());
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
        if request.uri().path().starts_with("/api/") {
            return api::no_access();
        }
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
    if path == PLUGINS {
        let _ = timeout(LOOK_LIMIT, site.look(Look::Daily)).await; // else it is there the next time
    }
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
    let mut carried = Form::parse(&body);
    carried.drop_secrets();
    visit.carried = Some(carried);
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
    let mut form = Form::parse(&body);
    let refusal = match site.carry_out(&mut form).await {
        Ok((_, saved)) if is_script => {
            let mut done = json!({ "draws": saved.draws });
            if let Some(screen) = saved.screen {
                done["screen"] = screen.into();
            }
            return ([(CONTENT_TYPE, JSON)], done.to_string()).into_response();
        }
        Ok((change, saved)) => return Redirect::to(&form.next(&change, &saved)).into_response(),
        Err(refusal) => refusal,
    };
    let status = status(&refusal);
    let mut visit = site.visit(Some(phone), &headers, &uri, String::new());
    visit.refuse(form, refusal);
    if is_script {
        return (status, pages::sentence(&visit)).into_response();
    }
    (status, Html(pages::again(&visit))).into_response()
}

/// One box of a list, for a script: `screen`, `line` and, if it is ticked, `done`.
async fn enter(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    let entered = match form.tick() {
        Ok((screen, tick)) => site.enter(screen, tick).await,
        Err(refusal) => Err(refusal),
    };
    match entered {
        Ok(draws) => {
            let draws = json!({ "draws": draws });
            ([(CONTENT_TYPE, JSON)], draws.to_string()).into_response()
        }
        Err(refusal) => {
            let status = status(&refusal);
            let mut visit = site.visit(Some(phone), &headers, &uri, String::new());
            visit.refuse(form, refusal);
            (status, pages::sentence(&visit)).into_response()
        }
    }
}

pub(super) fn status(refusal: &Refusal) -> StatusCode {
    match refusal {
        Refusal::Changed => StatusCode::CONFLICT,
        Refusal::NoClock => StatusCode::SERVICE_UNAVAILABLE,
        Refusal::Gone => StatusCode::NOT_FOUND,
        Refusal::Wrong { .. } => StatusCode::UNPROCESSABLE_ENTITY,
        Refusal::NotSaved(_) => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// The fields of a form, in the body or, for a picture in a page, in the address. Saves nothing.
async fn preview(
    Of(site): Of<Arc<Site>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, StatusCode> {
    let form = match query.filter(|_| body.is_empty()) {
        Some(query) => Form::parse(query.as_bytes()),
        None => Form::parse(&body),
    };
    // A link on a page by somebody else could have the board ask an address of their choice. Our own
    // pages always say where they come from, see `protect`.
    if body.is_empty() && form.has_settings() && !comes_from_us(&headers) {
        return Err(StatusCode::FORBIDDEN);
    }
    let on_panel = lock(&site.live).status.screen.clone();
    let today = site.today();
    let wrong = |_| StatusCode::UNPROCESSABLE_ENTITY;
    let (settings, of, entry) = {
        let state = lock(&site.state);
        let proposed = form::propose(&form, &state, today, on_panel);
        let (settings, screen) = proposed.map_err(wrong)?;
        let entry = form::typed(&form, &state).map_err(wrong)?;
        let screen = screen.ok_or(StatusCode::NOT_FOUND)?;
        let setup = Setup {
            settings: settings.clone(),
            ..state.setup.clone()
        };
        // What cannot be drawn now still has a look.
        let of = match state.stops_in(&setup, &screen) {
            true => Subject::Look(screen),
            false => Subject::Screen(screen),
        };
        (settings, of, entry.map(|(_, entry)| entry))
    };
    if body.is_empty() {
        return site.image(of, Some(settings), entry).await;
    }
    site.picture(|answer| Draft {
        settings: Some(Box::new(settings)),
        of,
        photo: None,
        entry,
        answer,
    })
    .await
}

fn comes_from_us(headers: &HeaderMap) -> bool {
    let header = |name| headers.get(name)?.to_str().ok();
    let place = header(REFERER).and_then(|from| from.strip_prefix("http://"));
    let host = place.map(|place| place.split('/').next().unwrap_or_default());
    host.is_some() && host == header(HOST)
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
    site.image(Subject::Screen(screen), None, None).await
}

/// A plugin by its first sample, whether or not it is in the list. `?lang=de&units=imperial&clock=12`
/// shows it with another language, other units and another clock than the panel has.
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
            settings.imperial = query.get("units") == Some("imperial");
            settings.twelve_hours = query.get("clock") == Some("12");
            settings
        })
    };
    site.picture(|answer| Draft {
        settings,
        of: Subject::Sample(plugin),
        photo: None,
        entry: None,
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

/// `do`: the name of a `Wish`. `version`: the one that the page About has offered.
async fn ask_system(Of(site): Of<Arc<Site>>, body: Bytes) -> Response {
    let form = Form::parse(&body);
    let now = (site.links.now)().steady;
    let wish = form.get("do").and_then(Wish::named);
    let state = &mut *lock(&site.state);
    let lacks_panel = state.lacks_panel();
    let (Some(wish), Some(system)) = (wish, &mut state.system) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let is_update = wish == Wish::Update;
    // The page can be older than the last update, or than the trouble with the panel.
    let version = form.get("version").and_then(|its| its.parse().ok());
    let is_newer = version.is_some_and(|its: Version| its > own_version());
    if !is_update || (is_newer && !lacks_panel) {
        system.ask(wish, now);
        tokio::spawn(take_back(site.clone()));
    }
    Redirect::to(if is_update {
        "/settings/about"
    } else {
        "/settings"
    })
    .into_response()
}

/// Has a wish end when nobody waits for it any more, also if no phone looks.
pub(super) async fn take_back(site: Arc<Site>) {
    sleep(PATIENCE).await;
    let now = (site.links.now)().steady;
    if let Some(system) = &mut lock(&site.state).system {
        system.take_back(now);
    }
}

impl Site {
    pub async fn save(&self, edit: Edit) -> Result<Saved, Refusal> {
        let mut saved = self.change(vec![edit], None).await?;
        if lock(&self.state).lacks_panel() {
            saved.draws = Some(false);
        }
        Ok(saved)
    }

    pub async fn change(&self, edits: Vec<Edit>, drawn: Option<Word>) -> Result<Saved, Refusal> {
        let (answer, answered) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (self.links.change)((edits, drawn, answer));
        let nobody = Refusal::NotSaved("nobody has answered".to_owned());
        answered.await.unwrap_or(Err(nobody))
    }

    /// Changes what a form says, and sends what was typed into its plugin. A mistake in one of the
    /// two saves nothing. If only sending fails, the form has become one of the screen that is there
    /// now.
    async fn carry_out(&self, form: &mut Form) -> Result<(Change, Saved), Refusal> {
        let today = self.today();
        let edit = form::read(form, &lock(&self.state), today)?;
        let change = edit.change.clone();
        let Some((entry, is_same)) = self.tried(form, &edit)? else {
            return Ok((change, self.save(edit).await?));
        };
        let mut saved = match is_same {
            true => Saved {
                screen: None,
                draws: Some(false),
            },
            false => self.save(edit).await?,
        };
        let id = form.get("id").map(str::to_owned);
        let id = id.or(saved.screen.clone()).ok_or(Refusal::Gone)?;
        match self.enter(id.clone(), entry).await {
            Ok(draws) if draws => saved.draws = Some(true),
            Ok(_) => {}
            Err(refusal) => {
                form.set("id", [id]);
                return Err(refusal);
            }
        }
        Ok((change, saved))
    }

    /// What was typed into the plugin of this form, if nothing is wrong with it and its settings, and
    /// whether the settings stay as they are. If only they have changed, the message is not sent once
    /// more, unless it is to take over from now on.
    fn tried(&self, form: &Form, edit: &Edit) -> Result<Option<(Entry, bool)>, Refusal> {
        let now = (self.links.now)().wall;
        let state = lock(&self.state);
        let Some((manifest, entry)) = form::typed(form, &state)? else {
            return Ok(None);
        };
        let its = form.get("id").and_then(|id| state.states.get(id));
        let mut its = its.cloned().unwrap_or_default();
        let made = form::made(edit.clone(), &state);
        let settings = |all: &Settings| {
            let id = form.get("id");
            let screen = all.screens.iter().find(|its| Some(&*its.id) == id);
            let chosen = screen.map(|screen| screen.settings.clone());
            manifest.settings_with(&chosen.unwrap_or_default())
        };
        let old = settings(&state.setup.settings);
        if let Ok(made) = &made
            && *made != state.setup.settings
            && let Some(input) = manifest.inputs.first()
            && Note::of(&its, &input.key).is_some_and(|note| is_untouched(&entry, &note))
        {
            let new = settings(made);
            let begins = |key: &String| old[key] == false && new[key] == true;
            if !input.takes_over.as_ref().is_some_and(begins) {
                return Ok(None);
            }
        }
        let now = now.ok_or(Refusal::NoClock)?;
        input::enter(&mut its, manifest, &old, entry.clone(), now)?;
        Ok(Some((entry, made? == state.setup.settings)))
    }

    /// Sends what somebody has typed or chosen for a screen. Gives whether the panel draws, after it
    /// is saved.
    pub async fn enter(&self, screen: String, entry: Entry) -> Result<bool, Refusal> {
        self.enter_with(screen, entry, None).await
    }

    /// The same with the `drawn` of `Message::Entry`.
    pub async fn enter_with(
        &self,
        screen: String,
        entry: Entry,
        drawn: Option<Word>,
    ) -> Result<bool, Refusal> {
        let (answer, answered) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (self.links.enter)((screen, entry, drawn, answer));
        let nobody = Refusal::NotSaved("nobody has answered".to_owned());
        let draws = answered.await.unwrap_or(Err(nobody))?;
        Ok(draws && !lock(&self.state).lacks_panel())
    }

    /// Looks for places with this name, in this language.
    pub async fn find(&self, name: String, lang: String) -> Search {
        let (answer, found) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (self.links.find)((name, lang, answer));
        found.await.unwrap_or_else(|_| nobody_has_looked())
    }

    /// Looks for places first, if the page wants some.
    async fn show(&self, mut visit: Visit) -> Response {
        if visit.locates() {
            let (answer, found) = oneshot::channel();
            let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
            (self.links.locate)((visit.lang.clone(), answer));
            visit.located = Some(found.await.unwrap_or_else(|_| nobody_has_looked()));
        } else if let Some(text) = visit.searched() {
            visit.found = Some(self.find(text, visit.lang.clone()).await);
        }
        if visit.path == ABOUT && visit.under_way().is_none() {
            visit.newest = self.newest().await;
        }
        match pages::show(&visit) {
            Some(page) => Html(page).into_response(),
            None => (StatusCode::NOT_FOUND, Html(pages::missing(&visit))).into_response(),
        }
    }

    /// The newest version of Inkberry. None: nobody has said it in time.
    pub async fn newest(&self) -> Option<Version> {
        let (answer, version) = oneshot::channel();
        (self.links.newest)(Box::new(|version| {
            let _ = answer.send(version); // it may be too late
        }));
        let version = timeout(NEWEST_LIMIT, version).await;
        version.ok().and_then(Result::ok).flatten()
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

    /// Has the panel show a code, unless it is too soon for another one.
    pub fn ask_for_code(&self, from: IpAddr, headers: &HeaderMap) -> Ask {
        let is_signed_in = self.phone(headers).is_some();
        let now = (self.links.now)().steady;
        let answer = lock(&self.auth).ask(now, from, is_signed_in);
        let send = |new| (self.links.send)(Event::Command(Command::Code { new }));
        match answer {
            Ask::New => send(true),
            Ask::Shown => send(false),
            Ask::Wait(_) => {}
        }
        answer
    }

    /// Gives the token for the digits of a code. Without a name it lets a browser in.
    pub fn let_in(
        &self,
        code: &str,
        from: IpAddr,
        name: Option<&str>,
        headers: &HeaderMap,
    ) -> Result<String, Denied> {
        let old = token(headers);
        let (now, today) = ((self.links.now)().steady, self.today());
        let mut auth = lock(&self.auth);
        let token = match name {
            Some(name) => auth.let_in(code, from, name, old, now, today),
            None => auth.sign_in(code, from, browser(headers), old, now, today),
        }?;
        (self.links.send)(Event::SignedIn);
        (self.links.phones)(auth.phones().to_vec());
        Ok(token)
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
        Visit {
            lang: state.setup.settings.language().to_owned(),
            wanted: accepted.and_then(pages::wanted),
            state,
            page,
            status,
            phones: lock(&self.auth).phones().to_vec(),
            phone,
            code: None,
            now: (self.links.now)(),
            path,
            address: uri.path().to_owned(),
            query: Form::parse(uri.query().unwrap_or_default().as_bytes()),
            found: None,
            located: None,
            refused: None,
            carried: None,
            newest: None,
            check: self.check(),
        }
    }

    /// The visit of someone who is not signed in, from this address.
    pub fn stranger(&self, headers: &HeaderMap, uri: &Uri, from: IpAddr) -> Visit {
        let mut visit = self.visit(None, headers, uri, String::new());
        visit.code = lock(&self.auth).valid(visit.now.steady, from);
        visit
    }

    pub async fn picture(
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
        soften(&mut picture, lock(&self.state).setup.panel.palette);
        Ok(([(CONTENT_TYPE, "image/png")], picture).into_response())
    }

    /// For an image of a page, which would look broken without content.
    async fn image(
        &self,
        of: Subject,
        settings: Option<Settings>,
        entry: Option<Entry>,
    ) -> Result<Response, StatusCode> {
        let settings = settings.map(Box::new);
        let answer = |answer| Draft {
            settings,
            of,
            photo: None,
            entry,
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

fn nobody_has_looked() -> Search {
    Err("nobody has looked".to_owned())
}

/// Whether a form has the message that is there as it is.
fn is_untouched(entry: &Entry, note: &Note) -> bool {
    let Entry::Text { text, seen } = entry else {
        return false;
    };
    *seen == Some(note.sent) && text.lines().eq(note.text.lines())
}

/// A sheet with nothing on it.
pub(super) fn blank(state: &State) -> Response {
    let panel = &state.setup.panel;
    let mut blank = live::blank((panel.width, panel.height), panel.palette);
    soften(&mut blank, panel.palette);
    ([(CONTENT_TYPE, "image/png")], blank).into_response()
}

/// The User-Agent.
pub(super) fn browser(headers: &HeaderMap) -> &str {
    let browser = headers.get(USER_AGENT);
    let browser = browser.and_then(|browser| browser.to_str().ok());
    browser.unwrap_or_default()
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
