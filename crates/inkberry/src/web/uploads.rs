//! The photos of a plugin: takes them from phones, shows and changes them. A photo comes in pieces,
//! because it is larger than anything else that phones send.

use std::future::poll_fn;
use std::io::{self, ErrorKind, Read};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{ConnectInfo, Path, Request, State as Of};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
use axum::http::{StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use inkberry_core::change::Refusal;
use inkberry_core::data::{Fit, Shared};
use inkberry_core::input::Entry;
use serde_json::json;
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot};
use tokio::task::spawn_blocking;
use tokio::time::timeout;

use super::Connection;
use super::auth::Phone;
use super::live::lock;
use super::pages::form::Form;
use super::pages::{self, photo_page};
use super::site::{JSON, Site, status};
use crate::fetch::escape_all;
use crate::photos::{self, Held, MOST_BYTES, Photos};
use crate::run::{Draft, Subject, Word};

/// How many come at once. Each has a place from its first byte to the answer.
pub(super) const PLACES: usize = 2;
/// What is read of a body. More than a photo may have, so that who sends a little too much hears
/// why: an answer before the end of a request can get lost.
const MOST: usize = MOST_BYTES as usize + (2 << 20);
/// How many pieces wait in memory for the card.
pub(super) const PIECES: usize = 4;
/// Of a picture whose address changes with it. The name of a photo is never used twice.
const KEEP: HeaderValue = HeaderValue::from_static("private, max-age=86400");

/// Why a photo was not taken: the status, and the key of a sentence as the whole answer.
pub(super) type Refused = (StatusCode, &'static str);

const GONE: Refused = (StatusCode::NOT_FOUND, "gone");
const BUSY: Refused = (StatusCode::SERVICE_UNAVAILABLE, "busy");
const FAILED: Refused = (StatusCode::INTERNAL_SERVER_ERROR, "failed");

/// Goes inside of what looks at the cookie, but not of `whole`, which would read all of a body.
pub(super) fn long_routes() -> Router<Arc<Site>> {
    Router::new().route("/photos/{screen}", post(upload))
}

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/photos/{screen}/{name}", get(photo).post(change_photo))
        .route("/photos/{screen}/{name}/plain", get(plain))
}

/// Takes one photo, which is the whole body. The answer has its name and the address of its page.
async fn upload(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    Path(screen): Path<String>,
    request: Request,
) -> Response {
    let mut pieces = Pieces::new(&connection, request);
    match take(&site, &connection, &screen, None, &mut pieces).await {
        Ok(name) => {
            let added = json!({ "name": name, "page": photo_page(&screen, &name) }).to_string();
            (StatusCode::CREATED, [(CONTENT_TYPE, JSON)], added).into_response()
        }
        Err(refused) => refused.into_response(),
    }
}

/// Takes in the photo that is on its way. Gives its name. `drawn` as in `Message::Upload`.
pub(super) async fn take(
    site: &Site,
    connection: &Connection,
    screen: &str,
    drawn: Option<Word>,
    pieces: &mut Pieces,
) -> Result<String, Refused> {
    let (held, place) = match hold(site, screen, pieces).await {
        Ok(held) => held,
        Err(refused) => {
            pieces.drain().await;
            return Err(refused);
        }
    };
    connection.wait_for_answer();
    let (answer, answered) = oneshot::channel();
    let answer = Box::new(move |result| {
        drop(place);
        let _ = answer.send(result); // the phone may have gone
    });
    (site.links.upload)((screen.to_owned(), held, drawn, answer));
    match timeout(connection.limits.answer, answered).await {
        Ok(Ok(result)) => result.map_err(|refusal| refused(&refusal)),
        _ => Err(FAILED),
    }
}

fn refused(refusal: &photos::Refusal) -> Refused {
    use photos::Refusal;
    match refusal {
        Refusal::TooManyBytes | Refusal::TooManyPixels => {
            (StatusCode::PAYLOAD_TOO_LARGE, "too_large")
        }
        Refusal::NotAPicture => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_a_picture"),
        Refusal::Damaged => (StatusCode::UNPROCESSABLE_ENTITY, "damaged"),
        Refusal::TooMany => (StatusCode::CONFLICT, "too_many"),
        Refusal::CardFull => (StatusCode::INSUFFICIENT_STORAGE, "card_full"),
        Refusal::Gone => GONE,
        Refusal::Failed(_) => FAILED,
    }
}

/// Brings a photo to the card while it comes. A thread writes it, so a slow card or phone holds up
/// nobody else.
async fn hold(
    site: &Site,
    screen: &str,
    pieces: &mut Pieces,
) -> Result<(Held, OwnedSemaphorePermit), Refused> {
    let photos = {
        let state = lock(&site.state);
        let (_, manifest) = state.setup.screen(screen).ok_or(GONE)?;
        let folder = Photos::new(&state.data, screen).ok();
        let folder = folder.filter(|_| manifest.uses.contains(&Shared::Photos));
        folder.ok_or(GONE)?
    };
    let place = site.places.clone().try_acquire_owned().map_err(|_| BUSY)?;
    let (sender, arriving) = mpsc::channel(PIECES);
    let holding = spawn_blocking(move || (photos.hold(Arriving::new(arriving)), place));
    // Whoever does not want the rest has a reason, which is the result.
    while let Some(piece) = pieces.next().await
        && sender.send(piece).await.is_ok()
    {}
    if pieces.end == Some(End::Whole) {
        let _ = sender.send(Bytes::new()).await;
    }
    drop(sender);
    let (held, place) = holding.await.map_err(|_| FAILED)?;
    let held = held.map_err(|refusal| refused(&refusal))?;
    Ok((held, place))
}

/// The body of a request.
pub(super) struct Pieces {
    pub body: Body,
    /// How long nothing may come.
    pub patience: Duration,
    pub end: Option<End>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    Whole,
    /// The phone has gone or is silent.
    Cut,
}

impl Pieces {
    /// Those of a photo.
    pub fn new(connection: &Connection, request: Request) -> Pieces {
        connection.expect(MOST);
        Pieces {
            body: request.into_body(),
            patience: connection.limits.request,
            end: None,
        }
    }

    /// Reads the rest for nothing, or the answer could get lost.
    pub async fn drain(&mut self) {
        while self.next().await.is_some() {}
    }

    /// Never an empty one. None: `end` says why.
    pub async fn next(&mut self) -> Option<Bytes> {
        while self.end.is_none() {
            let frame = poll_fn(|context| Pin::new(&mut self.body).poll_frame(context));
            match timeout(self.patience, frame).await {
                Ok(Some(Ok(frame))) => match frame.into_data() {
                    Ok(piece) if !piece.is_empty() => return Some(piece),
                    _ => {}
                },
                Ok(None) => self.end = Some(End::Whole),
                Ok(Some(Err(_))) | Err(_) => self.end = Some(End::Cut),
            }
        }
        None
    }
}

/// What comes through the channel, for the thread that writes it. An empty piece is the end; if the
/// channel ends without one, a part is missing.
pub(super) struct Arriving {
    arriving: mpsc::Receiver<Bytes>,
    rest: Bytes,
}

impl Arriving {
    pub fn new(arriving: mpsc::Receiver<Bytes>) -> Arriving {
        let rest = Bytes::new();
        Arriving { arriving, rest }
    }
}

impl Read for Arriving {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.rest.is_empty() {
            let next = self.arriving.blocking_recv();
            self.rest = next.ok_or(ErrorKind::UnexpectedEof)?;
        }
        let length = self.rest.len().min(buffer.len());
        buffer[..length].copy_from_slice(&self.rest.split_to(length));
        Ok(length)
    }
}

/// How the panel shows a photo; with `?fit=` and its place as it would then. An address with `?v=`
/// can be kept.
async fn photo(
    Of(site): Of<Arc<Site>>,
    Path((screen, name)): Path<(String, String)>,
    uri: Uri,
) -> Result<Response, StatusCode> {
    if !has(&site, &screen, &name) {
        return Err(StatusCode::NOT_FOUND);
    }
    let query = Form::parse(uri.query().unwrap_or_default().as_bytes());
    let entry = match query.get("fit") {
        Some(_) => Some(typed(&name, &query).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?),
        None => None,
    };
    let mut picture = drawn(&site, screen, name, entry).await?;
    if query.get("v").is_some() {
        picture.headers_mut().insert(CACHE_CONTROL, KEEP);
    }
    Ok(picture)
}

/// How the panel shows a photo, with `entry` as it would then.
pub(super) async fn drawn(
    site: &Site,
    screen: String,
    name: String,
    entry: Option<Entry>,
) -> Result<Response, StatusCode> {
    let picture = site.picture(|answer| Draft {
        settings: None,
        of: Subject::Screen(screen),
        photo: Some(name),
        entry,
        answer,
    });
    let picture = picture.await?;
    if picture.status() == StatusCode::NO_CONTENT {
        return Err(StatusCode::NOT_FOUND); // it has gone in this moment
    }
    Ok(picture)
}

/// A photo as it lies on the card, for whoever moves it.
async fn plain(
    Of(site): Of<Arc<Site>>,
    Path((screen, name)): Path<(String, String)>,
) -> Result<Response, StatusCode> {
    if !has(&site, &screen, &name) {
        return Err(StatusCode::NOT_FOUND);
    }
    let photos = Photos::new(&lock(&site.state).data, &screen);
    let photos = photos.map_err(|_| StatusCode::NOT_FOUND)?;
    let read = spawn_blocking(move || {
        let mut file = Vec::new();
        photos.open(&name)?.read_to_end(&mut file)?;
        io::Result::Ok(file)
    });
    let failed = |_| StatusCode::INTERNAL_SERVER_ERROR;
    let file = read.await.map_err(failed)?;
    let file = file.map_err(|_| StatusCode::NOT_FOUND)?;
    let png = HeaderValue::from_static("image/png");
    Ok(([(CONTENT_TYPE, png), (CACHE_CONTROL, KEEP)], file).into_response())
}

/// The button `delete`, or the choice of `typed`.
async fn change_photo(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    Path((screen, name)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let mut form = Form::parse(&body);
    let refusal = match change(&site, &screen, &name, &form).await {
        Ok(address) => return Redirect::to(&address).into_response(),
        Err(refusal) => refusal,
    };
    let status = status(&refusal);
    let mut visit = site.visit(Some(phone), &headers, &uri, String::new());
    form.of_photo(screen, name);
    visit.refuse(form, refusal);
    (status, Html(pages::again(&visit))).into_response()
}

/// Gives the address to go on with.
async fn change(site: &Site, screen: &str, name: &str, form: &Form) -> Result<String, Refusal> {
    if form.get("delete").is_some() {
        remove(site, screen, name, None).await?;
        return Ok(format!("/plugins/{}?deleted", escape_all(screen)));
    }
    if !has(site, screen, name) {
        return Err(Refusal::Gone);
    }
    let entry = typed(name, form).ok_or_else(|| Refusal::Wrong {
        field: "fit".to_owned(),
        reason: "unknown",
    })?;
    let draws = site.enter(screen.to_owned(), entry).await?;
    let saved = if draws { "draws" } else { "still" };
    Ok(format!("{}?saved={saved}", photo_page(screen, name)))
}

/// Deletes a photo. `drawn` as in `Message::RemovePhoto`.
pub(super) async fn remove(
    site: &Site,
    screen: &str,
    name: &str,
    drawn: Option<Word>,
) -> Result<(), Refusal> {
    let (answer, answered) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.remove_photo)((screen.to_owned(), name.to_owned(), drawn, answer));
    let nobody = |_| Err("nobody has answered".to_owned());
    let removed = answered.await.unwrap_or_else(nobody);
    removed.map_err(Refusal::NotSaved)
}

pub(super) fn has(site: &Site, screen: &str, name: &str) -> bool {
    let state = lock(&site.state);
    let photos = state.photos.get(screen);
    photos.is_some_and(|names| names.iter().any(|its| its == name))
}

/// `fit`, with `x`, `y` and `size` as `fitted` takes them. Without script those can come with every
/// choice.
fn typed(name: &str, form: &Form) -> Option<Entry> {
    fitted(name, form.get("fit")?, |field| {
        form.get(field)?.parse().ok()
    })
}

/// `fit` is `auto`, `whole`, `fill` or `hand`, the last one with `x`, `y` and `size`. None: there is
/// no such way to show it.
pub(super) fn fitted(name: &str, fit: &str, number: impl Fn(&str) -> Option<f64>) -> Option<Entry> {
    let fit = match fit {
        "auto" => None,
        "whole" => Some(Fit::Whole),
        "fill" => Some(Fit::Fill),
        "hand" => Some(Fit::Hand {
            x: number("x")?,
            y: number("y")?,
            size: number("size")?,
        }),
        _ => return None,
    };
    let photo = name.to_owned();
    let is_sound = fit.is_none_or(|fit| fit.is_sound());
    is_sound.then_some(Entry::Fit { photo, fit })
}
