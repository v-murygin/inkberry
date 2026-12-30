//! The sign-in and the first steps with an empty list.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, State as Of};
use axum::http::header::{HeaderMap, SET_COOKIE, USER_AGENT};
use axum::http::{StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;
use inkberry_core::app::{Command, Event};
use inkberry_core::change::Change;
use inkberry_core::data::{Place, Shared};
use minijinja::context;
use serde_json::json;

use super::form::{self, Form};
use super::{Visit, languages, text};
use crate::fetch::escape_all;
use crate::web::Connection;
use crate::web::auth::{Ask, Denied};
use crate::web::live::lock;
use crate::web::site::{STAYS, Site, cookie, token};

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    ("sign-in.html", include_str!("../../../pages/sign-in.html")),
    ("setup.html", include_str!("../../../pages/setup.html")),
];
const DIGITS: usize = 8;
/// More than a code needs.
const LARGEST_FORM: usize = 1024;
const MINUTE: u64 = 60;

/// For everyone in the home network.
pub(super) fn open_routes() -> Router<Arc<Site>> {
    let start = async || Redirect::to("/");
    Router::new()
        .route("/c/{code}", get(from_camera))
        .route("/sign-in", get(start).post(enter))
        .route("/code", get(start).post(ask))
        .layer(DefaultBodyLimit::max(LARGEST_FORM))
}

/// The address in the QR code. It signs nobody in, because a preview of the link opens it too. A
/// wrong code looks like the right one here: otherwise nobody would count the tries.
async fn from_camera(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    Path(code): Path<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if site.phone(&headers).is_some() {
        return Redirect::to("/").into_response();
    }
    let visit = site.stranger(&headers, &uri, connection.from);
    let code = digits(&code);
    let way = match visit.code {
        _ if code.len() != DIGITS => "usual",
        Some(_) => "let_in",
        None => "used",
    };
    Html(sign_in_page(&visit, way, &code)).into_response()
}

/// `code`: the digits as somebody has typed them, or as the address has them.
async fn enter(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let form = Form::parse(&body);
    let code = digits(form.get("code").unwrap_or_default());
    let way = match code.len() == DIGITS {
        false => "short",
        true => {
            let browser = headers.get(USER_AGENT);
            let browser = browser.and_then(|browser| browser.to_str().ok());
            let (browser, old) = (browser.unwrap_or_default(), token(&headers));
            let (now, today) = ((site.links.now)().steady, site.today());
            let mut auth = lock(&site.auth);
            match auth.sign_in(&code, connection.from, browser, old, now, today) {
                Ok(token) => {
                    (site.links.send)(Event::SignedIn);
                    (site.links.phones)(auth.phones().to_vec());
                    let cookie = cookie(&token, STAYS);
                    return ([(SET_COOKIE, cookie)], Redirect::to("/")).into_response();
                }
                Err(Denied::Wrong) => "wrong",
                Err(Denied::Over) => "over",
            }
        }
    };
    let mut visit = site.stranger(&headers, &uri, connection.from);
    visit.address = "/".to_owned(); // that of the form cannot be opened
    let page = Html(sign_in_page(&visit, way, &code));
    (StatusCode::UNAUTHORIZED, page).into_response()
}

/// Has the panel show a code.
async fn ask(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    headers: HeaderMap,
    uri: Uri,
) -> Redirect {
    let is_signed_in = site.phone(&headers).is_some();
    let now = (site.links.now)().steady;
    let answer = lock(&site.auth).ask(now, connection.from, is_signed_in);
    let send = |new| (site.links.send)(Event::Command(Command::Code { new }));
    let query = match answer {
        Ask::New => {
            send(true);
            "code=asked".to_owned()
        }
        Ask::Shown => {
            send(false);
            "code=shown".to_owned()
        }
        Ask::Wait(rest) => format!("wait={}", rest.as_secs().div_ceil(MINUTE).max(1)),
    };
    let visit = site.stranger(&headers, &uri, connection.from);
    Redirect::to(&start_with(&visit, &query))
}

fn digits(typed: &str) -> String {
    typed.chars().filter(char::is_ascii_digit).collect()
}

/// The first page with this query, in the language that a stranger has chosen.
fn start_with(visit: &Visit, query: &str) -> String {
    match visit.query.get("lang") {
        Some(lang) if *lang == visit.lang => format!("/?lang={lang}&{query}"),
        _ => format!("/?{query}"),
    }
}

/// What a stranger sees.
pub(super) fn sign_in(visit: &Visit) -> String {
    let way = match visit.query.get("code") {
        _ if visit.code.is_some_and(|code| code.on_panel) => "shown",
        Some("asked") => "asked",
        // The panel had something else to draw first.
        Some(_) if visit.status.drawing.is_some() => "asked",
        _ if minutes(visit).is_some() => "wait",
        _ => "usual",
    };
    sign_in_page(visit, way, "")
}

/// How long a stranger has to wait for the next code.
fn minutes(visit: &Visit) -> Option<u64> {
    let minutes = visit.query.get("wait")?.parse().ok()?;
    (1..=60).contains(&minutes).then_some(minutes)
}

/// `way` is one of those of `sign-in.html`.
fn sign_in_page(visit: &Visit, way: &str, code: &str) -> String {
    let setup = &visit.state.setup;
    let buttons = &setup.panel.buttons;
    let word = |place| match place {
        0 => visit.text("sign_in.hold"),
        _ => String::new(),
    };
    let row = buttons.iter().enumerate();
    let row = row.map(|(place, name)| (name.clone(), word(place)));
    let row: Vec<_> = row.collect();
    let (now, zone) = (visit.now, setup.zone());
    let until = visit.code.and_then(|code| code.until).zip(now.wall);
    let until = until.map(|(until, wall)| {
        let end = wall + until.saturating_sub(now.steady);
        zone.to_datetime(end).strftime("%H:%M").to_string()
    });
    let time = visit
        .status
        .drawing
        .unwrap_or(seconds(setup.refresh_time()));
    let reload =
        (way == "asked").then(|| format!("{time};url={}", start_with(visit, "code=shown")));
    let (first, last) = code.split_at(code.len().min(DIGITS / 2));
    let values = context! {
        way,
        button => buttons.first(),
        buttons => row,
        code,
        typed_code => format!("{first} {last}").trim_end(),
        until,
        minutes => minutes(visit),
        time,
        reload,
    };
    visit.render("sign-in.html", values)
}

/// Where this address leads while there is no plugin, or after the setup.
pub(super) fn leads(visit: &Visit) -> Option<&'static str> {
    let settings = &visit.state.setup.settings;
    let is_empty = settings.screens.is_empty();
    match &*visit.path {
        "" if is_empty && settings.place.is_none() => Some("/setup"),
        "setup/done" if is_empty => Some("/setup"),
        "setup" if !is_empty => Some("/"),
        _ => None,
    }
}

/// The page at `visit.path`, if it is one of these.
pub(super) fn page(visit: &Visit) -> Option<String> {
    let settings = &visit.state.setup.settings;
    let step = match &*visit.path {
        "" if settings.screens.is_empty() => return Some(empty(visit)),
        "setup" if settings.lang.is_none() => "language",
        "setup" if settings.place.is_none() && settings.time_zone.is_none() => "place",
        "setup" => "ready",
        path => path.strip_prefix("setup/")?,
    };
    let values = match step {
        "language" => language(visit),
        "place" => place(visit),
        "ready" => ready(visit),
        "done" => return Some(done(visit)),
        _ => return None,
    };
    let names = ["language", "place", "ready"];
    let here = names.iter().position(|name| *name == step);
    let steps = names.iter().enumerate().map(|(nth, name)| {
        let address = (Some(nth) < here).then(|| format!("/setup/{name}"));
        let name = visit.text(&format!("setup.{name}"));
        (name, address, Some(nth) == here)
    });
    let steps: Vec<_> = steps.collect();
    Some(visit.render("setup.html", context! { step, steps, ..values }))
}

fn language(visit: &Visit) -> minijinja::Value {
    let tongues = languages().into_iter().map(|(lang, name)| {
        let text = |key| text(key, &Default::default(), lang).unwrap_or_default();
        let (title, note) = (text("setup.language_title"), text("setup.language_note"));
        context! { lang, name, title, note }
    });
    let change = Change::Language {
        lang: String::new(),
        imperial: None,
    };
    context! { tongues => tongues.collect::<Vec<_>>(), hidden => visit.hidden(&change) }
}

fn place(visit: &Visit) -> minijinja::Value {
    let place = Place {
        name: String::new(),
        latitude: 0.0,
        longitude: 0.0,
        time_zone: String::new(),
    };
    let change = Change::Place {
        place,
        region: None,
    };
    context! {
        here => "/setup/place",
        hidden => visit.hidden(&change),
        hidden_zone => visit.hidden(&Change::Zone(String::new())),
    }
}

/// The list that Start makes, with its pictures.
fn ready(visit: &Visit) -> minijinja::Value {
    let start = Form::parse(b"change=start");
    let settings = form::apply(&start, &visit.state, visit.today());
    let settings = settings.unwrap_or_else(|_| visit.state.setup.settings.clone());
    let waits = |plugin: &str| {
        let manifest = visit.state.setup.plugins.get(plugin);
        let uses_place = manifest.is_some_and(|its| its.uses.contains(&Shared::Weather));
        uses_place && settings.place.is_none()
    };
    let name = |plugin: &str| {
        let plugin = visit.state.plugins.get(plugin);
        plugin.map(|plugin| plugin.name(&visit.lang))
    };
    let screens = settings.screens.iter();
    let (waiting, others): (Vec<_>, Vec<_>) = screens.partition(|its| waits(&its.plugin));
    let waiting = waiting.iter().filter_map(|its| name(&its.plugin));
    let waiting: Vec<_> = waiting.map(|name| visit.quoted(&name)).collect();
    let first = settings.screens.first().and_then(|its| name(&its.plugin));
    let others = others.iter().skip(1).filter_map(|its| {
        let manifest = visit.state.setup.plugins.get(&its.plugin)?;
        let draws = !visit.state.lacks_calendars(its, manifest);
        let src = draws.then(|| format!("/preview?change=start&show={}", escape_all(&its.id)));
        Some(context! { src, name => name(&its.plugin)? })
    });
    context! {
        first => first.map(|name| visit.quoted(&name)),
        others => others.collect::<Vec<_>>(),
        waiting => waiting.join(", "),
        button => visit.state.setup.panel.buttons.first(),
        hidden => visit.hidden(&Change::Start),
    }
}

/// The first picture is on its way, or on the panel.
fn done(visit: &Visit) -> String {
    let on_panel = visit.page.as_ref().and_then(|page| page.screen());
    let first = visit.state.setup.list().next().map(|(its, _)| &*its.id);
    let screen = on_panel.or(first).unwrap_or_default();
    let time = seconds(visit.state.setup.panel.normal);
    let draws = on_panel.is_none().then_some(time);
    let vars = json!({ "name": visit.quoted(&visit.title(screen)) });
    let mut screens = visit.state.setup.list().map(|(its, _)| &its.id);
    let events = screens.find(|id| visit.has_events(id));
    let values = context! {
        step => "done",
        src => format!("/tiles/{}", escape_all(screen)),
        title => visit.text_with("now.on", vars.clone()),
        alt => visit.text_with("now.picture", vars),
        draws,
        events => events.map(|id| escape_all(id)),
        reload => draws.map(|seconds| format!("{seconds};url=/setup/done")),
    };
    visit.render("setup.html", values)
}

/// The page of a panel whose plugins have all been removed.
fn empty(visit: &Visit) -> String {
    let plugins = visit.state.plugins.iter().map(|(id, plugin)| {
        context! {
            id => escape_all(id),
            name => plugin.name(&visit.lang),
            about => plugin.about(&visit.lang),
            has_picture => !plugin.samples.is_empty(),
        }
    });
    let plugins: Vec<_> = plugins.collect();
    visit.render("setup.html", context! { step => "empty", plugins })
}

/// A time of the panel, as people read it.
pub(super) fn seconds(time: Duration) -> u32 {
    time.as_secs_f64().round() as u32
}
