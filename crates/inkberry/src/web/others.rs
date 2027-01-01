//! The routes for plugins by other people: checking, installing, updating, deleting, and the list.

use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path as Folder;
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{ConnectInfo, FromRequestParts, Path, Request, State as Of};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HeaderMap, HeaderValue};
use axum::http::request::Parts;
use axum::http::{StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use inkberry_core::image::Palette;
use inkberry_core::rights::{Key, Rights};
use tokio::sync::{mpsc, oneshot};
use tokio::task::spawn_blocking;
use tokio::time::sleep;

use super::Connection;
use super::auth::{Phone, hex, random};
use super::live::{lock, soften};
use super::multipart::Part;
use super::pages::form::Form;
use super::pages::others::{self as pages, Before, Check, Given, Own};
use super::pages::{self as all, Visit};
use super::site::{Site, blank};
use super::uploads::{Arriving, End, PIECES, Pieces};
use crate::fetch::escape_all;
use crate::job::confine::CONFINES;
use crate::others::archive::LARGEST_PACKED;
use crate::others::disk::Aside;
use crate::others::link::{self, Pasted};
use crate::others::{Entry, Fault, Look, MINUTES, Seen, Source, Staged, Wanted};
use crate::plugins::Plugin;

/// After this nobody waits for a check any more, whatever has become of it.
const GIVES_UP: Duration = Duration::from_secs((MINUTES + 1) * 60);
/// How long a result is kept, also after "Install".
const KEPT: Duration = Duration::from_secs(10 * 60);
/// Between two looks whether that is over.
const LOOKS_EVERY: Duration = Duration::from_secs(60);
/// What is read of a body. More than a file may have, so that who sends a little too much hears why:
/// an answer before the end of a request can get lost.
const MOST_READ: usize = LARGEST_PACKED as usize + (2 << 20);
/// The pictures of the list. A new version of a plugin can have another one under the same name.
const KEEP: HeaderValue = HeaderValue::from_static("private, max-age=600");

/// The one check that runs or is kept.
#[derive(Clone)]
pub(super) struct Checked {
    pub token: String,
    /// What is checked, to know it again: a link, an id, or nothing for a file.
    key: String,
    /// None: somebody gave a link or a file.
    own: Option<Own>,
    /// The entry whose card was pressed, if it has said all that the plugin may do: this is enough to
    /// install it.
    agreed: Option<Entry>,
    /// Where it comes from, in the words of the page.
    from: String,
    pasted: String,
    is_file: bool,
    /// When it began or ended, on the clock of `Now::steady`.
    at: Duration,
    pub step: Step,
}

#[derive(Clone)]
pub(super) enum Step {
    Reading,
    Ready(Arc<Staged>),
    Failed(Fault),
    /// With one press. It has the id of the plugin.
    Installed(String),
}

impl Checked {
    pub fn of_link(pasted: &str) -> Result<Checked, Fault> {
        let Pasted { repo, .. } = link::read(pasted)?;
        Ok(Checked {
            key: pasted.to_owned(),
            pasted: pasted.to_owned(),
            ..Checked::new(format!("{}/{}", repo.host.name(), repo.path))
        })
    }

    fn of_file() -> Checked {
        Checked {
            is_file: true,
            ..Checked::new(String::new())
        }
    }

    pub fn of_own(own: Own, from: String) -> Checked {
        Checked {
            key: match &own {
                Own::Listed { id, .. } => format!("listed {id}"),
                Own::Newer(id) => format!("newer {id}"),
            },
            own: Some(own),
            ..Checked::new(from)
        }
    }

    fn new(from: String) -> Checked {
        Checked {
            token: hex(&random::<16>()),
            key: String::new(),
            own: None,
            agreed: None,
            from,
            pasted: String::new(),
            is_file: false,
            at: Duration::ZERO,
            step: Step::Reading,
        }
    }

    fn address(&self) -> String {
        address(&self.token)
    }

    /// What the pages show of it. None: it has failed, or the plugin is installed.
    fn check(&self) -> Option<Check> {
        let staged = match &self.step {
            Step::Reading => None,
            Step::Ready(staged) => Some(staged.clone()),
            Step::Failed(_) | Step::Installed(_) => return None,
        };
        Some(Check {
            token: self.token.clone(),
            from: self.from.clone(),
            up: match &self.own {
                Some(own) => own.up().to_owned(),
                None => "/install".to_owned(),
            },
            staged,
        })
    }
}

/// The page that shows how a check goes on.
fn address(token: &str) -> String {
    format!("/install/{token}")
}

/// The place of a check. It is given back when this is dropped before the check starts. Dropped later,
/// without a result, the check has failed: its thread has panicked, or there is none.
struct Turn {
    site: Arc<Site>,
    token: String,
    has_started: bool,
}

impl Turn {
    /// None: another check has the place.
    fn take(site: &Arc<Site>, mut its: Checked) -> Option<Turn> {
        its.at = (site.links.now)().steady;
        let mut kept = site.kept();
        if let Some(Step::Reading) = kept.as_ref().map(|its| &its.step) {
            return None;
        }
        let token = its.token.clone();
        *kept = Some(its);
        let site = site.clone();
        Some(Turn {
            site,
            token,
            has_started: false,
        })
    }

    /// Gives the token of the check.
    fn start(mut self, wanted: Wanted) -> String {
        self.has_started = true;
        let token = self.token.clone();
        let site = self.site.clone();
        tokio::spawn(forget(site.clone(), self.token.clone()));
        let answer = Box::new(move |result| self.go_on(result));
        (site.links.check_plugin)((wanted, answer));
        token
    }

    /// Installs at once what one press was enough for.
    fn go_on(self, result: Result<Staged, Fault>) {
        let staged = match result {
            Ok(staged) => Arc::new(staged),
            Err(fault) => return self.end(Step::Failed(fault)),
        };
        let agreed = self.site.checked(&self.token).and_then(|its| its.agreed);
        let Some(agreed) = agreed.filter(|agreed| is_enough(agreed, &staged)) else {
            return self.end(Step::Ready(staged));
        };
        let site = self.site.clone();
        let answer = Box::new(move |result| {
            self.end(match result {
                Ok(()) => Step::Installed(agreed.id),
                Err(fault) => Step::Failed(fault),
            });
        });
        (site.links.install)((staged, 0, Seen::Nothing, answer));
    }

    fn end(&self, step: Step) {
        let now = (self.site.links.now)().steady;
        let mut kept = self.site.kept();
        let its = kept.as_mut().filter(|its| its.token == self.token);
        if let Some(its) = its.filter(|its| matches!(its.step, Step::Reading)) {
            its.at = now;
            its.step = step;
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if self.has_started {
            let fault = Fault::NotDrawn("the check has stopped".to_owned());
            return self.end(Step::Failed(fault));
        }
        let mut kept = self.site.kept();
        kept.take_if(|its| its.token == self.token);
    }
}

/// Whether these are the files, the rights and the key that the card of this entry has named.
fn is_enough(entry: &Entry, staged: &Staged) -> bool {
    let [offer] = &staged.offers[..] else {
        return false;
    };
    let is_same = |plugin: &Arc<Plugin>| {
        let manifest = &plugin.manifest;
        Rights::of(manifest) == entry.may && Key::of(manifest) == entry.key
    };
    offer.source.listed
        && offer.source.sha256 == entry.sha256
        && offer.plugin.as_ref().is_ok_and(is_same)
}

/// Drops a check when its time is over, although nobody opens a page: what it has read lies in the
/// memory and on the card.
async fn forget(site: Arc<Site>, token: String) {
    while site.checked(&token).is_some() {
        sleep(LOOKS_EVERY).await;
    }
}

/// Goes inside of what looks at the cookie, but not of `whole`, which would read all of a body.
pub(super) fn long_routes() -> Router<Arc<Site>> {
    Router::new().route("/install/file", post(by_file))
}

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/install", get(give))
        .route("/install/link", post(by_link))
        .route("/install/listed", post(by_list))
        .route("/install/{token}", get(checked))
        .route("/install/{token}/{offer}", get(before).post(install))
        .route("/install/{token}/{offer}/picture", get(picture))
        .route("/origin/{plugin}", get(origin))
        .route("/origin/{plugin}/look", post(look))
        .route("/origin/{plugin}/update", post(update))
        .route("/origin/{plugin}/delete", post(delete))
        .route("/catalog", get(catalog))
        .route("/catalog/look", post(look_at_list))
        .route("/catalog/{picture}", get(list_picture))
}

/// Who asks for a page, and how.
struct Asking {
    phone: Phone,
    headers: HeaderMap,
    uri: Uri,
}

impl FromRequestParts<Arc<Site>> for Asking {
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, _: &Arc<Site>) -> Result<Asking, StatusCode> {
        let phone = parts.extensions.get::<Phone>().cloned();
        Ok(Asking {
            phone: phone.ok_or(StatusCode::UNAUTHORIZED)?,
            headers: parts.headers.clone(),
            uri: parts.uri.clone(),
        })
    }
}

impl Asking {
    /// What a page can show now.
    fn visit(&self, site: &Site) -> Visit {
        let path = self.uri.path().trim_start_matches('/').to_owned();
        site.visit(Some(self.phone.clone()), &self.headers, &self.uri, path)
    }

    fn missing(&self, site: &Site) -> Response {
        let page = Html(all::missing(&self.visit(site)));
        (StatusCode::NOT_FOUND, page).into_response()
    }

    /// The forms again, with the reason why not and with what was pasted.
    fn refuse(&self, site: &Site, fault: &Fault, pasted: &str, is_file: bool) -> Response {
        let given = Given {
            fault: Some(fault),
            pasted,
            is_file,
        };
        let page = Html(pages::give(&self.visit(site), &given));
        (status(fault), page).into_response()
    }

    /// Why this check led nowhere, with the way to do it once more.
    fn failed(&self, site: &Site, its: &Checked, fault: &Fault) -> Html<String> {
        let visit = self.visit(site);
        Html(match &its.own {
            Some(own) => pages::stopped(&visit, own, &its.from, fault),
            None => {
                let given = Given {
                    fault: Some(fault),
                    pasted: &its.pasted,
                    is_file: its.is_file,
                };
                pages::give(&visit, &given)
            }
        })
    }

    fn expired(&self, site: &Site) -> Response {
        self.refuse(site, &Fault::Expired, "", false)
    }
}

fn status(fault: &Fault) -> StatusCode {
    match fault {
        Fault::Expired => StatusCode::NOT_FOUND,
        Fault::Busy => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

fn to(address: &str) -> Response {
    Redirect::to(address).into_response()
}

async fn give(Of(site): Of<Arc<Site>>, asking: Asking) -> Html<String> {
    Html(pages::give(&asking.visit(&site), &Given::default()))
}

async fn by_link(Of(site): Of<Arc<Site>>, asking: Asking, body: Bytes) -> Response {
    let form = Form::parse(&body);
    let pasted = form.get("link").unwrap_or_default().trim();
    match Checked::of_link(pasted) {
        Ok(its) => begin(&site, &asking, its, Wanted::Link(pasted.to_owned())),
        Err(fault) => asking.refuse(&site, &fault, pasted, false),
    }
}

/// `id`: of an entry in the list. `sha256`: the files that its card was about. `back`: the page of the
/// list on which it stood.
async fn by_list(Of(site): Of<Arc<Site>>, asking: Asking, body: Bytes) -> Response {
    let form = Form::parse(&body);
    let id = form.get("id").unwrap_or_default();
    let (entry, there) = {
        let state = lock(&site.state);
        let mut entries = state.news.list.entries.iter();
        let entry = entries.find(|its| its.id == id).cloned();
        (entry, state.sources.get(id).cloned())
    };
    let Some(entry) = entry else {
        return to("/plugins"); // the list has changed
    };
    if let Some(Some(there)) = &there
        && there.sha256 == entry.sha256
    {
        return to(&added(id)); // the button was pressed twice
    }
    let from = pages::place_name(&entry.place);
    let is_page = |back: &&str| *back == "/catalog" || back.starts_with("/catalog?");
    let own = Own::Listed {
        id: id.to_owned(),
        back: form
            .get("back")
            .filter(is_page)
            .unwrap_or("/plugins")
            .to_owned(),
        sha256: form.get("sha256").unwrap_or_default().to_owned(),
    };
    // What needs a tick, and a script that nothing shuts in, always has the page before.
    let may = &entry.may;
    let is_last = there.is_none()
        && form.get("sha256") == Some(&*entry.sha256)
        && may.home.is_empty()
        && (CONFINES || !may.script);
    let its = Checked {
        agreed: is_last.then_some(entry),
        ..Checked::of_own(own, from)
    };
    begin(&site, &asking, its, Wanted::Listed(id.to_owned()))
}

/// Where a new plugin is set up and added.
fn added(id: &str) -> String {
    format!("/plugins/add/{}?installed", escape_all(id))
}

/// Checks what the place of an installed plugin has now.
async fn update(Of(site): Of<Arc<Site>>, asking: Asking, Path(id): Path<String>) -> Response {
    let source = lock(&site.state).sources.get(&id).cloned();
    let from = match source {
        None => return asking.missing(&site),
        Some(Some(source)) if pages::follows(&source) => pages::source_name(&source),
        Some(_) => return to(&pages::address(&id)),
    };
    let its = Checked::of_own(Own::Newer(id.clone()), from);
    begin(&site, &asking, its, Wanted::Newer(id))
}

/// Starts a check and leads to its page.
fn begin(site: &Arc<Site>, asking: &Asking, its: Checked, wanted: Wanted) -> Response {
    match start(site, its.clone(), wanted) {
        Ok(token) => to(&address(&token)),
        Err(fault) => {
            let page = asking.failed(site, &its, &fault);
            (status(&fault), page).into_response()
        }
    }
}

/// Starts a check, or finds the one that does the same already. Gives its token.
pub(super) fn start(site: &Arc<Site>, its: Checked, wanted: Wanted) -> Result<String, Fault> {
    let same = {
        let kept = site.kept();
        let kept = kept.as_ref().filter(|kept| kept.key == its.key);
        let running = kept.filter(|kept| matches!(kept.step, Step::Reading));
        running.map(|running| running.token.clone())
    };
    if let Some(token) = same {
        return Ok(token);
    }
    let turn = Turn::take(site, its).ok_or(Fault::Busy)?;
    Ok(turn.start(wanted))
}

async fn by_file(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    asking: Asking,
    request: Request,
) -> Response {
    match take_file(&site, &connection, request).await {
        Ok(token) => to(&address(&token)),
        Err(fault) => asking.refuse(&site, &fault, "", true),
    }
}

/// Takes the one file of a form and starts its check. It has the place of a check from its first byte.
/// Gives the token.
pub(super) async fn take_file(
    site: &Arc<Site>,
    connection: &Connection,
    request: Request,
) -> Result<String, Fault> {
    connection.expect(MOST_READ);
    let turn = Turn::take(site, Checked::of_file());
    let kind = request.headers().get(CONTENT_TYPE);
    let kind = kind.and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    let kind = kind.to_owned();
    let mut pieces = Pieces {
        body: request.into_body(),
        patience: connection.limits.request,
        end: None,
    };
    let held = match turn {
        Some(turn) => hold(site, kind, &mut pieces)
            .await
            .map(|wanted| (turn, wanted)),
        None => Err(Fault::Busy),
    };
    match held {
        Ok((turn, wanted)) => {
            connection.wait_for_answer();
            Ok(turn.start(wanted))
        }
        Err(fault) => {
            while pieces.next().await.is_some() {} // or the answer could get lost
            Err(fault)
        }
    }
}

/// Brings the file to the card while it comes. A thread writes it, so a slow card or phone holds up
/// nobody else.
async fn hold(site: &Site, kind: String, pieces: &mut Pieces) -> Result<Wanted, Fault> {
    let plugins = lock(&site.state).data.join("plugins");
    let (sender, arriving) = mpsc::channel(PIECES);
    let holding = spawn_blocking(move || write_file(Arriving::new(arriving), &kind, &plugins));
    // Whoever does not want the rest has a reason, which is the result.
    while let Some(piece) = pieces.next().await
        && sender.send(piece).await.is_ok()
    {}
    if pieces.end == Some(End::Whole) {
        let _ = sender.send(Bytes::new()).await;
    }
    drop(sender);
    let stopped = |_| {
        Err(Fault::Failed(
            "the thread that writes a file has stopped".to_owned(),
        ))
    };
    holding.await.unwrap_or_else(stopped)
}

fn write_file(body: impl Read, kind: &str, plugins: &Folder) -> Result<Wanted, Fault> {
    let part = Part::first(body, kind, "archive").map_err(|_| Fault::NotWhole)?;
    let mut part = part.ok_or(Fault::NoFile)?;
    let failed = |error: io::Error| match error.kind() {
        ErrorKind::StorageFull => Fault::CardFull,
        _ => Fault::Failed(error.to_string()),
    };
    let aside = Aside::new(plugins).map_err(failed)?;
    let mut file = File::create(aside.archive()).map_err(failed)?;
    let mut piece = vec![0; 64 * 1024];
    let mut length = 0;
    loop {
        let read = part.read(&mut piece).map_err(|_| Fault::NotWhole)?;
        if read == 0 {
            let name = part.name;
            return Ok(Wanted::File { name, aside });
        }
        length += read as u64;
        if length > LARGEST_PACKED {
            let name = part.name;
            return Err(Fault::TooLarge {
                name,
                most: LARGEST_PACKED,
            });
        }
        file.write_all(&piece[..read]).map_err(failed)?;
    }
}

/// How the check goes on: it is still reading, or why not, or which plugins there are.
async fn checked(Of(site): Of<Arc<Site>>, asking: Asking, Path(token): Path<String>) -> Response {
    let Some(its) = site.checked(&token) else {
        return asking.expired(&site);
    };
    let fault = match &its.step {
        Step::Reading => {
            let visit = asking.visit(&site);
            let own = its.own.as_ref();
            let is_last = its.agreed.is_some();
            let page = pages::reading(&visit, own, &its.from, &its.address(), is_last);
            return Html(page).into_response();
        }
        Step::Installed(id) => return to(&added(id)),
        Step::Failed(fault) => fault,
        Step::Ready(staged) => match &staged.offers[..] {
            [offer] => match &offer.plugin {
                Ok(_) => return to(&format!("{}/0", its.address())),
                Err(fault) => fault,
            },
            _ => {
                let visit = asking.visit(&site);
                let check = its.check().expect("it is ready");
                return Html(pages::several(&visit, &check, staged)).into_response();
            }
        },
    };
    asking.failed(&site, &its, fault).into_response()
}

/// An offer whose page is open, or that a program has chosen.
pub(super) struct Open {
    check: Check,
    staged: Arc<Staged>,
    offer: usize,
}

impl Open {
    /// Err: the answer instead of it.
    fn find(site: &Site, asking: &Asking, token: &str, offer: &str) -> Result<Open, Response> {
        let its = site.checked(token);
        let Some(its) = its.filter(|its| matches!(its.step, Step::Ready(_))) else {
            return Err(asking.expired(site));
        };
        let check = its.check().expect("it is ready");
        let staged = check.staged.clone().expect("it is ready");
        let offer = offer.parse::<usize>().ok();
        let offer = offer.filter(|&offer| offer < staged.offers.len());
        let offer = offer.ok_or_else(|| asking.missing(site))?;
        match staged.offers[offer].plugin {
            Ok(_) => Ok(Open {
                check,
                staged,
                offer,
            }),
            Err(_) => Err(to(&its.address())),
        }
    }

    /// The plugin with exactly these files, if it has been read and is still kept.
    pub fn with_files(site: &Site, sha256: &str) -> Option<Open> {
        let check = site.kept().as_ref()?.check()?;
        let staged = check.staged.clone()?;
        let mut offers = staged.offers.iter();
        let offer = offers.position(|its| its.plugin.is_ok() && its.source.sha256 == sha256)?;
        Some(Open {
            check,
            staged,
            offer,
        })
    }

    pub fn id(&self) -> &str {
        let plugin = self.staged.offers[self.offer].plugin.as_ref();
        &plugin.expect("`find` has looked").manifest.id
    }

    fn source(&self) -> &Source {
        &self.staged.offers[self.offer].source
    }

    /// Whether exactly this is installed already.
    pub fn is_there(&self, site: &Site) -> bool {
        let state = lock(&site.state);
        let installed = state.sources.get(self.id());
        let installed = installed.and_then(Option::as_ref);
        installed.is_some_and(|installed| pages::is_same(installed, self.source()))
    }

    /// `seen`: the installed version that whoever wants this knows of.
    pub async fn install(&self, site: &Site, seen: Seen) -> Result<(), Fault> {
        let (answer, answered) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (site.links.install)((self.staged.clone(), self.offer, seen, answer));
        let nobody = |_| Err(Fault::Failed("nobody has answered".to_owned()));
        answered.await.unwrap_or_else(nobody)
    }

    /// Its sample. None: it has none, or this computer may not draw it.
    pub async fn draw(&self, site: &Site) -> Result<Option<Bytes>, Fault> {
        let offer = &self.staged.offers[self.offer];
        let plugin = offer.plugin.as_ref().expect("`find` has looked");
        let is_open = plugin.manifest.has_code() && !CONFINES;
        if is_open || plugin.samples.is_empty() {
            return Ok(None);
        }
        if let Some(drawn) = offer.picture.get() {
            return drawn.clone();
        }
        let (answer, drawn) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (site.links.draw_offer)((self.staged.clone(), self.offer, answer));
        let nobody = |_| Err(Fault::NotDrawn("nobody has answered".to_owned()));
        drawn.await.unwrap_or_else(nobody)
    }

    fn show(
        &self,
        site: &Site,
        asking: &Asking,
        drawn: Result<Option<Bytes>, Fault>,
        refused: Option<&Fault>,
    ) -> Html<String> {
        let its = Before {
            check: &self.check,
            offer: self.offer,
            drawn: drawn.map(|picture| picture.is_some()),
            refused,
            confines: CONFINES,
        };
        Html(pages::before(&asking.visit(site), &its))
    }
}

async fn before(
    Of(site): Of<Arc<Site>>,
    asking: Asking,
    Path((token, offer)): Path<(String, String)>,
) -> Response {
    let open = match Open::find(&site, &asking, &token, &offer) {
        Ok(open) => open,
        Err(answer) => return answer,
    };
    if open.is_there(&site) {
        return to(&format!("{}?have", pages::address(open.id())));
    }
    let drawn = open.draw(&site).await;
    open.show(&site, &asking, drawn, None).into_response()
}

async fn picture(
    Of(site): Of<Arc<Site>>,
    asking: Asking,
    Path((token, offer)): Path<(String, String)>,
) -> Response {
    let open = match Open::find(&site, &asking, &token, &offer) {
        Ok(open) => open,
        Err(answer) => return answer,
    };
    match open.draw(&site).await {
        Ok(Some(picture)) => {
            let palette = lock(&site.state).setup.panel.palette;
            png(&picture, palette).into_response()
        }
        _ => blank(&lock(&site.state)), // the page says why
    }
}

fn png(picture: &[u8], palette: Palette) -> impl IntoResponse + use<> {
    let mut picture = picture.to_vec();
    soften(&mut picture, palette);
    ([(CONTENT_TYPE, "image/png")], picture)
}

/// `seen`: which installed version the page has shown. `home`: the numbers of the ticked devices.
async fn install(
    Of(site): Of<Arc<Site>>,
    asking: Asking,
    Path((token, offer)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let open = match Open::find(&site, &asking, &token, &offer) {
        Ok(open) => open,
        Err(answer) => return answer,
    };
    let form = Form::parse(&body);
    let seen = Seen::of(form.get("seen").unwrap_or_default());
    let done = match seen {
        Seen::Nothing if open.staged.offers.len() > 1 => {
            format!("{}&rest={token}", added(open.id()))
        }
        Seen::Nothing => added(open.id()),
        _ => format!("/plugins?updated={}", escape_all(open.id())),
    };
    if open.is_there(&site) {
        return to(&done); // the button was pressed twice
    }
    let drawn = open.draw(&site).await;
    let refusal = if drawn.is_err() {
        None
    } else if !pages::is_allowed(&lock(&site.state), &open.staged.offers[open.offer], &form) {
        Some(Fault::NotTicked)
    } else {
        match open.install(&site, seen).await {
            Ok(()) => return to(&done),
            Err(fault) => Some(fault),
        }
    };
    let page = open.show(&site, &asking, drawn, refusal.as_ref());
    (StatusCode::UNPROCESSABLE_ENTITY, page).into_response()
}

async fn origin(Of(site): Of<Arc<Site>>, asking: Asking, Path(id): Path<String>) -> Response {
    match pages::origin(&asking.visit(&site), &id, None, CONFINES) {
        Some(page) => Html(page).into_response(),
        None => asking.missing(&site),
    }
}

/// Looks for a new version now.
async fn look(Of(site): Of<Arc<Site>>, asking: Asking, Path(id): Path<String>) -> Response {
    let source = lock(&site.state).sources.get(&id).cloned();
    let address = pages::address(&id);
    match source {
        None => return asking.missing(&site),
        Some(Some(source)) if pages::follows(&source) => {}
        Some(_) => return to(&address),
    }
    site.look(Look::One(id)).await;
    to(&format!("{address}?looked"))
}

async fn delete(Of(site): Of<Arc<Site>>, asking: Asking, Path(id): Path<String>) -> Response {
    let visit = asking.visit(&site);
    if !visit.state.sources.contains_key(&id) {
        return match visit.state.plugins.contains_key(&id) {
            true => asking.missing(&site), // a built-in one
            false => to("/plugins"),       // the button was pressed twice
        };
    }
    let name = pages::name(&visit, &id);
    match site.uninstall(id.clone()).await {
        Ok(()) => to(&format!("/plugins?uninstalled={}", escape_all(&name))),
        Err(fault) => {
            let page = pages::origin(&asking.visit(&site), &id, Some(&fault), CONFINES);
            let page = Html(page.unwrap_or_default());
            (StatusCode::INTERNAL_SERVER_ERROR, page).into_response()
        }
    }
}

async fn catalog(Of(site): Of<Arc<Site>>, asking: Asking) -> Html<String> {
    Html(pages::catalog(&asking.visit(&site)))
}

/// `to=catalog`: from the page of the whole list, which then comes again.
async fn look_at_list(Of(site): Of<Arc<Site>>, body: Bytes) -> Redirect {
    site.look(Look::Now).await;
    Redirect::to(match Form::parse(&body).get("to") {
        Some("catalog") => "/catalog",
        _ => "/plugins#others",
    })
}

async fn list_picture(
    Of(site): Of<Arc<Site>>,
    Path(name): Path<String>,
) -> Result<Response, StatusCode> {
    let is_listed = {
        let news = lock(&site.state).news.clone();
        news.list.entries.iter().any(|its| its.picture == name)
    };
    if !is_listed {
        return Err(StatusCode::NOT_FOUND);
    }
    let (answer, answered) = oneshot::channel();
    let answer = Box::new(|picture| drop(answer.send(picture))); // the phone may have gone
    (site.links.list_picture)((name, answer));
    Ok(match answered.await {
        Ok(Some(picture)) => {
            // All pictures of the list are in colour.
            ([(CACHE_CONTROL, KEEP)], png(&picture, Palette::Spectra6)).into_response()
        }
        _ => blank(&lock(&site.state)),
    })
}

impl Site {
    /// The check, without one that is over.
    pub fn kept(&self) -> MutexGuard<'_, Option<Checked>> {
        let now = (self.links.now)().steady;
        let mut kept = lock(&self.check);
        kept.take_if(|its| {
            let limit = match its.step {
                Step::Reading => GIVES_UP,
                _ => KEPT,
            };
            now.saturating_sub(its.at) >= limit
        });
        kept
    }

    pub fn checked(&self, token: &str) -> Option<Checked> {
        self.kept().clone().filter(|its| its.token == token)
    }

    /// What the pages show of the check.
    pub fn check(&self) -> Option<Check> {
        self.kept().as_ref()?.check()
    }

    /// Takes a copied plugin off the board, with all its screens.
    pub async fn uninstall(&self, id: String) -> Result<(), Fault> {
        let (answer, answered) = oneshot::channel();
        let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
        (self.links.uninstall)((id, answer));
        let nobody = |_| Err(Fault::Failed("nobody has answered".to_owned()));
        answered.await.unwrap_or_else(nobody)
    }

    /// Looks for the list and for new versions. What comes of it is in `state`.
    pub async fn look(&self, what: Look) {
        let (answer, answered) = oneshot::channel();
        let answer = |()| {
            let _ = answer.send(()); // the phone may have gone
        };
        (self.links.look)((what, Box::new(answer)));
        let _ = answered.await;
    }
}
