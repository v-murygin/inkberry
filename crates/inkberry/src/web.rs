//! The web server and what protects its pages.

pub mod advice;
mod api;
pub mod auth;
mod connection;
pub mod dev;
pub mod live;
pub mod multipart;
pub mod others;
pub mod pages;
pub mod site;
mod uploads;

use std::net::IpAddr;

use axum::Router;
use axum::extract::Request;
use axum::extract::connect_info::ConnectInfo;
use axum::http::header::{
    CACHE_CONTROL, CONNECTION, CONTENT_SECURITY_POLICY, HOST, HeaderName, HeaderValue, ORIGIN,
    REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};

pub use connection::{Connection, Limits, serve, whole};
use inkberry_core::home::HOME_ENDINGS;

/// What a page may load and where its forms may go: only here.
const POLICY: HeaderValue = HeaderValue::from_static(
    "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
     img-src 'self' data: blob:; connect-src 'self'; form-action 'self'; base-uri 'none'; \
     frame-ancestors 'none'",
);

/// Refuses unknown host names, and changes that do not come from its own pages. Otherwise other
/// websites could reach the server through the browser of someone who visits them. `is_own` gets the
/// host with its port.
pub fn guarded(
    router: Router,
    is_own: impl Fn(&str) -> bool + Clone + Send + Sync + 'static,
) -> Router {
    router.layer(middleware::from_fn(move |request, next| {
        guard(is_own.clone(), request, next)
    }))
}

/// For pages on this port that only this computer may open.
pub fn for_this_computer(router: Router, port: u16) -> Router {
    let hosts = ["localhost", "127.0.0.1"].map(|host| format!("{host}:{port}"));
    guarded(router, move |host| hosts.iter().any(|own| own == host))
}

/// What the home network gets: guarded, and with pages that run nothing foreign and leave no copy
/// in the browser. A route that may be kept says so itself with `Cache-Control`. `here`: the program
/// runs on the computer of its user, whose browser may call it `localhost`.
pub fn for_phones(router: Router, name: &str, here: bool) -> Router {
    let name = name.to_owned();
    let router = guarded(router, move |host| {
        is_own(host, &name) || (here && without_port(host).eq_ignore_ascii_case("localhost"))
    });
    router.layer(middleware::map_response(async |mut answer: Response| {
        let headers = answer.headers_mut();
        headers.insert(CONTENT_SECURITY_POLICY, POLICY);
        let no_store = HeaderValue::from_static("no-store");
        headers.entry(CACHE_CONTROL).or_insert(no_store);
        answer
    }))
}

async fn guard(is_own: impl Fn(&str) -> bool, request: Request, next: Next) -> Response {
    let mut answer = match refusal(&request, is_own) {
        Some(refusal) => (StatusCode::FORBIDDEN, refusal).into_response(),
        None => next.run(request).await,
    };
    protect(answer.headers_mut());
    answer
}

fn refusal(request: &Request, is_own: impl Fn(&str) -> bool) -> Option<Response> {
    let header = |name: HeaderName| request.headers().get(name)?.to_str().ok();
    let host = header(HOST).unwrap_or_default();
    if !is_own(host) {
        return Some(right_address(request.extensions().get()));
    }
    let own = format!("http://{host}");
    if !request.method().is_safe() && header(ORIGIN) != Some(&own) {
        let reason = "changes are accepted only from this server's own pages";
        return Some(reason.into_response());
    }
    None
}

fn protect(headers: &mut HeaderMap) {
    // Not `no-referrer`: with that, browsers send our own forms with `Origin: null`.
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    // The limits count for a connection, so each has one request.
    headers.insert(CONNECTION, HeaderValue::from_static("close"));
}

/// Leads someone with an unknown name to the address that this name stands for.
fn right_address(connection: Option<&ConnectInfo<Connection>>) -> Response {
    let Some(ConnectInfo(connection)) = connection else {
        return "unknown host name".into_response();
    };
    let address = format!("http://{}/", connection.to);
    let page = format!(
        "<!doctype html><meta name=\"viewport\" content=\"width=device-width\">\
         <title>Inkberry</title><p>Inkberry: <a href=\"{address}\">{address}</a>"
    );
    Html(page).into_response()
}

/// Whether a host, with or without a port, is this board: an address, or its name, alone or with an
/// ending from `HOME_ENDINGS`, which no other website can have. When a name is taken, `.local` gets a
/// number: `pi-2.local`.
pub fn is_own(host: &str, name: &str) -> bool {
    let host = without_port(host);
    if let Some(address) = host.strip_prefix('[') {
        let address = address.strip_suffix(']').map(str::parse);
        return matches!(address, Some(Ok(IpAddr::V6(_))));
    }
    if matches!(host.parse(), Ok(IpAddr::V4(_))) {
        return true;
    }
    let (host, name) = (host.to_lowercase(), name.to_lowercase());
    let Some(ending) = host.strip_prefix(&name).filter(|_| !name.is_empty()) else {
        return false;
    };
    let number = ending
        .strip_prefix('-')
        .and_then(|rest| rest.strip_suffix(".local"));
    let is_known = ending.is_empty() || HOME_ENDINGS.contains(&ending);
    is_known || number.is_some_and(|number| number.parse::<u16>().is_ok())
}

fn without_port(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        _ => host,
    }
}
