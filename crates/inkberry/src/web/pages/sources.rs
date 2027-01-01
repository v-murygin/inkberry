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
pub(super) struct Attempt {
    account: Account,
    /// What it has found, and what stays although it was not looked for.
    found: Vec<Found>,
    /// Whether the first of them is the only one that it has found.
    is_alone: bool,
    /// Who has to be trusted first.
    stranger: Option<Stranger>,
    /// What the change has seen.
    seen: u64,
}

/// The file of a calendar. It goes from the card with this, except if it `stays`.
pub(super) struct Uploaded {
    data: PathBuf,
    /// As `Source::File` has it.
    file: String,
    /// What the phone called it.
    name: String,
    stays: bool,
}

impl Uploaded {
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

/// Looks which calendars there are, and keeps the sign-in for the page that shows them.
async fn attempt(
    site: &Arc<Site>,
    visit: &mut Visit,
    phone: u32,
    from: &str,
    account: Account,
) -> Response {
    let (answer, found) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.find_calendars)((account.clone(), answer));
    let found = found.await.unwrap_or(Err(Unfound {
        fault: Fault::NoAnswer,
        stranger: None,
    }));
    let key = match &found {
        Ok(_) => None,
        Err(Unfound {
            stranger: Some(_), ..
        }) => None,
        Err(Unfound { fault, .. }) => Some((
            match fault {
                Fault::Forbidden => "sign_in",
                Fault::Digest => "digest",
                Fault::Status(_) => "error",
                Fault::NoAnswer | Fault::Stranger => "server",
                _ => "nothing",
            },
            *fault,
        )),
    };
    if let Some((key, fault)) = key {
        let answer = visit.answer(key, from, host(&account.address), Some(fault));
        return refused(visit.sign_in(from, Some(answer), None));
    }
    let change = Change::Account {
        account: account.clone(),
        calendars: Vec::new(),
        shown_by: Vec::new(),
    };
    let (mut found, is_all, stranger) = match found {
        Ok(listed) => (listed.calendars, listed.is_all, None),
        Err(unfound) => (Vec::new(), true, unfound.stranger),
    };
    let is_alone = found.len() == 1;
    if !is_all {
        found.extend(visit.others_of(&account, &found));
    }
    let attempt = Attempt {
        account,
        found,
        is_alone,
        stranger,
        seen: change.seen(&visit.state.setup.settings),
    };
    let attempt = Waiting::new(site, phone, attempt);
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
    let mut account = attempt.what.account;
    if let Some(its) = attempt.what.stranger {
        let trusted = [(its.site.name(), its.fingerprint)];
        account.trusted = trusted.into();
    }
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
    let its = &attempt.what;
    let mut calendars = Vec::new();
    let mut names = Vec::new();
    for place in form.all("calendar") {
        let Some(found) = place.parse().ok().and_then(|at: usize| its.found.get(at)) else {
            continue;
        };
        let name = visit.connected_as(&its.account, found);
        let name = name.unwrap_or_else(|| visit.free_name(&found.name, &names));
        names.push(name.clone());
        calendars.push((name, found.address.clone()));
    }
    let change = Change::Account {
        account: its.account.clone(),
        calendars,
        shown_by: form.all("in").map(str::to_owned).collect(),
    };
    let edit = Edit {
        change: change.clone(),
        seen: its.seen,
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
type NoFile = (&'static str, String);

async fn by_file(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    Extension(phone): Extension<Phone>,
    Path(from): Path<String>,
    request: Request,
) -> Response {
    connection.expect(MOST_READ);
    let (headers, uri) = (request.headers().clone(), request.uri().clone());
    let mut form = Form::parse(uri.query().unwrap_or_default().as_bytes());
    form.set("from", [from.clone()]);
    let id = phone.id;
    let begun = begin(&site, phone, &headers, &uri, form);
    let kind = headers.get(CONTENT_TYPE);
    let kind = kind.and_then(|kind| kind.to_str().ok()).unwrap_or_default();
    let mut pieces = Pieces {
        body: request.into_body(),
        patience: connection.limits.request,
        end: None,
    };
    let held = match &begun {
        Ok(_) => hold(&site, kind.to_owned(), &mut pieces).await,
        Err(_) => Err(("no_file", String::new())),
    };
    while pieces.next().await.is_some() {} // or the answer could get lost
    connection.wait_for_answer();
    let (form, visit) = match begun {
        Ok(begun) => begun,
        Err(answer) => return answer,
    };
    let replace = form.get("replace");
    let looked = match held {
        Ok(file) => {
            let name = file.name.clone();
            let source = Source::File(file.file.clone());
            let looked = look(&site, &visit, id, (&from, replace), source, Some(file)).await;
            looked.map_err(|fault| match fault {
                Fault::TooLarge => ("large_file", name),
                Fault::WebPage | Fault::NotACalendar => ("other_file", name),
                _ => ("lost_file", name),
            })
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
    let (answer, regions) = oneshot::channel();
    let answer = Box::new(|result| drop(answer.send(result))); // the phone may have gone
    (site.links.regions)((country.clone(), answer));
    let regions = match regions.await.unwrap_or(Err(Fault::NoAnswer)) {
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
    if school && !regions.is_empty() && region.is_none() {
        visit.carried = Some(form.clone());
        let answer = visit.answer("region", &from, "", None);
        let page = visit.holidays_page(&from, replace.as_deref(), choices, Some(answer));
        return refused(page);
    }
    let source = Source::Holidays(Holidays {
        region: region.and_then(|its| its.code.clone()),
        group: region.and_then(|its| its.group.clone()),
        school,
        country: country.clone(),
    });
    match look(&site, &visit, id, (&from, replace.as_deref()), source, None).await {
        Ok(page) => Html(page).into_response(),
        Err(fault) => {
            visit.carried = Some(form.clone());
            refused(visit.no_holidays(&from, replace.as_deref(), choices, fault))
        }
    }
}

fn is_country(code: &str) -> bool {
    COUNTRIES.split(' ').any(|its| its == code)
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
                is_changed => attempt.what.account.trusted.contains_key(&its.site.name()),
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

    fn choose(&self, from: &str, attempt: &Waiting<Attempt>) -> String {
        let Attempt {
            account,
            found,
            is_alone,
            ..
        } = &attempt.what;
        let settings = &self.state.setup.settings;
        let names: Vec<_> = found
            .iter()
            .map(|found| self.connected_as(account, found))
            .collect();
        let rows = found.iter().zip(&names).enumerate();
        let rows = rows.map(|(place, (found, name))| {
            context! {
                place => place.to_string(),
                name => &found.name,
                // The person has given it this one.
                known => name.as_ref().filter(|name| **name != found.name).map(|name| self.quoted(name)),
                is_on => name.is_some() || (*is_alone && place == 0),
            }
        });
        let calendars = settings.calendars.iter().filter(|its| its.is_of(account));
        let gone = calendars.filter(|its| !names.contains(&Some(its.name.clone())));
        let gone: Vec<_> = gone.map(|its| self.quoted(&its.name)).collect();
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
        let (key, status) = match fault {
            Fault::Status(_) => ("error", Some(fault)),
            _ => ("silent", None),
        };
        let answer = self.answer(key, from, &self.text("calendars.holidays.service"), status);
        self.holidays_page(from, replace, choices, Some(answer))
    }

    /// The name of a country, or its letters if nobody has one for it.
    pub(super) fn country(&self, code: &str) -> String {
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
