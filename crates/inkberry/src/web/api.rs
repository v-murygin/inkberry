//! What programs on a computer at home use, such as an AI assistant: the same as the pages, in JSON
//! and English. docs/control.md describes each address.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, State as Of};
use axum::http::header::{CONTENT_TYPE, HeaderMap};
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use inkberry_core::image::Palette;
use inkberry_core::manifest::InputKind;
use inkberry_core::settings::Screen;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::Connection;
use super::auth::{Ask, DIGITS, Denied, computer, digits};
use super::live::{Live, lock, soften};
use super::pages::Visit;
use super::pages::words::problem;
use super::site::{JSON, Site, browser};
use crate::plugins::action_label;
use crate::problems::{Problem, Topic, touches};
use crate::release::own_version;

/// More than a code and a name need.
const LARGEST_ACCESS: usize = 1024;
/// Grows when a program that uses this has to change.
const VERSION: u32 = 1;
/// Of every text here, whatever language the panel has.
const LANG: &str = "en";
/// How long data and a picture take before the panel begins to draw.
const MOMENT: Duration = Duration::from_secs(5);

/// For everyone in the home network.
pub(super) fn open_routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/api/connect", post(connect))
        .route("/api/access", post(access))
        .method_not_allowed_fallback(no_such_route)
        .layer(DefaultBodyLimit::max(LARGEST_ACCESS))
}

/// For those with an access, which is the sign-in of a browser.
pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/api/status", get(status))
        .route("/api/picture", get(picture))
        .route("/api/", any(no_such_route))
        .route("/api/{*path}", any(no_such_route))
        .method_not_allowed_fallback(no_such_route)
}

fn answer(body: Value) -> Response {
    ([(CONTENT_TYPE, JSON)], body.to_string()).into_response()
}

/// `text` says in one or two sentences what to do. `retry_after`: when the same can go well.
fn refuse(
    status: StatusCode,
    error: &str,
    text: impl Into<String>,
    retry_after: Option<Duration>,
) -> Response {
    let mut body = json!({ "error": error, "text": text.into() });
    if let Some(time) = retry_after {
        body["retry_after"] = whole_seconds(time).into();
    }
    (status, answer(body)).into_response()
}

/// Rounded up: a moment too early is refused again.
fn whole_seconds(time: Duration) -> u64 {
    time.as_millis().div_ceil(1000) as u64
}

pub(super) fn no_access() -> Response {
    let text = "This computer has no access. Ask for a code with POST /api/connect, and send the \
                digits from the panel to POST /api/access.";
    refuse(StatusCode::UNAUTHORIZED, "no_access", text, None)
}

fn no_panel() -> Response {
    let text = "The panel is not found, so it cannot show a code. Check how it sits on its pins.";
    refuse(StatusCode::SERVICE_UNAVAILABLE, "no_panel", text, None)
}

async fn no_such_route(method: Method, uri: Uri) -> Response {
    let text = format!("There is no {method} {}.", uri.path());
    refuse(StatusCode::NOT_FOUND, "no_such_route", text, None)
}

/// The body of a request, or why it cannot be read.
fn read<T: DeserializeOwned>(body: Result<Bytes, BytesRejection>) -> Result<T, Response> {
    let wrong = |error: String| {
        let text = format!("The body is not what this address takes: {error}.");
        refuse(StatusCode::BAD_REQUEST, "bad_request", text, None)
    };
    let body = body.map_err(|error| wrong(error.body_text()))?;
    serde_json::from_slice(&body).map_err(|error| wrong(error.to_string()))
}

/// Has the panel show a code.
async fn connect(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    headers: HeaderMap,
) -> Response {
    let (lacks_panel, button, time) = {
        let state = lock(&site.state);
        let setup = &state.setup;
        (
            state.lacks_panel(),
            setup.panel.buttons.first().cloned(),
            setup.refresh_time(),
        )
    };
    if lacks_panel {
        return no_panel();
    }
    match site.ask_for_code(connection.from, &headers) {
        Ask::New => answer(json!({ "result": "asked", "seconds": whole_seconds(time) })),
        Ask::Shown => answer(json!({ "result": "shown" })),
        Ask::Wait(rest) => {
            let mut text = format!("Ask again in {} seconds.", whole_seconds(rest));
            if let Some(button) = button {
                text += &format!(" Holding button {button} on the frame shows a code at once.");
            }
            refuse(StatusCode::TOO_MANY_REQUESTS, "too_soon", text, Some(rest))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Access {
    code: String,
    /// That of the computer.
    name: Option<String>,
}

/// Gives the access for the digits on the panel.
async fn access(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let Access { code, name } = read(body)?;
    if lock(&site.state).lacks_panel() {
        return Err(no_panel());
    }
    let denied = |error, text: &str| refuse(StatusCode::UNAUTHORIZED, error, text, None);
    let code = digits(&code);
    if code.len() != DIGITS {
        let text = "The code has 8 digits. Check that none is missing.";
        return Err(denied("wrong_code", text));
    }
    let name = computer(&name.unwrap_or_default(), browser(&headers));
    let token = site.let_in(&code, connection.from, Some(&name), &headers);
    let token = token.map_err(|why| match why {
        Denied::Wrong => denied(
            "wrong_code",
            "This is not the code. Compare the digits with the panel.",
        ),
        Denied::Over => denied(
            "code_over",
            "This code is used, too old, or was tried too often. Ask for a new one with POST \
             /api/connect.",
        ),
    })?;
    let phone = lock(&site.auth).phone(&token, None);
    let name = phone.map_or(name, |(phone, _)| phone.name); // it can have a number now
    Ok(answer(json!({ "access": token, "name": name })))
}

/// What a program has to know before it changes anything.
async fn status(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let mut visit = site.visit(None, &headers, &uri, String::new());
    LANG.clone_into(&mut visit.lang);
    visit.state.setup.settings.lang = Some(LANG.to_owned());
    let (page, view, is_busy) = {
        let live = lock(&site.live);
        (live.page.clone(), live.view.clone(), live.is_busy)
    };
    let (state, setup) = (&visit.state, &visit.state.setup);
    let on_panel = page.as_ref().map(|page| page.name());
    let plugins = setup.settings.screens.iter().map(|screen| {
        let view = view.as_deref().filter(|_| on_panel == Some(&screen.id));
        plugin(&visit, screen, view)
    });
    let problems = state.problems.iter().map(|its| {
        let words = problem(its, state, LANG);
        let mut words = json!({
            "title": words.title,
            "what": words.what,
            "meanwhile": words.meanwhile,
            "details": words.author,
            "plugins": touches(its, setup),
        });
        if let Some(words) = words.as_object_mut() {
            words.retain(|_, part| !part.is_null());
        }
        words
    });
    let (width, height) = setup.panel.whole();
    answer(json!({
        "api": VERSION,
        "version": own_version().to_string(),
        "panel": {
            "name": state.panel_name,
            "width": width,
            "height": height,
            "color": setup.panel.palette != Palette::Mono,
            "refresh_seconds": whole_seconds(setup.refresh_time()),
        },
        "on_panel": on_panel,
        "drawing": is_busy,
        "panel_failed": state.problems.iter().any(|its| its.topic == Topic::Panel),
        "plugins": plugins.collect::<Vec<_>>(),
        "problems": problems.collect::<Vec<_>>(),
    }))
}

/// One in the list. `view`: the one that is on the panel, if the plugin is there.
fn plugin(visit: &Visit, screen: &Screen, view: Option<&str>) -> Value {
    let state = &visit.state;
    let plugin = state.plugins.get(&screen.plugin);
    let today = visit.today();
    let schedule = match &screen.when {
        _ if screen.out => "out",
        _ if today.is_some() && screen.rests_on == today => "rest",
        Some(_) => "hours",
        None => "always",
    };
    let views = plugin.map(|plugin| &plugin.manifest.views[..]);
    let first = || {
        screen
            .view
            .as_deref()
            .or(views?.first().map(|view| &**view))
    };
    let view = view.or_else(first); // a button can lead on from it
    let actions = plugin.iter().flat_map(|plugin| {
        let actions = plugin.manifest.actions.iter();
        actions.map(|its| json!({ "id": its.id, "label": action_label(plugin, its, view, LANG) }))
    });
    let can_show = !state.resting.contains(&screen.id);
    let mut its = json!({
        "id": screen.id,
        "plugin": screen.plugin,
        "title": visit.title(&screen.id),
        "about": plugin.and_then(|plugin| plugin.about(LANG)),
        "can_show": can_show,
        "schedule": schedule,
        "buttons": actions.collect::<Vec<_>>(),
    });
    if !can_show {
        its["why"] = why(visit, screen).into();
    }
    let input = plugin.and_then(|plugin| plugin.manifest.inputs.first());
    match input.map(|input| (input.kind, input)) {
        Some((InputKind::Text, _)) => its["note"] = json!(visit.message(&screen.id)),
        Some((InputKind::List, input)) => {
            let (open, done) = visit.tasks(&screen.id, input).unwrap_or_default();
            let lines = open.into_iter().chain(done);
            let lines = lines
                .map(|its| json!({ "id": its.id, "text": its.text, "done": its.done.is_some() }));
            its["tasks"] = lines.collect();
        }
        None => {}
    }
    its
}

/// What a plugin lacks that cannot be shown now.
fn why(visit: &Visit, screen: &Screen) -> String {
    let state = &visit.state;
    let its = |topic: &&Problem| touches(topic, &state.setup).contains(&screen.id);
    let problem = || Some(problem(state.problems.iter().find(its)?, state, LANG).what);
    let why = visit.lacks(screen).or_else(problem);
    why.unwrap_or_else(|| "It has nothing to show at the moment.".to_owned())
}

/// The picture on the panel, a PNG file, unless it has the code: it would go to the maker of the
/// assistant.
async fn picture(Of(site): Of<Arc<Site>>) -> Response {
    let lacks_panel = lock(&site.state).lacks_panel();
    let live = lock(&site.live);
    let refuse = |error, text: &str, time| refuse(StatusCode::CONFLICT, error, text, time);
    if live.has_code {
        let text = "The panel shows the code for signing in, or did so until now. There is a \
                    picture again when it shows something else.";
        return refuse("code_on_panel", text, None);
    }
    if live.is_busy {
        let text = "The panel gets another picture just now.";
        return refuse("busy", text, Some(rest(&live)));
    }
    if live.status.version == 0 || lacks_panel {
        let text = "There is no picture on the panel yet. The problems in GET /api/status say why.";
        return refuse("no_picture", text, None);
    }
    let (mut picture, palette) = (live.picture.clone(), live.panel.palette);
    drop(live);
    soften(&mut picture, palette);
    ([(CONTENT_TYPE, "image/png")], picture).into_response()
}

/// How long the panel is still busy, at most.
fn rest(live: &Live) -> Duration {
    let drawing = live.status.drawing;
    drawing.map_or(MOMENT, |seconds| Duration::from_secs(seconds.into()))
}
