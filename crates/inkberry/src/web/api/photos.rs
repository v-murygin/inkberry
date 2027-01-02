//! The photos of a plugin: adding and deleting them, and how each lies on the panel.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Path, Request, State as Of};
use axum::http::header::HeaderMap;
use axum::http::{StatusCode, Uri};
use axum::response::Response;
use axum::routing::get;
use inkberry_core::data::Fit;
use inkberry_core::input::Entry;
use serde::Deserialize;
use serde_json::json;
use tokio::task::spawn_blocking;

use super::changes::{enter, no_such_plugin, said, with_turn, wrong};
use super::{MOMENT, True, answer, look, read, refuse, word};
use crate::web::Connection;
use crate::web::live::lock;
use crate::web::pages::Visit;
use crate::web::site::Site;
use crate::web::uploads::{Pieces, drawn, fitted, has, remove, take};

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/photos/{id}", get(list).post(add))
        .route("/photos/{id}/{name}", get(see).post(change))
}

async fn list(
    Of(site): Of<Arc<Site>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let visit = look(&site, &headers, &uri);
    let told = spawn_blocking(move || visit.photos_told(&id)).await; // it reads each file
    told.ok().flatten().map_or_else(no_such_plugin, answer)
}

/// How a photo lies on the panel. What is missing of `x`, `y` and `size` stays; if nobody has placed
/// it yet, it fills the panel from its middle.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Wish {
    fit: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    size: Option<f64>,
    delete: Option<True>,
}

impl Wish {
    /// None: it says nothing of that.
    fn entry(&self, visit: &Visit, id: &str, name: &str) -> Result<Option<Entry>, Response> {
        let Some(fit) = &self.fit else {
            return Ok(None);
        };
        let (_, now) = visit.fit(id, name);
        let (x, y, size) = now.unwrap_or((0.5, 0.5, 1.0));
        let number = |field: &str| match field {
            "x" => self.x.or(Some(x)),
            "y" => self.y.or(Some(y)),
            _ => self.size.or(Some(size)),
        };
        fitted(name, fit, number).map(Some).ok_or_else(|| {
            let text = "`fit`: One of `auto`, `whole`, `fill` and `hand`. With `hand`, `x` and `y` \
                        say from 0 to 1 which point of the photo is in the middle, and with a \
                        `size` of 1 it fills the panel.";
            wrong("fit", "unknown", text)
        })
    }

    fn has_place(&self) -> bool {
        self.x.or(self.y).or(self.size).is_some()
    }
}

fn no_such_photo() -> Response {
    let text = "The plugin has no photo with this name. GET /api/photos/{id} names them all.";
    refuse(StatusCode::NOT_FOUND, "no_such_photo", text, None)
}

/// The photo as the panel shows it, or as it would with what the address says. Nothing is changed.
async fn see(
    Of(site): Of<Arc<Site>>,
    Path((id, name)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
) -> Result<Response, Response> {
    if !has(&site, &id, &name) {
        return Err(no_such_photo());
    }
    let visit = look(&site, &headers, &uri);
    let number = |field| visit.query.get(field).and_then(|its| its.parse().ok());
    let wish = Wish {
        fit: visit.query.get("fit").map(str::to_owned),
        x: number("x"),
        y: number("y"),
        size: number("size"),
        delete: None,
    };
    let entry = wish.entry(&visit, &id, &name)?;
    let drawn = drawn(&site, id, name, entry).await;
    drawn.map_err(|status| match status {
        StatusCode::NOT_FOUND => no_such_photo(),
        _ => {
            let text = "The board could not draw the photo. Try again in a moment.";
            refuse(StatusCode::CONFLICT, "failed", text, None)
        }
    })
}

async fn change(
    Of(site): Of<Arc<Site>>,
    Path((id, name)): Path<(String, String)>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let wish: Wish = read(body)?;
    let is_hand = wish.fit.as_deref() == Some("hand");
    if wish.fit.is_some() == wish.delete.is_some() || wish.has_place() && !is_hand {
        let text = "Send either `fit`, with `x`, `y` and `size` only for `hand`, or `delete`.";
        return Err(refuse(StatusCode::BAD_REQUEST, "bad_request", text, None));
    }
    if !has(&site, &id, &name) {
        return Err(no_such_photo());
    }
    let visit = look(&site, &headers, &uri);
    let mut more = json!({ "id": id, "name": name });
    let draws = match wish.entry(&visit, &id, &name)? {
        Some(entry) => {
            if let Entry::Fit {
                fit: Some(fit @ Fit::Hand { .. }),
                ..
            } = &entry
                && let Some(size) = visit.size_told(&id, &name, *fit)
            {
                more["size"] = size.into();
            }
            enter(&site, &visit, &id, entry).await?
        }
        None => {
            let removing = |word| remove(&site, &id, &name, Some(word));
            with_turn(&site, &visit, removing).await?.1
        }
    };
    Ok(said(&site, draws, more))
}

/// Takes one photo, which is the whole body.
async fn add(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let mut pieces = Pieces::new(&connection, request);
    // Others wait for their turn, but the plugin itself can come on the panel with its first one.
    let is_first = {
        let state = lock(&site.state);
        state.photos.get(&id).is_some_and(Vec::is_empty)
    };
    if is_first && let Err(answer) = site.take_turn() {
        pieces.drain().await;
        return Err(answer);
    }
    let (word, drawn) = word();
    let word = is_first.then_some(word);
    let taken = take(&site, &connection, &id, word, &mut pieces).await;
    let name = taken.map_err(|(status, key)| {
        if is_first {
            site.give_turn_back();
        }
        not_taken(status, key)
    })?;
    let draws = match is_first {
        true => site.hear(drawn).await,
        false => Some(false),
    };
    Ok(said(&site, draws, json!({ "id": id, "name": name })))
}

/// `key`: as a page gets it.
fn not_taken(status: StatusCode, key: &str) -> Response {
    let (error, text) = match key {
        "gone" => return no_such_plugin(),
        "busy" => {
            let text = "Two other photos are on their way. Send one after the other.";
            return refuse(StatusCode::CONFLICT, "busy", text, Some(MOMENT));
        }
        "too_large" => (
            key,
            "The photo is too large: at most 6 MB and 2 million pixels. Make it about as large as the \
             panel, whose size is in GET /api/status.",
        ),
        "not_a_picture" => (
            key,
            "This is no picture that the board can read. Send a JPEG or a PNG.",
        ),
        "damaged" => (key, "The picture is damaged, or did not arrive whole."),
        "too_many" => (
            key,
            "The plugin has 50 photos, and more do not fit. POST /api/photos/{id}/{name} with \
             `delete` takes one away.",
        ),
        "card_full" => (key, "There is no room on the memory card."),
        _ => ("not_saved", "The board could not save the photo."),
    };
    refuse(status, error, text, None)
}
