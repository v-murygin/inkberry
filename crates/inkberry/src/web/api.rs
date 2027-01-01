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
use axum::routing::{any, post};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::Connection;
use super::auth::{Ask, DIGITS, Denied, computer, digits};
use super::live::lock;
use super::site::{JSON, Site, browser};

/// More than a code and a name need.
const LARGEST_ACCESS: usize = 1024;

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
        .route("/api/", any(no_such_route))
        .route("/api/{*path}", any(no_such_route))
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
