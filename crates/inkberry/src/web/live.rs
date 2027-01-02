//! The panel as a page sees it: its picture, its light and its buttons.

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::DefaultBodyLimit;
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{MethodRouter, get, post};
use form_urlencoded::Serializer;
use inkberry_core::app::{Blink, Command, Event, Page};
use inkberry_core::image::{Frame, Palette};
use inkberry_core::job::JobRequest;
use inkberry_core::panel::Panel;
use inkberry_core::settings::Turn;
use serde::{Deserialize, Serialize};

use super::pages::form::Form;
use crate::display::{Display, png};
use crate::plugins::{Plugin, action_label, has_photos};
use crate::problems::Topic;
use crate::run::Report;

/// What every page with a panel needs, a module at `/live.js`.
pub const SCRIPT: &str = include_str!("../../pages/live.js");
/// What a virtual panel needs beside it, a module at `/virtual.js`.
pub const VIRTUAL: &str = include_str!("../../pages/virtual.js");
const LARGEST_INPUT: usize = 64 * 1024;
/// How often a virtual refresh looks whether it is still to go on.
const LOOK: Duration = Duration::from_millis(50);
/// The place of white in every palette.
const WHITE: u8 = 1;
/// What the inks look like, in the order of the palette with all of them. Those in colour are the ones that the
/// descriptions of the panels have measured for photos, beside this white.
const SOFT_MONO: [[u8; 3]; 2] = [[0x1e, 0x1f, 0x21], [0xe8, 0xe9, 0xe6]];
const SOFT_COLORS: [[u8; 3]; 7] = [
    [0x2e, 0x21, 0x35],
    [0xe8, 0xe9, 0xe6],
    [0xf8, 0xe5, 0x01],
    [0xa3, 0x22, 0x18],
    [0x28, 0x5f, 0xb9],
    [0x3e, 0x76, 0x54],
    [0xce, 0x6b, 0x0f], // nobody has measured orange: between yellow and red
];

/// Shared by the loop, which tells it everything with `note`, the display and the server.
pub struct Live {
    pub panel: Panel,
    /// What the picture is of; none before the first.
    pub page: Option<Page>,
    /// The one of its views that the picture has.
    pub view: Option<String>,
    pub status: Status,
    /// A PNG file.
    pub picture: Vec<u8>,
    /// As `App::is_busy` says it: the picture is about to become another one.
    pub is_busy: bool,
    /// Whether the panel may show the code for signing in, with Home or a notice. The page is no
    /// measure: it is the next one before the panel has drawn it.
    pub has_code: bool,
    /// Whether the panel draws Home or a notice, or did so last.
    draws_own: bool,
    /// When the last refresh began.
    began: Instant,
    /// Whether the page is one with a photo.
    is_photo: bool,
}

/// What a page shows beside the picture.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    /// Grows with every picture.
    pub version: u64,
    /// How many seconds the refresh takes that runs now.
    pub drawing: Option<u32>,
    pub light: bool,
    /// How often it has gone on. Most refreshes are over before the page looks again.
    pub lights: u64,
    /// How many there have been.
    pub blinks: u64,
    /// The last one.
    pub blink: Option<Blink>,
    /// The id of the screen on the panel; none with Home or a notice.
    pub screen: Option<String>,
    /// Pairs of id and label, like the next.
    pub screens: Vec<(String, String)>,
    pub actions: Vec<(String, String)>,
    /// Pairs of name and label, which is empty if the button does nothing.
    pub buttons: Vec<(String, String)>,
}

/// What a page sends.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Input {
    Button {
        /// In the row, from 0.
        place: usize,
        down: bool,
    },
    Command(Command),
}

impl From<Input> for Event {
    fn from(input: Input) -> Event {
        match input {
            Input::Button { place, down } => Event::Button { place, down },
            Input::Command(command) => Event::Command(command),
        }
    }
}

/// The colours of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inks {
    /// For the dev page. Photos have those of the panel's inks, or nobody could judge them.
    Pure,
    /// Those of the panel's inks, for the phone.
    Soft,
}

impl Live {
    /// The picture is white at first. `screens` are pairs of id and label.
    pub fn new(panel: Panel, screens: Vec<(String, String)>) -> Live {
        Live {
            page: None,
            view: None,
            status: Status {
                version: 0,
                drawing: None,
                light: false,
                lights: 0,
                blinks: 0,
                blink: None,
                screen: None,
                screens,
                actions: Vec::new(),
                buttons: buttons(&panel, &[]),
            },
            picture: blank(panel.whole(), panel.palette),
            is_busy: false,
            has_code: false,
            draws_own: false,
            began: Instant::now(),
            is_photo: false,
            panel,
        }
    }

    /// For another setup.
    pub fn renew(&mut self, panel: Panel, screens: Vec<(String, String)>) {
        self.status.screens = screens;
        if self.panel.buttons != panel.buttons {
            self.status.buttons = buttons(&panel, &[]);
        }
        self.panel = panel;
        if self.status.version == 0 {
            self.picture = blank(self.panel.whole(), self.panel.palette);
        }
    }

    /// The panel shows another picture or begins to draw it, a PNG file. Gives the last one.
    pub fn show(&mut self, mut picture: Vec<u8>) -> Vec<u8> {
        self.status.version += 1;
        if self.is_photo {
            soften(&mut picture, self.panel.palette);
        }
        mem::replace(&mut self.picture, picture)
    }

    /// What is left of the refresh that runs now.
    pub fn left(&self) -> Duration {
        let whole = self.status.drawing.unwrap_or_default();
        Duration::from_secs(whole.into()).saturating_sub(self.began.elapsed())
    }

    fn time(&self, fast: bool) -> Duration {
        let fast = self.panel.fast.filter(|_| fast);
        fast.unwrap_or(self.panel.normal)
    }

    fn drawn(&mut self, page: &Page, plugin: &Plugin, request: &JobRequest) {
        let (view, lang) = (request.view.as_deref(), &request.locale.lang);
        let actions = plugin.manifest.actions.iter();
        self.status.actions = actions
            .map(|action| (action.id.clone(), action_label(plugin, action, view, lang)))
            .collect();
        self.status.screen = page.screen().map(str::to_owned);
        self.page = Some(page.clone());
        self.view = request.view.clone();
        self.is_photo = has_photos(&plugin.manifest, &request.data);
    }
}

/// White all over, a PNG file.
pub(super) fn blank((width, height): (u32, u32), palette: Palette) -> Vec<u8> {
    png(&Frame {
        width,
        height,
        palette,
        pixels: vec![WHITE; (width * height) as usize],
    })
}

/// The names of the panel's buttons with what `line` says about them, if it says something.
fn buttons(panel: &Panel, line: &[(String, String)]) -> Vec<(String, String)> {
    let mut texts = line.iter().map(|(_, text)| text.clone());
    let buttons = panel.buttons.iter().cloned();
    buttons
        .map(|name| (name, texts.next().unwrap_or_default()))
        .collect()
}

pub(crate) fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().expect("nobody fails while holding it")
}

/// Takes over what a page can see. The picture itself comes from the display.
pub fn note(live: &Mutex<Live>, report: &Report) {
    let live = &mut *lock(live);
    match report {
        Report::Drawn {
            page,
            plugin,
            request,
            ..
        } => live.drawn(page, plugin, request),
        Report::List { buttons: line, .. } => live.status.buttons = buttons(&live.panel, line),
        Report::Busy(is_busy) => live.is_busy = *is_busy,
        Report::Showing { fast, is_own } => {
            live.status.drawing = Some(live.time(*fast).as_secs_f64().round() as u32);
            live.draws_own = *is_own;
            live.began = Instant::now();
            live.has_code |= is_own;
        }
        Report::Shown { .. } => {
            live.status.drawing = None;
            live.has_code = live.draws_own;
        }
        Report::Trouble {
            topic: Topic::Panel,
            cause: Some(_),
            ..
        } => live.status.drawing = None,
        Report::Light(on) => {
            live.status.light = *on;
            live.status.lights += u64::from(*on);
        }
        Report::Blink(blink) => {
            live.status.blinks += 1;
            live.status.blink = Some(*blink);
        }
        _ => {}
    }
}

/// Has the pages show what the display shows, from the moment when it begins with it.
pub struct Mirror {
    pub display: Box<dyn Display>,
    pub live: Arc<Mutex<Live>>,
}

impl Display for Mirror {
    fn show(&mut self, frame: &Frame, turn: Turn, fast: bool) -> Result<(), String> {
        // Nobody has to wait for the seconds that the panel takes. `Status::drawing` tells of them.
        let last = lock(&self.live).show(png(frame));
        let shown = self.display.show(frame, turn, fast);
        if shown.is_err() {
            lock(&self.live).show(last);
        }
        shown
    }
}

/// Shows pictures on a page only, and takes the time of `Live::panel` for it.
pub struct VirtualPanel {
    pub live: Arc<Mutex<Live>>,
}

impl Display for VirtualPanel {
    fn show(&mut self, frame: &Frame, _: Turn, fast: bool) -> Result<(), String> {
        let picture = png(frame);
        let start = Instant::now();
        // The panel can become a faster one meanwhile.
        while start.elapsed() < lock(&self.live).time(fast) {
            sleep(LOOK);
        }
        lock(&self.live).show(picture);
        Ok(())
    }
}

/// `GET /status`, `GET /picture` and `POST /input`, which also takes the form of a page without
/// script. `send` must not wait: the server has only one thread.
pub fn routes(
    live: Arc<Mutex<Live>>,
    inks: Inks,
    send: impl Fn(Input) + Clone + Send + Sync + 'static,
) -> Router {
    let (shown, pressed) = (live.clone(), live.clone());
    let status = move || to_json(&lock(&shown).status);
    let input = async move |body: Bytes| {
        let filled = from_form(&Form::parse(&body), &lock(&pressed).status);
        if let Some((inputs, next)) = filled {
            inputs.into_iter().for_each(send);
            return Redirect::to(&next).into_response();
        }
        let input = serde_json::from_slice(&body).map_err(|error| error.to_string());
        pass_on(input, send)
    };
    routes_with(live, inks, status, post(input))
}

/// A page with nothing but the panel and its buttons, for `run --virtual`.
pub fn panel_alone(
    live: Arc<Mutex<Live>>,
    send: impl Fn(Input) + Clone + Send + Sync + 'static,
) -> Router {
    routes(live, Inks::Soft, send)
        .route(
            "/",
            get(async || Html(include_str!("../../pages/virtual.html"))),
        )
        .route("/live.js", script(SCRIPT))
        .route("/virtual.js", script(VIRTUAL))
}

pub(super) fn script(content: &'static str) -> MethodRouter {
    let kind = [(CONTENT_TYPE, "text/javascript; charset=utf-8")];
    get(async move || (kind, content))
}

/// The inputs of a form and where it leads. None: it is no such form.
fn from_form(form: &Form, status: &Status) -> Option<(Vec<Input>, String)> {
    let start = "/".to_owned();
    if let Some(button) = form.get("button") {
        let place = status.buttons.iter().position(|(name, _)| name == button);
        let Some(place) = place else {
            return Some((Vec::new(), start));
        };
        let mut query = Serializer::for_suffix("/?".to_owned(), 2);
        query.append_pair("pressed", button);
        query.append_pair("blinks", &status.blinks.to_string());
        let inputs = [true, false].map(|down| Input::Button { place, down });
        return Some((inputs.into(), query.finish()));
    }
    let command = match (form.get("show"), form.get("do")) {
        (Some(id), _) => {
            let is_known = status.screens.iter().any(|(screen, _)| screen == id);
            is_known.then(|| Command::Show(id.to_owned()))
        }
        (None, Some("next")) => Some(Command::Next),
        (None, Some("refresh")) => Some(Command::Refresh),
        (None, Some("list")) => Some(Command::List),
        (None, Some(_)) => None,
        (None, None) => return None,
    };
    let inputs = command.into_iter().map(Input::Command);
    Some((inputs.collect(), start))
}

/// The answer to an input that came from a script.
pub(super) fn pass_on<I>(input: Result<I, String>, send: impl Fn(I)) -> Response {
    match input {
        Ok(input) => {
            send(input);
            StatusCode::NO_CONTENT.into_response()
        }
        Err(reason) => (StatusCode::BAD_REQUEST, reason).into_response(),
    }
}

/// The same for a page with a longer status and more inputs.
pub(super) fn routes_with(
    live: Arc<Mutex<Live>>,
    inks: Inks,
    status: impl Fn() -> Vec<u8> + Clone + Send + Sync + 'static,
    input: MethodRouter,
) -> Router {
    let status = async move || ([(CONTENT_TYPE, "application/json")], status());
    let picture = async move || {
        let (mut picture, palette) = {
            let live = lock(&live);
            (live.picture.clone(), live.panel.palette)
        };
        if inks == Inks::Soft {
            soften(&mut picture, palette);
        }
        let headers = [(CONTENT_TYPE, "image/png"), (CACHE_CONTROL, "no-store")];
        (headers, picture)
    };
    Router::new()
        .route("/status", get(status))
        .route("/picture", get(picture))
        .route("/input", input)
        .layer(DefaultBodyLimit::max(LARGEST_INPUT))
}

pub(super) fn to_json(status: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(status).expect("a status has only text as keys")
}

/// Gives a PNG file of `display::png` the colours of the panel's inks. Its pixels are places in a
/// list of colours, which is the only thing that changes.
pub fn soften(png: &mut [u8], palette: Palette) {
    let (pure, soft): (_, &[[u8; 3]]) = match palette {
        Palette::Mono => (palette.colors(), &SOFT_MONO),
        _ => (Palette::Acep7.colors(), &SOFT_COLORS),
    };
    let mut chunk = 8; // the first one, after the signature
    while let Some(&[a, b, c, d, ref kind @ ..]) = png.get(chunk..chunk + 8) {
        let is_list = kind == b"PLTE";
        let length = u32::from_be_bytes([a, b, c, d]) as usize;
        let end = (chunk + 8).saturating_add(length);
        if end.saturating_add(4) > png.len() {
            return; // it is damaged
        }
        if is_list {
            let (colors, _) = png[chunk + 8..end].as_chunks_mut::<3>();
            for color in colors {
                if let Some(ink) = pure.iter().position(|pure| pure == color) {
                    *color = soft[ink];
                }
            }
            let sum = checksum(&png[chunk + 4..end]).to_be_bytes();
            png[end..end + 4].copy_from_slice(&sum);
            return;
        }
        chunk = end + 4;
    }
}

/// The CRC-32 that ends every part of a PNG file.
fn checksum(bytes: &[u8]) -> u32 {
    let shift = |sum: u32, _| (sum >> 1) ^ (0xedb8_8320 * (sum & 1));
    !bytes
        .iter()
        .fold(!0, |sum, &byte| (0..8).fold(sum ^ u32::from(byte), shift))
}
