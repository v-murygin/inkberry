//! The calendars that plugins show: those that are connected, and everything the pages can do with
//! them. No answer has a link, a password or the name that goes with it.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{ConnectInfo, Request, State as Of};
use axum::http::header::HeaderMap;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Router};
use inkberry_core::change::{Change, Refusal, SignIn};
use inkberry_core::settings::{Account, Calendar, Fingerprint, Holidays, Secret, Source};
use serde::Deserialize;
use serde_json::{Value, json};

use super::changes::{edit, named, refused, said, save, with_turn, wrong};
use super::{answer, look, read, refuse};
use crate::fetch::holidays::has_schools;
use crate::fetch::ical::{Fault, Trial};
use crate::web::Connection;
use crate::web::advice::host;
use crate::web::auth::Phone;
use crate::web::live::lock;
use crate::web::pages::Visit;
use crate::web::pages::calendars::{Trials, Waiting, check, keep, open, save_with, take, works};
use crate::web::pages::form::Form;
use crate::web::pages::sources::{
    Attempt, Uploaded, arrive, days, is_country, no_calendar, no_days, region_id, regions, search,
};
use crate::web::site::Site;

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/calendars", get(list).post(connect))
        .route("/calendars/file", post(by_file))
        .route("/calendars/account", post(account))
        .route("/calendars/change", post(change))
}

async fn list(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let visit = look(&site, &headers, &uri);
    answer(json!({ "calendars": visit.calendars_told() }))
}

fn bad(text: &str) -> Response {
    refuse(StatusCode::BAD_REQUEST, "bad_request", text, None)
}

fn no_such_calendar() -> Response {
    let text = "No calendar has this name. GET /api/calendars names them all.";
    refuse(StatusCode::NOT_FOUND, "no_such_calendar", text, None)
}

/// What a source becomes: a new calendar, or the new source of one.
#[derive(Default)]
struct Wanted {
    /// None: that which the calendar gives itself.
    name: Option<String>,
    /// The ids of the plugins that show it. None: all that can.
    shown_by: Option<Vec<String>>,
    /// The name of the calendar that gets the source. The rest of it stays.
    replaces: Option<String>,
}

impl Wanted {
    /// Comes first: until then nothing is asked.
    fn check(&self, visit: &Visit) -> Result<(), Response> {
        let Some(name) = &self.replaces else {
            return shown_by(visit, self.shown_by.clone()).map(drop);
        };
        if self.name.is_some() || self.shown_by.is_some() {
            return Err(bad(
                "`replaces` changes only where the calendar comes from. POST /api/calendars/change \
                 gives it another name, and POST /api/plugins/{id} with `settings` says what a \
                 plugin shows.",
            ));
        }
        let is_there = visit.state.setup.settings.calendar(name).is_some();
        is_there.then_some(()).ok_or_else(no_such_calendar)
    }

    /// Saves it. What is missing is in the language of the panel.
    async fn save(
        self,
        asking: &Asking<'_>,
        source: Source,
        trial: Trial,
        file: Option<Uploaded>,
    ) -> Result<Response, Response> {
        let Asking { site, headers, uri } = *asking;
        let mut visit = look(site, headers, uri);
        let replaces = self.replaces.is_some();
        let name = self.replaces.or(self.name).unwrap_or_else(|| {
            let page = site.visit(None, headers, uri, String::new());
            let proposed = page.proposed(&source, trial.name, file.as_ref());
            page.free_name(&proposed, &[])
        });
        let more = json!({ "name": name.trim(), "events": visit.event_rows(trial.events.iter()) });
        let change = Change::Calendar {
            calendar: Calendar {
                name: name.clone(),
                source,
            },
            replaces,
            shown_by: match replaces {
                true => Vec::new(),
                false => shown_by(&visit, self.shown_by)?,
            },
        };
        let edits = vec![edit(change, &visit.state.setup.settings)];
        let owned = site.clone();
        let saving = |word| async move {
            let saving = async move { owned.change(edits, Some(word)).await };
            save_with(file, saving).await.0
        };
        let (_, draws) = with_turn(site, &visit, saving).await?;
        if replaces {
            works(site, &mut visit, &name); // or it says so again
        }
        Ok(said(site, draws, more))
    }
}

/// The plugins that show a new calendar.
fn shown_by(visit: &Visit, wanted: Option<Vec<String>>) -> Result<Vec<String>, Response> {
    let all: Vec<_> = visit.choosers().cloned().collect();
    let wanted = wanted.unwrap_or_else(|| all.clone());
    if !wanted.iter().all(|id| all.contains(id)) {
        let text = format!(
            "`shown_by`: These plugins in the list choose their calendars: `{}`.",
            all.join("`, `")
        );
        return Err(wrong("shown_by", "unknown", &text));
    }
    Ok(wanted)
}

/// What the program of a request needs for its answer.
struct Asking<'a> {
    site: &'a Arc<Site>,
    headers: &'a HeaderMap,
    uri: &'a Uri,
}

/// `link` or `holidays`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewCalendar {
    link: Option<String>,
    holidays: Option<Days>,
    name: Option<String>,
    shown_by: Option<Vec<String>>,
    replaces: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Days {
    country: Option<String>,
    /// None: the whole country.
    #[serde(default, deserialize_with = "named")]
    region: Option<Option<String>>,
    school: Option<bool>,
}

/// Opens the calendar and saves it, if there is one.
async fn connect(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let sent: NewCalendar = read(body)?;
    let asking = Asking {
        site: &site,
        headers: &headers,
        uri: &uri,
    };
    let wanted = Wanted {
        name: sent.name,
        shown_by: sent.shown_by,
        replaces: sent.replaces,
    };
    let visit = look(&site, &headers, &uri);
    let (source, trial) = match (sent.link, sent.holidays) {
        (Some(link), None) => {
            wanted.check(&visit)?;
            let opened = visit.open_link(&site, &link, wanted.replaces.as_deref());
            let wrong = |(key, text)| wrong("link", key, &format!("`link`: {text}"));
            opened.await.map_err(wrong)?
        }
        (None, Some(wishes)) => {
            wanted.check(&visit)?;
            let source = holidays(&site, &visit, wishes, wanted.replaces.as_deref()).await?;
            let trial = open(&site, &source).await;
            let trial = trial.map_err(|fault| visit.no_holidays_told(fault))?;
            (source, trial)
        }
        _ => {
            let text = "Send exactly one of `link` and `holidays`. Calendars with a password go to \
                        POST /api/calendars/account, and files to POST /api/calendars/file.";
            return Err(bad(text));
        }
    };
    wanted.save(&asking, source, trial, None).await
}

/// The holidays that a program means. What it does not name stays as the calendar has it that
/// `replaces` names, as long as the country does.
async fn holidays(
    site: &Site,
    visit: &Visit,
    wishes: Days,
    replaces: Option<&str>,
) -> Result<Source, Response> {
    let calendar = replaces.and_then(|name| visit.state.setup.settings.calendar(name));
    let now = calendar.and_then(|its| match &its.source {
        Source::Holidays(its) => Some(its),
        _ => None,
    });
    let country = wishes.country.map(|code| code.trim().to_uppercase());
    let country = country.or(now.map(|its| its.country.clone()));
    let country = country.filter(|code| is_country(code)).ok_or_else(|| {
        let text = "`holidays.country`: The two letters of a country, such as `DE`. There are no \
                    holidays for others, or for all at once.";
        wrong("holidays.country", "unknown", text)
    })?;
    let now = now.filter(|its| its.country == country);
    let school = wishes.school.or(now.map(|its| its.school));
    let school = school.unwrap_or_default();
    if school && !has_schools(&country) {
        let text = "`holidays.school`: The holidays of schools are not known for this country. Send \
                    `false`.";
        return Err(wrong("holidays.school", "unknown", text));
    }
    let id = |its: &Holidays| region_id(&its.region, &its.group).map(str::to_owned);
    let region = wishes.region.or(now.map(id));
    let all = regions(site, &country).await;
    let all = all.map_err(|fault| visit.no_holidays_told(fault))?;
    let told = |mut body: Value| {
        let regions = all
            .iter()
            .map(|its| json!({ "id": region_id(&its.code, &its.group), "label": its.name }));
        body["regions"] = regions.collect();
        answer(body)
    };
    let unknown = |reason, text: &str| {
        let text = format!("`holidays.region`: {text}");
        let body = json!({
            "error": "wrong", "text": text, "field": "holidays.region", "reason": reason
        });
        (StatusCode::UNPROCESSABLE_ENTITY, told(body)).into_response()
    };
    let chosen = match &region {
        Some(Some(id)) => {
            let mut regions = all.iter();
            let region = regions.find(|its| region_id(&its.code, &its.group) == Some(id));
            let region = region.ok_or_else(|| {
                let text = "This country has no such region. Send the `id` of one in `regions`, or \
                            `null` for the whole country.";
                unknown("unknown", text)
            })?;
            Some(region)
        }
        None if !all.is_empty() => {
            let text = "The regions of this country have days of their own. Ask for the region, and \
                        send its `id` as `region`, or `null` for what the whole country has.";
            let body = told(json!({ "error": "several", "text": text }));
            return Err((StatusCode::CONFLICT, body).into_response());
        }
        _ => None,
    };
    days(&country, &all, chosen, school).ok_or_else(|| {
        let text = "The holidays of schools are only known for a region. Send the `id` of one in \
                    `regions`.";
        unknown("region", text)
    })
}

impl Visit {
    fn no_holidays_told(&self, fault: Fault) -> Response {
        let service = self.text("calendars.holidays.service");
        let (_, text) = self.untaken(no_days(fault), &service);
        refuse(StatusCode::CONFLICT, "failed", text, None)
    }
}

/// The body is the form of the page: a browser and curl send a file so. The rest is in the address.
async fn by_file(
    Of(site): Of<Arc<Site>>,
    ConnectInfo(connection): ConnectInfo<Connection>,
    headers: HeaderMap,
    uri: Uri,
    request: Request,
) -> Result<Response, Response> {
    let visit = look(&site, &headers, &uri);
    let wanted = of_address(&uri).and_then(|wanted| wanted.check(&visit).map(|()| wanted));
    let held = arrive(&site, &connection, request, wanted.is_ok()).await;
    let wanted = wanted?;
    let refuse = |(key, name): (&'static str, String)| {
        let (_, text) = visit.untaken(key, &name);
        match key {
            "card_full" => refuse(StatusCode::INSUFFICIENT_STORAGE, key, text, None),
            _ => wrong("file", key, &format!("`file`: {text}")),
        }
    };
    let file = held.map_err(refuse)?;
    let source = file.source();
    let trial = open(&site, &source).await;
    let trial = trial.map_err(|fault| refuse((no_calendar(fault), file.name.clone())))?;
    let asking = Asking {
        site: &site,
        headers: &headers,
        uri: &uri,
    };
    wanted.save(&asking, source, trial, Some(file)).await
}

fn of_address(uri: &Uri) -> Result<Wanted, Response> {
    let mut wanted = Wanted::default();
    for (field, value) in Form::parse(uri.query().unwrap_or_default().as_bytes()).fields() {
        match &*field {
            "name" => wanted.name = Some(value),
            "shown_by" => wanted.shown_by.get_or_insert_default().push(value),
            "replaces" => wanted.replaces = Some(value),
            _ => {
                let text = "The address takes `name`, `shown_by`, once for each plugin, and \
                            `replaces`.";
                return Err(bad(text));
            }
        }
    }
    Ok(wanted)
}

/// Exactly one of them.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    /// Looks which calendars there are.
    SignIn(Typed),
    /// Agrees to the certificate that was shown, and looks then.
    Trust(Trusted),
    /// Connects those, and disconnects the others of the account.
    Choose(Choice),
}

/// With `calendar` the rest is what the account of this one has already.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Typed {
    calendar: Option<String>,
    address: Option<String>,
    user: Option<String>,
    password: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    tried: String,
    fingerprint: Fingerprint,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    tried: String,
    /// None: those that are connected, or the only one.
    calendars: Option<Vec<usize>>,
    /// Those that show a new one. None: all that can.
    shown_by: Option<Vec<String>>,
}

async fn account(
    Of(site): Of<Arc<Site>>,
    Extension(phone): Extension<Phone>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let step = read(body)?;
    let visit = look(&site, &headers, &uri);
    let of_this = |number: &str| {
        let now = (site.links.now)().steady;
        let mut trials = lock(&site.trials);
        take(trials.attempts(), number, phone.id, now).ok_or_else(|| {
            let text = "No sign-in with this number waits: each is for the computer that has sent \
                        it, for 10 minutes and for one time. Send `sign_in` again.";
            refuse(StatusCode::NOT_FOUND, "nothing_found", text, None)
        })
    };
    let account = match step {
        Step::SignIn(typed) => typed.account(&visit)?,
        Step::Trust(Trusted { tried, fingerprint }) => {
            let attempt = of_this(&tried)?;
            let stranger = attempt.what.stranger.as_ref();
            if stranger.map(|its| its.fingerprint) != Some(fingerprint) {
                keep(&site, Trials::attempts, attempt);
                let text = "`fingerprint`: This is not the one that the sign-in has met. Somebody \
                            who knows the device has to compare it first.";
                return Err(wrong("fingerprint", "other", text));
            }
            attempt.what.trusting()
        }
        Step::Choose(choice) => {
            let mut attempt = of_this(&choice.tried)?;
            let chosen = choose(&site, &visit, &mut attempt, choice).await;
            if chosen.is_err() {
                keep(&site, Trials::attempts, attempt); // it can be sent once more
            }
            return chosen;
        }
    };
    let address = account.address.clone();
    let attempt = search(&site, &visit, account).await.map_err(|(key, _)| {
        let field = match key {
            "sign_in" => "password",
            _ => "address",
        };
        let (_, text) = visit.untaken(key, host(&address));
        wrong(field, key, &format!("`{field}`: {text}"))
    })?;
    let attempt = Waiting::new(&site, phone.id, attempt);
    let found = match &attempt.what.stranger {
        Some(_) => unknown_certificate(&visit, &attempt),
        None => {
            let (rows, gone) = visit.rows(&attempt.what);
            let rows = rows.into_iter().enumerate().map(|(id, row)| {
                json!({
                    "id": id, "name": row.name, "connected_as": row.known, "chosen": row.is_on
                })
            });
            answer(json!({
                "result": "found",
                "tried": attempt.number,
                "calendars": rows.collect::<Vec<_>>(),
                "gone": gone,
                "text": "Nothing is saved yet. Send `choose` with `tried` and the `id` of each \
                         calendar that is wanted, within 10 minutes. All others of this account \
                         are disconnected.",
            }))
        }
    };
    keep(&site, Trials::attempts, attempt);
    Ok(found)
}

impl Typed {
    /// The account as it would be saved.
    fn account(self, visit: &Visit) -> Result<Account, Response> {
        let settings = &visit.state.setup.settings;
        let known = self.calendar.map(|name| {
            let mut accounts = settings.accounts.iter();
            let calendar = settings.calendar(&name);
            let known = calendar.and_then(|its| accounts.find(|account| its.is_of(account)));
            known.ok_or_else(|| {
                let text = "`calendar`: No calendar with a password has this name. GET \
                            /api/calendars names them all.";
                wrong("calendar", "unknown", text)
            })
        });
        let known = known.transpose()?;
        let address = self
            .address
            .or(known.map(|its| its.address.url().to_owned()));
        let user = self.user.or(known.map(|its| its.user.clone()));
        let password = self.password.map(|its| its.trim().to_owned());
        // An empty one is as good as none, like on the page.
        let password = password.filter(|its| !its.is_empty());
        let password = password.map(|its| Secret::new(&its)).transpose();
        let account = password.map_err(|_| Refusal::Wrong {
            field: "password".to_owned(),
            reason: "no_secret",
        });
        let account = account.and_then(|password| {
            SignIn {
                id: known.map(|its| its.id.clone()),
                address: address.unwrap_or_default(),
                user: user.unwrap_or_default(),
                password,
            }
            .account(settings)
        });
        account.map_err(|refusal| match refusal {
            // As the program calls it, and not the form.
            Refusal::Wrong { reason, field } if field == "secret.password" => {
                let field = "password".to_owned();
                refused(visit, &Refusal::Wrong { field, reason })
            }
            refusal => refused(visit, &refusal),
        })
    }
}

/// The certificate of a device at home, for a person to compare.
fn unknown_certificate(visit: &Visit, attempt: &Waiting<Attempt>) -> Response {
    let Some(its) = &attempt.what.stranger else {
        unreachable!("it was asked for");
    };
    let title = visit.text(match attempt.what.is_changed() {
        true => "plugins.trust.changed",
        false => "plugins.trust.title",
    });
    let text = |key: &str| visit.text_with(key, json!({ "host": its.site.host }));
    let text = format!(
        "{title}. {} {}",
        text("calendars.trust.what"),
        text("calendars.trust.compare")
    );
    let body = json!({
        "error": "unknown_certificate",
        "text": text,
        "tried": attempt.number,
        "certificate": { "site": its.site.name(), "fingerprint": its.fingerprint },
    });
    (StatusCode::CONFLICT, answer(body)).into_response()
}

async fn choose(
    site: &Site,
    visit: &Visit,
    attempt: &mut Waiting<Attempt>,
    choice: Choice,
) -> Result<Response, Response> {
    if attempt.what.stranger.is_some() {
        return Err(unknown_certificate(visit, attempt));
    }
    let (rows, _) = visit.rows(&attempt.what);
    let ids = choice.calendars.unwrap_or_else(|| {
        let rows = rows.iter().enumerate().filter(|(_, row)| row.is_on);
        rows.map(|(id, _)| id).collect()
    });
    if ids.iter().any(|id| *id >= rows.len()) {
        let text = "`calendars`: The sign-in has found no calendar with this `id`.";
        return Err(wrong("calendars", "unknown", text));
    }
    let shown_by = shown_by(visit, choice.shown_by)?;
    let change = visit.chosen(&attempt.what, |place| ids.contains(&place), shown_by);
    let (connected, disconnected) = visit.chosen_told(&change);
    let mut edit = edit(change, &visit.state.setup.settings);
    // What was there when the program saw what is found.
    let now = std::mem::replace(&mut edit.seen, attempt.what.seen);
    let saved = save(site, visit, vec![edit]).await;
    let (_, draws) = saved.inspect_err(|_| attempt.what.seen = now)?;
    let more = json!({ "connected": connected, "disconnected": disconnected });
    Ok(said(site, draws, more))
}

/// Exactly one of them, for a calendar with this name.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Wish {
    Rename(NewName),
    Check(String),
    Disconnect(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewName {
    name: String,
    to: String,
}

async fn change(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let wish = read(body)?;
    let mut visit = look(&site, &headers, &uri);
    let settings = &visit.state.setup.settings;
    let (Wish::Rename(NewName { name, .. }) | Wish::Check(name) | Wish::Disconnect(name)) = &wish;
    let calendar = settings.calendar(name).ok_or_else(no_such_calendar)?;
    let (change, name) = match wish {
        Wish::Check(name) => {
            let source = calendar.source.clone();
            return look_again(&site, &mut visit, &name, &source).await;
        }
        Wish::Rename(NewName { name, to }) => {
            let new = to.trim().to_owned();
            (Change::RenameCalendar { name, to }, new)
        }
        Wish::Disconnect(name) => (Change::RemoveCalendar { name: name.clone() }, name),
    };
    let (_, draws) = save(&site, &visit, vec![edit(change, settings)]).await?;
    Ok(said(&site, draws, json!({ "name": name })))
}

/// Opens it now. If it opens its events come anew, and nobody says whether the panel draws for them,
/// so that counts.
async fn look_again(
    site: &Site,
    visit: &mut Visit,
    name: &str,
    source: &Source,
) -> Result<Response, Response> {
    site.take_turn()?;
    let (result, renews) = check(site, visit, name, source).await;
    if !renews {
        site.give_turn_back();
    }
    match result {
        Some(Ok(())) => Ok(answer(json!({ "result": "opens", "name": name }))),
        Some(Err(_)) => {
            let why = visit.calendar_trouble(name).unwrap_or_default();
            Err(refuse(StatusCode::CONFLICT, "failed", why, None))
        }
        None => Ok(said(site, None, json!({ "name": name }))),
    }
}
