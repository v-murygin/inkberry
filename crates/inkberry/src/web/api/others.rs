//! The plugins that there are: what the board has and the list offers, and how a program installs,
//! updates and deletes those by other people. It reads first and agrees then, with the same checks as
//! on the pages.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Request, State as Of};
use axum::http::header::HeaderMap;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;
use serde_json::json;
use tokio::time::{Instant, sleep, timeout};

use super::{PATIENCE, answer, look, read, refuse, whole_seconds};
use crate::others::{Fault, Look, Seen, Wanted};
use crate::web::Connection;
use crate::web::live::lock;
use crate::web::others::{Checked, Open, Step, start, take_file};
use crate::web::pages::others::{Own, follows, place_name, source_name};
use crate::web::site::Site;

/// Between two looks whether a plugin has been read.
const LOOKS_EVERY: Duration = Duration::from_millis(250);

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/catalog", get(catalog).post(look_again))
        .route("/install", get(state).post(install))
        .route("/install/file", post(by_file))
        .route("/uninstall", post(uninstall))
}

/// The list asks the internet about once a day, and then a program waits for it.
async fn catalog(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let _ = timeout(PATIENCE, site.look(Look::Daily)).await; // else `store` says that it loads
    answer(look(&site, &headers, &uri).catalog_told())
}

/// "Try again", and "Look for a new version" for all of them.
async fn look_again(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let _ = timeout(PATIENCE, site.look(Look::Now)).await;
    answer(look(&site, &headers, &uri).catalog_told())
}

/// Exactly one of them.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Wish {
    /// Of an entry in the list.
    Id(String),
    Link(String),
    /// The id of an installed plugin.
    Update(String),
    /// The SHA-256 of what was read.
    Agree(String),
}

/// What the program of a request needs for its answer.
struct Asking<'a> {
    site: &'a Arc<Site>,
    headers: &'a HeaderMap,
    uri: &'a Uri,
}

impl Asking<'_> {
    fn told(&self, fault: &Fault) -> Response {
        let visit = look(self.site, self.headers, self.uri);
        let mut told = visit.fault_told(fault);
        let status = match fault {
            Fault::Busy => {
                told["error"] = "busy".into();
                told["retry_after"] = whole_seconds(PATIENCE).into();
                StatusCode::CONFLICT
            }
            _ => {
                told["error"] = "not_installed".into();
                StatusCode::UNPROCESSABLE_ENTITY
            }
        };
        (status, answer(told)).into_response()
    }

    /// Waits until the check with this token has an end, but not for ever.
    async fn what_was_read(&self, token: &str) -> Response {
        let start = Instant::now();
        loop {
            let Some(its) = self.site.checked(token) else {
                return nothing_read();
            };
            match its.step {
                Step::Ready(staged) => {
                    let visit = look(self.site, self.headers, self.uri);
                    let plugins = staged.offers.iter().map(|offer| visit.offer_told(offer));
                    let plugins = plugins.collect::<Vec<_>>();
                    return answer(json!({ "result": "read", "plugins": plugins }));
                }
                Step::Failed(fault) => return self.told(&fault),
                // Somebody has pressed the button on its card at the same time.
                Step::Installed(id) => return installed(&id),
                Step::Reading if start.elapsed() < PATIENCE => sleep(LOOKS_EVERY).await,
                Step::Reading => {
                    let pending = json!({ "result": "pending" });
                    return (StatusCode::ACCEPTED, answer(pending)).into_response();
                }
            }
        }
    }
}

fn nothing_read() -> Response {
    let text = "No plugin with these files has been read, or it was too long ago. Send its `id`, \
                `link` or `update` again, or its file, and then agree to the new `sha256`.";
    refuse(StatusCode::NOT_FOUND, "nothing_read", text, None)
}

fn installed(id: &str) -> Response {
    answer(json!({ "result": "installed", "id": id }))
}

fn not_by_others() -> Response {
    let text = "No plugin by somebody else has this id. GET /api/catalog names them all. Those that \
                are built in come and go with Inkberry.";
    refuse(StatusCode::NOT_FOUND, "no_such_plugin", text, None)
}

/// What has become of the last one that was read.
async fn state(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let token = site.kept().as_ref().map(|its| its.token.clone());
    let asking = Asking {
        site: &site,
        headers: &headers,
        uri: &uri,
    };
    match token {
        Some(token) => asking.what_was_read(&token).await,
        None => nothing_read(),
    }
}

async fn install(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let asking = Asking {
        site: &site,
        headers: &headers,
        uri: &uri,
    };
    let (its, wanted) = match read(body)? {
        Wish::Agree(sha256) => return agree(&asking, &sha256).await,
        Wish::Link(link) => {
            let link = link.trim();
            let its = Checked::of_link(link).map_err(|fault| asking.told(&fault))?;
            (its, Wanted::Link(link.to_owned()))
        }
        Wish::Id(id) => {
            let own = {
                let state = lock(&site.state);
                let mut entries = state.news.list.entries.iter();
                let entry = entries.find(|its| its.id == id);
                entry.map(|entry| {
                    let own = Own::Listed {
                        id: id.clone(),
                        back: "/plugins".to_owned(),
                        sha256: entry.sha256.clone(),
                    };
                    (own, place_name(&entry.place))
                })
            };
            let (own, from) = own.ok_or_else(|| {
                let text = "The store has no plugin with this id. GET /api/catalog names them all.";
                refuse(StatusCode::NOT_FOUND, "no_such_plugin", text, None)
            })?;
            (Checked::of_own(own, from), Wanted::Listed(id))
        }
        Wish::Update(id) => {
            let source = lock(&site.state).sources.get(&id).cloned();
            let source = source.ok_or_else(not_by_others)?;
            let source = source.filter(follows).ok_or_else(|| {
                let text = "This plugin came as a file, by hand, or from a link to exactly this \
                            version, so no new one can be looked for. Send its page as `link`, or \
                            the new file.";
                refuse(StatusCode::CONFLICT, "no_updates", text, None)
            })?;
            let its = Checked::of_own(Own::Newer(id.clone()), source_name(&source));
            (its, Wanted::Newer(id))
        }
    };
    let token = start(&site, its, wanted).map_err(|fault| asking.told(&fault))?;
    Ok(asking.what_was_read(&token).await)
}

/// The body is the form of the page: a browser and curl send a file so.
async fn by_file(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    headers: HeaderMap,
    uri: Uri,
    request: Request,
) -> Response {
    let asking = Asking {
        site: &site,
        headers: &headers,
        uri: &uri,
    };
    match take_file(&site, &connection, request).await {
        Ok(token) => asking.what_was_read(&token).await,
        Err(fault) => asking.told(&fault),
    }
}

/// Installs what was read, if it is still exactly this.
async fn agree(asking: &Asking<'_>, sha256: &str) -> Result<Response, Response> {
    let site = asking.site;
    let open = Open::with_files(site, sha256).ok_or_else(nothing_read)?;
    if open.is_there(site) {
        return Ok(installed(open.id())); // it was sent twice
    }
    let turn = site.turn_for(open.id())?;
    let drawn = open.draw(site).await.map(drop);
    let done = match drawn {
        Ok(()) => {
            let seen = Seen::now(&lock(&site.state).sources, open.id());
            open.install(site, seen).await
        }
        Err(fault) => Err(fault),
    };
    done.map_err(|fault| {
        site.end_turn(turn);
        asking.told(&fault)
    })?;
    Ok(installed(open.id()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gone {
    id: String,
}

/// With all its copies in the list, like the page.
async fn uninstall(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let Gone { id } = read(body)?;
    if !lock(&site.state).sources.contains_key(&id) {
        return Err(not_by_others());
    }
    let turn = site.turn_for(&id)?;
    site.uninstall(id.clone()).await.map_err(|fault| {
        site.end_turn(turn);
        let asking = Asking {
            site: &site,
            headers: &headers,
            uri: &uri,
        };
        asking.told(&fault)
    })?;
    Ok(answer(json!({ "result": "uninstalled", "id": id })))
}

impl Site {
    /// Nobody says whether the panel draws after a plugin has changed, so it counts if the plugin is in
    /// the list. Gives whether it did.
    fn turn_for(&self, plugin: &str) -> Result<bool, Response> {
        let is_used = {
            let state = lock(&self.state);
            let mut screens = state.setup.settings.screens.iter();
            screens.any(|screen| screen.plugin == plugin)
        };
        if is_used {
            self.take_turn()?;
        }
        Ok(is_used)
    }

    fn end_turn(&self, is_taken: bool) {
        if is_taken {
            self.give_turn_back();
        }
    }
}
