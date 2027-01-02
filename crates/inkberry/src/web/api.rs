//! What programs on a computer at home use, such as an AI assistant: the same as the pages, in JSON
//! and English. docs/control.md describes each address.

mod calendars;
mod changes;
mod others;
mod panel;
mod photos;
mod setup;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, DefaultBodyLimit, OriginalUri, Request, State as Of};
use axum::http::header::{CONTENT_TYPE, HeaderMap};
use axum::http::{Method, StatusCode, Uri};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use inkberry_core::app::{Command, Obstacle, Page, missing};
use inkberry_core::image::Palette;
use inkberry_core::manifest::InputKind;
use inkberry_core::settings::Screen;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::auth::{Ask, DIGITS, Denied, computer, digits};
use super::live::{Live, lock, soften};
use super::pages::Visit;
use super::pages::words::problem;
use super::site::{JSON, Site, browser};
use super::{Connection, whole};
use crate::plugins::action_label;
use crate::problems::{Problem, Topic, touches};
use crate::release::own_version;
use crate::run::Word;

/// More than a code and a name need.
const LARGEST_ACCESS: usize = 1024;
/// Grows when a program that uses this has to change.
const VERSION: u32 = 1;
/// Of every text here, whatever language the panel has.
const LANG: &str = "en";
/// How long data and a picture take before the panel begins to draw.
const MOMENT: Duration = Duration::from_secs(5);
/// How long a program waits to hear what comes of its command. After that it still waits for data.
const PATIENCE: Duration = Duration::from_secs(30);
/// How often programs may have the panel draw at once. One more comes back after each interval of the
/// panel.
const AT_ONCE: u32 = 5;

/// For everyone in the home network.
pub(super) fn open_routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/api/connect", post(connect))
        .route("/api/access", post(access))
        .method_not_allowed_fallback(no_such_route)
        .layer(DefaultBodyLimit::max(LARGEST_ACCESS))
}

/// For those with an access, which is the sign-in of a browser. A router of its own, whose addresses
/// begin after `/api`: in the one of the pages it would be past the size at which that takes twice
/// the memory.
pub(super) fn routes(site: Arc<Site>) -> Router<Arc<Site>> {
    let routes = Router::new()
        .route("/status", get(status))
        .route("/picture", get(picture))
        .route("/command", post(command))
        .route("/setup", get(setup::setup))
        .merge(changes::routes())
        .merge(others::routes())
        .merge(panel::routes())
        .merge(calendars::routes())
        .merge(photos::routes())
        .fallback(no_such_route)
        .method_not_allowed_fallback(no_such_route);
    Router::new()
        .nest_service("/api", routes.with_state(site))
        .layer(from_fn(whole_or_file))
}

/// Files are read in pieces, everything else at once.
async fn whole_or_file(
    connection: Option<Extension<ConnectInfo<Connection>>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    let photos = path.strip_prefix("/api/photos/");
    let is_file = matches!(path, "/api/install/file" | "/api/calendars/file")
        || photos.is_some_and(|plugin| !plugin.contains('/'));
    match is_file && request.method() == Method::POST {
        true => next.run(request).await,
        false => whole(connection, request, next).await,
    }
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
    let text = "The panel is not found, so it shows nothing. Check how it sits on its pins.";
    refuse(StatusCode::SERVICE_UNAVAILABLE, "no_panel", text, None)
}

fn no_clock() -> Response {
    let text = "The board does not know the time yet. It comes from the network, or from a phone that \
                opens the pages.";
    refuse(StatusCode::SERVICE_UNAVAILABLE, "no_clock", text, None)
}

async fn no_such_route(method: Method, OriginalUri(uri): OriginalUri) -> Response {
    let text = format!("There is no {method} {}.", uri.path());
    refuse(StatusCode::NOT_FOUND, "no_such_route", text, None)
}

/// The body of a request, or why it cannot be read.
fn read<T: DeserializeOwned>(body: Result<Bytes, BytesRejection>) -> Result<T, Response> {
    let wrong = |error: String| {
        // It can quote a key that is in the wrong place.
        let error = match error.rsplit_once(", expected ") {
            Some((_, expected)) if !error.starts_with("unknown field") => {
                format!("expected {expected}")
            }
            _ => error,
        };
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
    let time = time + lock(&site.live).left(); // the code comes after it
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

/// The board as it is now, in English.
fn look(site: &Site, headers: &HeaderMap, uri: &Uri) -> Visit {
    let mut visit = site.visit(None, headers, uri, String::new());
    LANG.clone_into(&mut visit.lang);
    visit.state.setup.settings.lang = Some(LANG.to_owned());
    visit
}

/// What a program has to know before it changes anything.
async fn status(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let visit = look(&site, &headers, &uri);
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
    // Two kinds of data can lack the same.
    let problems = problems.fold(Vec::new(), |mut all, its| {
        if !all.contains(&its) {
            all.push(its);
        }
        all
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
        "problems": problems,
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
    why.unwrap_or_else(|| {
        let text = match state.setup.plugins.contains_key(&screen.plugin) {
            true => "It has nothing to show at the moment.",
            false => "Its plugin is not on the board. Install it first.",
        };
        text.to_owned()
    })
}

/// What gives a plugin what it lacks before it can be shown.
fn helps(visit: &Visit, screen: &Screen) -> Option<&'static str> {
    let setup = &visit.state.setup;
    let missing = missing(&setup.settings, screen, setup.plugins.get(&screen.plugin)?);
    Some(match (missing.place, missing.calendars) {
        (true, _) => " POST /api/panel with a `place` sets one for all plugins.",
        (_, true) => " POST /api/calendars connects one.",
        _ => " POST /api/photos/{id} adds one.",
    })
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

/// How often programs may have the panel draw, which flashes each time: an assistant can be caught in
/// a loop. Presses and the pages do not count. It is when all of `AT_ONCE` are there again, on the
/// clock of `Now::steady`.
#[derive(Default)]
pub(super) struct Bucket(Duration);

impl Bucket {
    /// Takes one, or says how long until there is one.
    fn take(&mut self, now: Duration, interval: Duration) -> Result<(), Duration> {
        let full = self.0.max(now) + interval;
        let wait = full.saturating_sub(now + interval * AT_ONCE);
        if !wait.is_zero() {
            return Err(wait);
        }
        self.0 = full;
        Ok(())
    }

    fn give_back(&mut self, interval: Duration) {
        self.0 = self.0.saturating_sub(interval);
    }
}

impl Site {
    /// Comes before everything by which a program can have the panel draw.
    fn take_turn(&self) -> Result<(), Response> {
        let interval = lock(&self.state).setup.panel.min_interval;
        let taken = lock(&self.bucket).take((self.links.now)().steady, interval);
        taken.map_err(|wait| {
            let text = format!(
                "The panel has been changed too often in a short time. Wait {} seconds, and make \
                 several changes at once.",
                whole_seconds(wait)
            );
            refuse(StatusCode::TOO_MANY_REQUESTS, "too_soon", text, Some(wait))
        })
    }

    /// Nothing is drawn for it.
    fn give_turn_back(&self) {
        let interval = lock(&self.state).setup.panel.min_interval;
        lock(&self.bucket).give_back(interval);
    }

    /// Waits until it is sure whether the panel draws for a change that has a turn. None: that takes
    /// longer.
    async fn hear(&self, drawn: oneshot::Receiver<bool>) -> Option<bool> {
        let lacks_panel = lock(&self.state).lacks_panel();
        let draws = match lacks_panel {
            true => Some(false),
            false => timeout(PATIENCE, drawn).await.ok().and_then(Result::ok),
        };
        if draws == Some(false) {
            self.give_turn_back();
        }
        draws
    }
}

/// What the loop says by it comes out at the other end.
fn word() -> (Word, oneshot::Receiver<bool>) {
    let (word, drawn) = oneshot::channel();
    let word = |draws| {
        let _ = word.send(draws); // nobody may wait any more
    };
    (Box::new(word), drawn)
}

/// Exactly one of them.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Order {
    /// The id of a plugin in the list.
    Show(String),
    Next(True),
    /// To the schedule.
    Back(True),
    Refresh(True),
    /// The id of a button of the plugin on the panel.
    Press(String),
}

/// `false` would ask for nothing.
#[derive(Deserialize)]
#[serde(try_from = "bool")]
struct True;

impl TryFrom<bool> for True {
    type Error = &'static str;

    fn try_from(value: bool) -> Result<True, &'static str> {
        value.then_some(True).ok_or("only `true` is allowed here")
    }
}

/// The same as on the page with the panel, but the answer says whether it happens.
async fn command(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let order = read(body)?;
    if lock(&site.state).lacks_panel() {
        return Err(no_panel());
    }
    site.take_turn().map_err(|too_soon| {
        // What is wrong now is wrong after the wait, too.
        let wrong = unknown(&site, &order);
        let explain = |why| explain(&look(&site, &headers, &uri), &order, why, MOMENT);
        wrong.map_or(too_soon, explain)
    })?;
    let command = match &order {
        Order::Show(id) => Command::Show(id.clone()),
        Order::Next(_) => Command::Next,
        Order::Back(_) => Command::List,
        Order::Refresh(_) => Command::Refresh,
        Order::Press(id) => Command::Action(id.clone()),
    };
    let (answer_it, answered) = oneshot::channel();
    let answer_it = Box::new(|result| drop(answer_it.send(result))); // nobody may wait any more
    (site.links.ask)((command, answer_it));
    let Ok(answered) = timeout(PATIENCE, answered).await else {
        let pending = answer(json!({ "result": "pending" }));
        return Ok((StatusCode::ACCEPTED, pending).into_response());
    };
    // Without an answer the program is about to end.
    let done = answered.unwrap_or(Err(Obstacle::Failed)).map_err(|why| {
        site.give_turn_back();
        let rest = rest(&lock(&site.live));
        explain(&look(&site, &headers, &uri), &order, why, rest)
    })?;
    let mut said = json!({ "result": "unchanged", "id": done.page.name() });
    match done.draws {
        true => {
            let time = lock(&site.state).setup.refresh_time();
            said["result"] = "drawing".into();
            said["seconds"] = whole_seconds(time).into();
        }
        false => site.give_turn_back(),
    }
    if let Some(stays) = done.stays {
        said["stays_minutes"] = json!(stays.map(|time| whole_seconds(time).div_ceil(60)));
    }
    Ok(answer(said))
}

/// Whether a command names what is not there, as `App` would say it.
fn unknown(site: &Site, order: &Order) -> Option<Obstacle> {
    let (page, is_busy) = {
        let live = lock(&site.live);
        (live.page.clone(), live.is_busy)
    };
    let setup = &lock(&site.state).setup;
    match order {
        Order::Show(id) => {
            let mut screens = setup.settings.screens.iter();
            let is_there = screens.any(|screen| screen.id == *id);
            (!is_there).then_some(Obstacle::NoSuchScreen)
        }
        Order::Press(id) if !is_busy => {
            let plugin = page.as_ref().and_then(Page::screen);
            let plugin = plugin.and_then(|id| setup.screen(id));
            let mut actions = plugin.iter().flat_map(|(_, manifest)| &manifest.actions);
            let is_there = actions.any(|action| action.id == *id);
            (!is_there).then_some(Obstacle::NoSuchAction)
        }
        _ => None,
    }
}

/// Why nothing comes of a command. `rest`: how long the panel is still busy.
fn explain(visit: &Visit, order: &Order, obstacle: Obstacle, rest: Duration) -> Response {
    let why = match order {
        Order::Show(id) => {
            let mut screens = visit.state.setup.settings.screens.iter();
            screens.find(|its| its.id == *id).map(|its| {
                let why = why(visit, its);
                let helps = (obstacle == Obstacle::NeedsSetup).then(|| helps(visit, its));
                let helps = helps.flatten().unwrap_or_default();
                format!("{}.{helps}", why.trim_end_matches('.'))
            })
        }
        _ => None,
    };
    let (status, error, text) = match obstacle {
        Obstacle::NoClock => return no_clock(),
        Obstacle::NoSuchScreen => (
            StatusCode::NOT_FOUND,
            "no_such_plugin",
            "No plugin in the list has this id. GET /api/status names them all.",
        ),
        Obstacle::NoSuchAction => (
            StatusCode::NOT_FOUND,
            "no_such_button",
            "The plugin on the panel has no such button. GET /api/status names the buttons of each \
             plugin. Show the right plugin first.",
        ),
        Obstacle::Busy => (
            StatusCode::CONFLICT,
            "busy",
            "The panel gets another picture just now.",
        ),
        Obstacle::NothingToShow => (
            StatusCode::CONFLICT,
            "nothing_to_show",
            why.as_deref().unwrap_or(match order {
                Order::Press(_) => "There is nothing to do for this button now.",
                _ => "There is nothing to show now.",
            }),
        ),
        Obstacle::NeedsSetup => (
            StatusCode::CONFLICT,
            "needs_setup",
            why.as_deref()
                .unwrap_or("The plugin has to be set up first."),
        ),
        Obstacle::Failed => (
            StatusCode::CONFLICT,
            "failed",
            "The plugin cannot be drawn. The problems in GET /api/status say why.",
        ),
        Obstacle::Replaced => (
            StatusCode::CONFLICT,
            "replaced",
            "Something else came first, such as a press on the frame. Look at GET /api/status before \
             you try again.",
        ),
    };
    let rest = (obstacle == Obstacle::Busy).then_some(rest);
    refuse(status, error, text, rest)
}
