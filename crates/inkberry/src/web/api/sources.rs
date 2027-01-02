//! What plugins show that comes from the people themselves: calendars and photos.

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Path, Request, State as Of};
use axum::http::header::HeaderMap;
use axum::http::{StatusCode, Uri};
use axum::response::Response;
use axum::routing::post;
use inkberry_core::change::Change;
use inkberry_core::settings::Calendar;
use serde::Deserialize;
use serde_json::json;

use super::changes::{edit, no_such_plugin, said, save, wrong};
use super::{MOMENT, look, read, refuse, word};
use crate::web::Connection;
use crate::web::live::lock;
use crate::web::site::Site;
use crate::web::uploads::{Pieces, take};

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/calendars", post(connect))
        .route("/photos/{id}", post(add_photo))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewCalendar {
    link: String,
    /// None: that which the calendar gives itself.
    name: Option<String>,
    /// The ids of the plugins that show it. None: all that can.
    shown_by: Option<Vec<String>>,
}

/// Opens the link and saves it, if there is a calendar. The link is in no answer.
async fn connect(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let sent: NewCalendar = read(body)?;
    let visit = look(&site, &headers, &uri);
    let all: Vec<_> = visit.choosers().cloned().collect();
    let shown_by = sent.shown_by.unwrap_or_else(|| all.clone());
    if !shown_by.iter().all(|id| all.contains(id)) {
        let text = format!(
            "`shown_by`: These plugins in the list choose their calendars: `{}`.",
            all.join("`, `")
        );
        return Err(wrong("shown_by", "unknown", &text));
    }
    let opened = visit.open(&site, &sent.link).await;
    let opened = opened.map_err(|(key, text)| wrong("link", key, &format!("`link`: {text}")))?;
    let name = sent.name.unwrap_or(opened.name);
    let more = json!({ "name": name.trim(), "events": opened.events });
    let change = Change::Calendar {
        calendar: Calendar {
            name,
            source: opened.source,
        },
        replaces: false,
        shown_by,
    };
    let edit = edit(change, &visit.state.setup.settings);
    let (_, draws) = save(&site, &visit, vec![edit]).await?;
    Ok(said(&site, draws, more))
}

/// Takes one photo, which is the whole body.
async fn add_photo(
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
            "The plugin has 50 photos, and more do not fit. One has to go first.",
        ),
        "card_full" => (key, "There is no room on the memory card."),
        _ => ("not_saved", "The board could not save the photo."),
    };
    refuse(status, error, text, None)
}
