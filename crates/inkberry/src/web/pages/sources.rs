//! Calendars without a link: those of an account, one from a file, and holidays. Each has a page
//! below "Connect a calendar". The forms, all with `from`:
//!
//! - `/calendars/sign-in`: `address`, `user`, `secret.password`, and `account`, the id of the one that
//!   is there already, or `icloud`
//! - `/calendars/trust`: `tried`, the number of a sign-in at a device with a certificate of its own
//! - `/calendars/choose`: `tried`; `calendar`, the place of each that is wanted; `in` as with a link
//! - `/calendars/file/ID`: the file, as `calendar`. The calendar that gets it is in the address, as
//!   `replace`
//! - `/calendars/holidays`: `country`, then also `region` and `school`; `replace`

use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path as Folder, PathBuf};
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{ConnectInfo, Path, Request, State as Of};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::post;
use axum::{Extension, Router};
use inkberry_core::change::{Change, Edit, Refusal, SignIn};
use inkberry_core::settings::{Account, Holidays, Secret, Source};
use minijinja::context;
use minijinja::value::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::task::spawn_blocking;

use super::Visit;
use super::calendars::{Trials, Waiting, begin, keep, look, plugin, take};
use super::form::Form;
use crate::fetch::caldav::{Found, ICLOUD, Unfound};
use crate::fetch::calendars::{path, remove};
use crate::fetch::device::Stranger;
use crate::fetch::escape_all;
use crate::fetch::holidays::{COUNTRIES, Region, has_schools};
use crate::fetch::ical::{Fault, LARGEST};
use crate::photos::create;
use crate::web::Connection;
use crate::web::advice::host;
use crate::web::auth::{Phone, hex, random};
use crate::web::live::lock;
use crate::web::multipart::Part;
use crate::web::site::{Site, status};
use crate::web::uploads::{Arriving, End, PIECES, Pieces};

pub(super) const TEMPLATES: &[(&str, &str)] = &[
    ("account.html", include_str!("../../../pages/account.html")),
    ("choose.html", include_str!("../../../pages/choose.html")),
    ("file.html", include_str!("../../../pages/file.html")),
    (
        "holidays.html",
        include_str!("../../../pages/holidays.html"),
    ),
];
/// What is read of an upload. More than a file may have, or the answer why could get lost.
const MOST_READ: usize = LARGEST + (2 << 20);
const PASSWORD: &str = "secret.password";

/// A sign-in that is not saved.
pub(in crate::web) struct Attempt {
    account: Account,
    /// What it has found, and what stays although it was not looked for.
    found: Vec<Found>,
    /// Whether the first of them is the only one that it has found.
    is_alone: bool,
    /// Who has to be trusted first.
    pub stranger: Option<Stranger>,
    /// What the change has seen.
    pub seen: u64,
}

/// One of the calendars that a sign-in has found.
pub(in crate::web) struct Row<'a> {
    pub name: &'a str,
    /// That of the calendar, if it is connected.
    pub known: Option<String>,
    /// Whether it has a tick until somebody chooses.
    pub is_on: bool,
}

impl Attempt {
    /// Whether the site had another certificate until now.
    pub fn is_changed(&self) -> bool {
        let known = |its: &Stranger| self.account.trusted.contains_key(&its.site.name());
        self.stranger.as_ref().is_some_and(known)
    }

    /// The sign-in after a person has agreed to the certificate that was shown.
    pub fn trusting(self) -> Account {
        let mut account = self.account;
        if let Some(its) = self.stranger {
            account.trusted = [(its.site.name(), its.fingerprint)].into();
        }
        account
    }
}

/// The file of a calendar. It goes from the card with this, except if it `stays`.
pub(in crate::web) struct Uploaded {
    data: PathBuf,
    /// As `Source::File` has it.
    file: String,
    /// What the phone called it.
    pub name: String,
    stays: bool,
}

impl Uploaded {
    pub fn source(&self) -> Source {
        Source::File(self.file.clone())
    }

    pub fn stays(&mut self) {
        self.stays = true;
    }

    /// Without its end.
    pub fn title(&self) -> Option<String> {
        let name = self.name.rsplit_once('.').map_or(&*self.name, |its| its.0);
        (!name.trim().is_empty()).then(|| name.trim().to_owned())
    }
}

impl Drop for Uploaded {
    fn drop(&mut self) {
        if !self.stays {
            let _ = remove(&self.data, &self.file); // the next start tries again
        }
    }
}

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/calendars/sign-in", post(sign_in))
        .route("/calendars/trust", post(trust))
        .route("/calendars/choose", post(choose))
        .route("/calendars/holidays", post(holidays))
}

/// See `uploads::long_routes`.
pub(super) fn long_routes() -> Router<Arc<Site>> {
    Router::new().route("/calendars/file/{from}", post(by_file))
}

fn refused(page: String) -> Response {
    (StatusCode::UNPROCESSABLE_ENTITY, Html(page)).into_response()
}

async fn sign_in(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let form = Form::parse(&body);
    let (mut form, mut visit) = match begin(&site, phone, &headers, &uri, form) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    form.set("change", ["account".to_owned()]);
    let password = form.get(PASSWORD).map(str::trim).unwrap_or_default();
    let password = (!password.is_empty()).then(|| Secret::new(password));
    let typed = |name: &str| form.get(name).unwrap_or_default().to_owned();
    let account = match password.transpose() {
        Ok(password) => SignIn {
            id: form.get("account").map(str::to_owned),
            address: typed("address"),
            user: typed("user"),
            password,
        }
        .account(&visit.state.setup.settings),
        Err(_) => Err(Refusal::Wrong {
            field: PASSWORD.to_owned(),
            reason: "no_secret",
        }),
    };
    form.drop_secrets(); // from here on no page can have it
    let from = typed_from(&form);
    match account {
        Ok(account) => {
            visit.carried = Some(form);
            attempt(&site, &mut visit, id, &from, account).await
        }
        Err(refusal) => {
            let status = status(&refusal);
            visit.refused = Some((form, refusal));
            (status, Html(visit.sign_in(&from, None, None))).into_response()
        }
    }
}

fn typed_from(form: &Form) -> String {
    form.get("from").unwrap_or_default().to_owned()
}

/// Looks which calendars there are, or who has to be trusted first. An error has the key of
/// `calendars.no`.
pub(in crate::web) async fn search(
    site: &Site,
    visit: &Visit,
    account: Account,
) -> Result<Attempt, (&'static str, Fault)> {
    let (answer, found) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.find_calendars)((account.clone(), answer));
    let found = found.await.unwrap_or(Err(Unfound {
        fault: Fault::NoAnswer,
        stranger: None,
    }));
    let (mut found, is_all, stranger) = match found {
        Ok(listed) => (listed.calendars, listed.is_all, None),
        Err(Unfound {
            stranger: Some(stranger),
            ..
        }) => (Vec::new(), true, Some(stranger)),
        Err(Unfound { fault, .. }) => {
            let key = match fault {
                Fault::Forbidden => "sign_in",
                Fault::Digest => "digest",
                Fault::Status(_) => "error",
                Fault::NoAnswer | Fault::Stranger => "server",
                _ => "nothing",
            };
            return Err((key, fault));
        }
    };
    let change = Change::Account {
        account: account.clone(),
        calendars: Vec::new(),
        shown_by: Vec::new(),
    };
    let is_alone = found.len() == 1;
    if !is_all {
        found.extend(visit.others_of(&account, &found));
    }
    Ok(Attempt {
        account,
        found,
        is_alone,
        stranger,
        seen: change.seen(&visit.state.setup.settings),
    })
}

/// Keeps the sign-in for the page that shows what it has found.
async fn attempt(
    site: &Arc<Site>,
    visit: &mut Visit,
    phone: u32,
    from: &str,
    account: Account,
) -> Response {
    let address = account.address.clone();
    let attempt = match search(site, visit, account).await {
        Ok(attempt) => Waiting::new(site, phone, attempt),
        Err((key, fault)) => {
            let answer = visit.answer(key, from, host(&address), Some(fault));
            return refused(visit.sign_in(from, Some(answer), None));
        }
    };
    let page = match &attempt.what.stranger {
        Some(_) => visit.sign_in(from, None, Some(&attempt)),
        None => {
            visit.carried = None; // the boxes are not of the same form
            visit.choose(from, &attempt)
        }
    };
    keep(site, Trials::attempts, attempt);
    Html(page).into_response()
}

/// Finds the sign-in of a form again.
fn begin_again(
    site: &Site,
    phone: Phone,
    headers: &HeaderMap,
    uri: &Uri,
    body: &[u8],
) -> Result<(Form, Visit, Waiting<Attempt>), Response> {
    let id = phone.id;
    let (mut form, visit) = begin(site, phone, headers, uri, Form::parse(body))?;
    form.set("change", ["account".to_owned()]);
    let number = form.get("tried").unwrap_or_default();
    let now = (site.links.now)().steady;
    let attempt = take(lock(&site.trials).attempts(), number, id, now);
    match attempt {
        Some(attempt) => Ok((form, visit, attempt)),
        None => {
            let from = typed_from(&form);
            let answer = visit.answer("old", &from, "", None);
            Err(refused(visit.link_page(&from, None, answer)))
        }
    }
}

/// Agrees to the certificate that the page has shown, and signs in.
async fn trust(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let (form, mut visit, attempt) = match begin_again(&site, phone, &headers, &uri, &body) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let account = attempt.what.trusting();
    let from = typed_from(&form);
    visit.carried = Some(known(&form, &account));
    self::attempt(&site, &mut visit, id, &from, account).await
}

/// The form of a sign-in, for a page that shows it once more.
fn known(form: &Form, account: &Account) -> Form {
    let mut form = form.clone();
    form.set("address", [account.address.url().to_owned()]);
    form.set("user", [account.user.clone()]);
    let id = Some(account.id.clone()).filter(|id| !id.is_empty());
    form.set("account", id);
    form
}

/// Saves the account with the calendars that have a tick.
async fn choose(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let (form, mut visit, mut attempt) = match begin_again(&site, phone, &headers, &uri, &body) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let from = typed_from(&form);
    let has_tick = |place: usize| form.all("calendar").any(|its| its.parse() == Ok(place));
    let shown_by = form.all("in").map(str::to_owned).collect();
    let change = visit.chosen(&attempt.what, has_tick, shown_by);
    let edit = Edit {
        change: change.clone(),
        seen: attempt.what.seen,
    };
    match site.save(edit).await {
        Ok(saved) => Redirect::to(&form.next(&change, &saved)).into_response(),
        Err(refusal) => {
            let settings = lock(&site.state).setup.settings.clone();
            visit.state.setup.settings = settings;
            attempt.what.seen = change.seen(&visit.state.setup.settings);
            let status = status(&refusal);
            visit.refused = Some((form, refusal));
            let page = visit.choose(&from, &attempt);
            keep(&site, Trials::attempts, attempt);
            (status, Html(page)).into_response()
        }
    }
}

/// Why a file is no calendar: the key of `calendars.no`, and its name.
pub(in crate::web) type NoFile = (&'static str, String);

async fn by_file(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    Extension(phone): Extension<Phone>,
    Path(from): Path<String>,
    request: Request,
) -> Response {
    let (headers, uri) = (request.headers().clone(), request.uri().clone());
    let mut form = Form::parse(uri.query().unwrap_or_default().as_bytes());
    form.set("from", [from.clone()]);
    let id = phone.id;
    let begun = begin(&site, phone, &headers, &uri, form);
    let held = arrive(&site, &connection, request, begun.is_ok()).await;
    let (form, visit) = match begun {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let replace = form.get("replace");
    let looked = match held {
        Ok(file) => {
            let name = file.name.clone();
            let source = file.source();
            let looked = look(&site, &visit, id, (&from, replace), source, Some(file)).await;
            looked.map_err(|fault| (no_calendar(fault), name))
        }
        Err(no_file) => Err(no_file),
    };
    match looked {
        Ok(page) => Html(page).into_response(),
        Err((key, name)) => {
            let answer = visit.answer(key, &from, &name, None);
            refused(visit.file_page(&from, replace, Some(answer)))
        }
    }
}

/// Why the calendar of a file does not open: the key of `calendars.no`.
pub(in crate::web) fn no_calendar(fault: Fault) -> &'static str {
    match fault {
        Fault::TooLarge => "large_file",
        Fault::WebPage | Fault::NotACalendar => "other_file",
        _ => "lost_file",
    }
}

/// Reads the file of a request to its end, for nothing if it is not wanted.
pub(in crate::web) async fn arrive(
    site: &Site,
    connection: &Connection,
    request: Request,
    is_wanted: bool,
) -> Result<Uploaded, NoFile> {
    connection.expect(MOST_READ);
    let kind = request.headers().get(CONTENT_TYPE);
    let kind = kind.and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    let kind = kind.to_owned();
    let mut pieces = Pieces {
        body: request.into_body(),
        patience: connection.limits.request,
        end: None,
    };
    let held = match is_wanted {
        true => hold(site, kind, &mut pieces).await,
        false => Err(("no_file", String::new())),
    };
    pieces.drain().await;
    connection.wait_for_answer();
    held
}

/// Brings the file to the card while it comes, as `others::hold` does.
async fn hold(site: &Site, kind: String, pieces: &mut Pieces) -> Result<Uploaded, NoFile> {
    let data = lock(&site.state).data.clone();
    let (sender, arriving) = mpsc::channel(PIECES);
    let holding = spawn_blocking(move || write_file(Arriving::new(arriving), &kind, &data));
    while let Some(piece) = pieces.next().await
        && sender.send(piece).await.is_ok()
    {}
    if pieces.end == Some(End::Whole) {
        let _ = sender.send(Bytes::new()).await;
    }
    drop(sender);
    let stopped = |_| Err(("lost_file", String::new()));
    holding.await.unwrap_or_else(stopped)
}

fn write_file(body: impl Read, kind: &str, data: &Folder) -> Result<Uploaded, NoFile> {
    let lost = |_| ("lost_file", String::new());
    let part = Part::first(body, kind, "calendar").map_err(lost)?;
    let mut part = part.ok_or(("no_file", String::new()))?;
    let uploaded = Uploaded {
        data: data.to_owned(),
        file: format!("{}.ics", hex(&random::<16>())),
        name: part.name.clone(),
        stays: false,
    };
    let failed = |error: io::Error| match error.kind() {
        ErrorKind::StorageFull => ("card_full", uploaded.name.clone()),
        _ => ("lost_file", uploaded.name.clone()),
    };
    let place = path(data, &uploaded.file);
    let folder = place.parent().expect("it lies in a folder");
    fs::create_dir_all(folder).map_err(failed)?;
    let mut file = create(&place).map_err(failed)?;
    let most = LARGEST as u64 + 1;
    let length = io::copy(&mut part.by_ref().take(most), &mut file).map_err(failed)?;
    if length == most {
        return Err(("large_file", uploaded.name.clone()));
    }
    file.flush()
        .and_then(|()| file.sync_all())
        .map_err(failed)?;
    Ok(uploaded)
}

async fn holidays(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let id = phone.id;
    let form = Form::parse(&body);
    let (form, mut visit) = match begin(&site, phone, &headers, &uri, form) {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let from = typed_from(&form);
    let replace = form.get("replace").map(str::to_owned);
    let country = form.get("country").unwrap_or_default().to_owned();
    if !is_country(&country) {
        return Html(visit.holidays_page(&from, replace.as_deref(), None, None)).into_response();
    }
    let regions = match regions(&site, &country).await {
        Ok(regions) => regions,
        Err(fault) => {
            visit.carried = Some(form.clone());
            return refused(visit.no_holidays(&from, replace.as_deref(), None, fault));
        }
    };
    let chosen = form.get("region");
    let asks = !regions.is_empty() || has_schools(&country);
    let region = regions.iter().find(|its| chosen == Some(&*value(its)));
    let school = form.get("school").is_some() && has_schools(&country);
    let choices = Some((&*country, &*regions));
    if asks && form.get("chosen").is_none() {
        return Html(visit.holidays_page(&from, replace.as_deref(), choices, None)).into_response();
    }
    let Some(source) = days(&country, &regions, region, school) else {
        visit.carried = Some(form.clone());
        let answer = visit.answer("region", &from, "", None);
        let page = visit.holidays_page(&from, replace.as_deref(), choices, Some(answer));
        return refused(page);
    };
    match look(&site, &visit, id, (&from, replace.as_deref()), source, None).await {
        Ok(page) => Html(page).into_response(),
        Err(fault) => {
            visit.carried = Some(form.clone());
            refused(visit.no_holidays(&from, replace.as_deref(), choices, fault))
        }
    }
}

pub(in crate::web) async fn regions(site: &Site, country: &str) -> Result<Vec<Region>, Fault> {
    let (answer, regions) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.regions)((country.to_owned(), answer));
    regions.await.unwrap_or(Err(Fault::NoAnswer))
}

/// None: the schools of this country have their holidays by region, and none is chosen.
pub(in crate::web) fn days(
    country: &str,
    regions: &[Region],
    region: Option<&Region>,
    school: bool,
) -> Option<Source> {
    let needs_region = school && !regions.is_empty() && region.is_none();
    (!needs_region).then(|| {
        Source::Holidays(Holidays {
            region: region.and_then(|its| its.code.clone()),
            group: region.and_then(|its| its.group.clone()),
            school,
            country: country.to_owned(),
        })
    })
}

/// How programs name a region: a group of schools has a code of its own.
pub(in crate::web) fn region_id<'a>(
    region: &'a Option<String>,
    group: &'a Option<String>,
) -> Option<&'a str> {
    group.as_deref().or(region.as_deref())
}

pub(in crate::web) fn is_country(code: &str) -> bool {
    COUNTRIES.split(' ').any(|its| its == code)
}

/// Why holidays do not come: the key of `calendars.no`.
pub(in crate::web) fn no_days(fault: Fault) -> &'static str {
    match fault {
        Fault::Status(_) => "error",
        _ => "silent",
    }
}

/// Of a region in its list.
fn value(its: &Region) -> String {
    let part = |code: &Option<String>| code.clone().unwrap_or_default();
    format!("{} {}", part(&its.code), part(&its.group))
}

impl Visit {
    /// A page for one kind of source. None: the calendar or account that it is about is gone.
    pub(super) fn source_page(&self, from: &str, source: &str) -> Option<String> {
        let settings = &self.state.setup.settings;
        let replace = self.query.get("replace");
        if let Some(name) = replace {
            settings.calendar(name)?;
        }
        if let Some(id) = self.query.get("account") {
            settings.account(id)?;
        }
        Some(match source {
            "file" => self.file_page(from, replace, None),
            "holidays" => self.holidays_page(from, replace, None, None),
            _ => self.sign_in(from, None, None),
        })
    }

    /// What the last page or the address has: the one that is signed in to, and whether it is iCloud.
    fn signs_in(&self) -> (Option<&Account>, bool) {
        let typed = self.refused.as_ref().map(|(form, _)| form);
        let typed = typed.or(self.carried.as_ref()).unwrap_or(&self.query);
        let id = typed.get("account");
        let account = id.and_then(|id| self.state.setup.settings.account(id));
        (account, typed.get("icloud").is_some())
    }

    /// The field for a name and a password. `attempt`: the one that has met a stranger.
    fn sign_in(
        &self,
        from: &str,
        answer: Option<Value>,
        attempt: Option<&Waiting<Attempt>>,
    ) -> String {
        let (account, is_icloud) = self.signs_in();
        let stranger = attempt.and_then(|attempt| {
            let its = attempt.what.stranger.as_ref()?;
            Some(context! {
                number => &attempt.number,
                host => &its.site.host,
                fingerprint => its.fingerprint.to_string(),
                is_changed => attempt.what.is_changed(),
            })
        });
        let page = context! {
            from,
            back => match account {
                Some(_) => plugin(from),
                None => format!("{}/calendars/add", plugin(from)),
            },
            title => self.title(from),
            account => account.map(|its| context! {
                id => &its.id,
                address => its.address.url(),
                user => &its.user,
                host => host(&its.address),
            }),
            for_icloud => format!("{}/calendars/add/sign-in?icloud", plugin(from)),
            is_icloud,
            icloud => ICLOUD,
            answer,
            stranger,
        };
        self.render("account.html", page)
    }

    /// The name of a calendar that an account has already. Its host can change.
    fn connected_as(&self, account: &Account, found: &Found) -> Option<String> {
        let path = |url: &str| {
            let (_, rest) = url.split_once("://").unwrap_or_default();
            rest.find('/').map(|path| rest[path..].to_owned())
        };
        let mut calendars = self.state.setup.settings.calendars.iter();
        let same = calendars.find(|its| match &its.source {
            Source::Account(its) => {
                its.id == account.id && path(its.address.url()) == path(found.address.url())
            }
            _ => false,
        });
        same.map(|its| its.name.clone())
    }

    /// The saved calendars of an account that are not among these.
    fn others_of(&self, account: &Account, found: &[Found]) -> Vec<Found> {
        let names: Vec<_> = found
            .iter()
            .filter_map(|found| self.connected_as(account, found))
            .collect();
        let calendars = self.state.setup.settings.calendars.iter();
        let others = calendars.filter_map(|its| match &its.source {
            Source::Account(at) if at.id == account.id && !names.contains(&its.name) => {
                Some(Found {
                    name: its.name.clone(),
                    address: at.address.clone(),
                })
            }
            _ => None,
        });
        others.collect()
    }

    /// What a sign-in has found, and the names of its connected calendars that are not there any more.
    pub(in crate::web) fn rows<'a>(&self, attempt: &'a Attempt) -> (Vec<Row<'a>>, Vec<String>) {
        let found = attempt.found.iter().enumerate();
        let rows = found.map(|(place, found)| {
            let known = self.connected_as(&attempt.account, found);
            Row {
                name: &found.name,
                is_on: known.is_some() || (attempt.is_alone && place == 0),
                known,
            }
        });
        let rows: Vec<_> = rows.collect();
        let gone = self.without(&attempt.account, |name| {
            rows.iter().any(|row| row.known.as_deref() == Some(name))
        });
        (rows, gone)
    }

    /// The names of the connected calendars of an account, except some.
    fn without(&self, account: &Account, is_there: impl Fn(&str) -> bool) -> Vec<String> {
        let calendars = self.state.setup.settings.calendars.iter();
        let calendars = calendars.filter(|its| its.is_of(account) && !is_there(&its.name));
        calendars.map(|its| its.name.clone()).collect()
    }

    /// The change for the calendars with a tick. All others of the account go.
    pub(in crate::web) fn chosen(
        &self,
        attempt: &Attempt,
        has_tick: impl Fn(usize) -> bool,
        shown_by: Vec<String>,
    ) -> Change {
        let mut calendars = Vec::new();
        let mut names = Vec::new();
        for (place, found) in attempt.found.iter().enumerate() {
            if !has_tick(place) {
                continue;
            }
            let name = self.connected_as(&attempt.account, found);
            let name = name.unwrap_or_else(|| self.free_name(&found.name, &names));
            names.push(name.clone());
            calendars.push((name, found.address.clone()));
        }
        Change::Account {
            account: attempt.account.clone(),
            calendars,
            shown_by,
        }
    }

    /// The names of all calendars that an account has after such a change, and of those that go.
    pub(in crate::web) fn chosen_told(&self, change: &Change) -> (Vec<String>, Vec<String>) {
        let Change::Account {
            account, calendars, ..
        } = change
        else {
            return Default::default();
        };
        let names: Vec<_> = calendars.iter().map(|(name, _)| name.clone()).collect();
        let gone = self.without(account, |name| names.iter().any(|its| its == name));
        (names, gone)
    }

    fn choose(&self, from: &str, attempt: &Waiting<Attempt>) -> String {
        let account = &attempt.what.account;
        let settings = &self.state.setup.settings;
        let (rows, gone) = self.rows(&attempt.what);
        let rows = rows.into_iter().enumerate().map(|(place, row)| {
            // The person has given it this one.
            let known = row.known.filter(|known| known != row.name);
            context! {
                place => place.to_string(),
                name => row.name,
                known => known.map(|name| self.quoted(&name)),
                is_on => row.is_on,
            }
        });
        let gone: Vec<_> = gone.iter().map(|name| self.quoted(name)).collect();
        let screens = self.choosing();
        let sign_in = format!("{}/calendars/add/sign-in", plugin(from));
        let page = context! {
            from,
            back => match settings.account(&account.id) {
                Some(_) => format!("{sign_in}?account={}", account.id),
                None => sign_in,
            },
            number => &attempt.number,
            host => host(&account.address),
            rows => rows.collect::<Vec<_>>(),
            gone => (!gone.is_empty()).then(|| self.list(gone)),
            asks => screens.len() > 1 && !settings.calendars.is_empty(),
            screens,
        };
        self.render("choose.html", page)
    }

    fn file_page(&self, from: &str, replace: Option<&str>, answer: Option<Value>) -> String {
        let page = context! {
            from,
            back => self.back_from(from, replace),
            replace,
            name => replace.map(|name| self.quoted(name)),
            action => match replace {
                Some(name) => {
                    format!("/calendars/file/{}?replace={}", escape_all(from), escape_all(name))
                }
                None => format!("/calendars/file/{}", escape_all(from)),
            },
            most => LARGEST / 1_000_000,
            answer,
        };
        self.render("file.html", page)
    }

    fn back_from(&self, from: &str, replace: Option<&str>) -> String {
        match replace {
            Some(name) => super::calendars::address(from, name),
            None => format!("{}/calendars/add", plugin(from)),
        }
    }

    /// The page for holidays, with the choices of a country if there is one.
    fn holidays_page(
        &self,
        from: &str,
        replace: Option<&str>,
        choices: Option<(&str, &[Region])>,
        answer: Option<Value>,
    ) -> String {
        let settings = &self.state.setup.settings;
        let calendar = replace.and_then(|name| settings.calendar(name));
        let now = calendar.and_then(|its| match &its.source {
            Source::Holidays(its) => Some(its),
            _ => None,
        });
        let mut countries: Vec<_> = COUNTRIES
            .split(' ')
            .map(|code| (self.country(code), code))
            .collect();
        countries.sort_by_cached_key(|(name, _)| sorted(name));
        let home = self.home_country();
        let country = now.map(|its| &*its.country).or(home.as_deref());
        // Those that it has now are only right in the same country.
        let now = now.filter(|its| choices.is_some_and(|(country, _)| country == its.country));
        let page = context! {
            from,
            back => self.back_from(from, replace),
            replace,
            name => replace.map(|name| self.quoted(name)),
            here => match replace {
                Some(name) => {
                    format!("{}/calendars/add/holidays?replace={}", plugin(from), escape_all(name))
                }
                None => format!("{}/calendars/add/holidays", plugin(from)),
            },
            countries => countries.into_iter().map(|(name, code)| context! { name, code }).collect::<Vec<_>>(),
            country,
            chosen_country => choices.map(|(code, _)| context! { code, name => self.country(code) }),
            regions => choices.map(|(_, regions)| {
                let regions = regions.iter().map(|its| {
                    let is_on = now.is_some_and(|now| now.region == its.code && now.group == its.group);
                    context! { value => value(its), name => &its.name, is_on }
                });
                regions.collect::<Vec<_>>()
            }),
            has_schools => choices.is_some_and(|(country, _)| has_schools(country)),
            school => now.is_some_and(|its| its.school),
            answer,
        };
        self.render("holidays.html", page)
    }

    fn no_holidays(
        &self,
        from: &str,
        replace: Option<&str>,
        choices: Option<(&str, &[Region])>,
        fault: Fault,
    ) -> String {
        let (key, status) = (no_days(fault), Some(fault));
        let answer = self.answer(key, from, &self.text("calendars.holidays.service"), status);
        self.holidays_page(from, replace, choices, Some(answer))
    }

    /// The name of a country, or its letters if nobody has one for it.
    pub(in crate::web) fn country(&self, code: &str) -> String {
        match is_country(code) {
            true => self.text(&format!("countries.{code}")),
            false => code.to_owned(),
        }
    }

    /// Where the panel is, as far as the settings say so.
    fn home_country(&self) -> Option<String> {
        let region = self.state.setup.settings.region.clone()?;
        is_country(&region).then_some(region)
    }
}

/// Letters with marks stand beside those without.
fn sorted(name: &str) -> String {
    let plain = |letter: char| match letter {
        'À'..='Å' | 'à'..='å' => 'a',
        'Ç' | 'ç' | 'Č' | 'č' => 'c',
        'È'..='Ë' | 'è'..='ë' => 'e',
        'Ì'..='Ï' | 'ì'..='ï' | 'İ' => 'i',
        'Ò'..='Ö' | 'ò'..='ö' | 'Ø' | 'ø' => 'o',
        'Ù'..='Ü' | 'ù'..='ü' => 'u',
        'Ś' | 'ś' | 'Ş' | 'ş' | 'Š' | 'š' => 's',
        'Ł' | 'ł' => 'l',
        'Ż' | 'ż' | 'Ź' | 'ź' => 'z',
        other => other,
    };
    name.chars().map(plain).collect::<String>().to_lowercase()
}
