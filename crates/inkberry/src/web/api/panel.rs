//! What belongs to all plugins: the language, the units, the place and the panel. And the board, which a
//! program restarts, switches off and updates on the conditions of the pages.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Bytes;
use axum::extract::State as Of;
use axum::extract::rejection::BytesRejection;
use axum::http::header::HeaderMap;
use axum::http::{StatusCode, Uri};
use axum::response::Response;
use axum::routing::{get, post};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::settings::{Margins, Settings};
use serde::Deserialize;
use serde_json::{from_value, json};
use tokio::time::{Instant, sleep};

use super::changes::{Units, Where, edit, find, refused, said, save};
use super::{MOMENT, answer, look, read, refuse};
use crate::release::own_version;
use crate::system::{PATIENCE, Progress, Wish};
use crate::web::live::lock;
use crate::web::pages::form::{self, Form, role};
use crate::web::site::{Site, State, take_back};

/// Between two looks whether root has taken a wish.
const LOOKS_EVERY: Duration = Duration::from_millis(250);

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/panel", post(change))
        .route("/system", get(board).post(ask))
}

/// What it does not name stays.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Wishes {
    language: Option<String>,
    units: Option<Units>,
    clock: Option<Clock>,
    place: Option<Where>,
    /// How far the panel hangs turned, in degrees.
    rotation: Option<i64>,
    fast: Option<bool>,
    light: Option<bool>,
    margins: Option<Sides>,
    /// Their roles, by the names of the buttons.
    buttons: BTreeMap<String, String>,
    labels: Option<bool>,
}

#[derive(PartialEq, Deserialize)]
enum Clock {
    #[serde(rename = "12")]
    Twelve,
    #[serde(rename = "24")]
    Day,
}

/// Of a mat, in millimetres.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Sides {
    top: Option<u32>,
    right: Option<u32>,
    bottom: Option<u32>,
    left: Option<u32>,
}

async fn change(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let wishes: Wishes = read(body)?;
    let english = look(&site, &headers, &uri);
    let visit = site.visit(None, &headers, &uri, String::new());
    let refused = |refusal: Refusal| refused(&english, &refusal);
    let mut state = visit.state.clone();
    let mut edits = Vec::new();
    // Each change is made on top of the one before, so that a mistake in the last one saves none.
    let mut add = |change: Change, state: &mut State| {
        let edit = edit(change, &state.setup.settings);
        state.setup.settings = form::made(edit.clone(), state).map_err(refused)?;
        edits.push(edit);
        Ok::<_, Response>(())
    };

    // First, because a place in the United States can bring its units.
    if let Some(wanted) = wishes.place {
        let (place, region) = find(&site, &visit.lang, wanted).await?;
        let settings = &state.setup.settings;
        let is_same = settings.place.as_ref() == Some(&place);
        let region = region.or_else(|| settings.region.clone().filter(|_| is_same));
        add(Change::Place { place, region }, &mut state)?;
    }
    if wishes.language.is_some() || wishes.units.is_some() || wishes.clock.is_some() {
        let lang = state.setup.settings.language().to_owned();
        let change = Change::Language {
            lang: wishes.language.unwrap_or(lang),
            imperial: wishes.units.map(|units| units == Units::Imperial),
            twelve_hours: wishes.clock.map(|clock| clock == Clock::Twelve),
        };
        add(change, &mut state)?;
    }

    let panel = state.setup.panel.clone();
    let settings = &state.setup.settings;
    for (is_wrong, field) in [
        (wishes.fast.is_some() && panel.fast.is_none(), "fast"),
        (wishes.light.is_some() && !panel.light, "light"),
        (
            wishes.margins.is_some() && panel.most_margin == 0,
            "margins",
        ),
        (
            wishes.labels.is_some() && panel.buttons.is_empty(),
            "labels",
        ),
    ] {
        if is_wrong {
            return Err(refused(unknown(field)));
        }
    }
    let margins = wishes.margins.map(|new| {
        let old = settings.margins;
        Margins {
            top: new.top.unwrap_or(old.top),
            right: new.right.unwrap_or(old.right),
            bottom: new.bottom.unwrap_or(old.bottom),
            left: new.left.unwrap_or(old.left),
        }
    });
    let hangs = [wishes.fast, wishes.light].iter().any(Option::is_some);
    if wishes.rotation.is_some() || margins.is_some() || hangs {
        let rotation = match wishes.rotation {
            Some(turn) => from_value(json!(turn)).map_err(|_| refused(unknown("rotation")))?,
            None => settings.rotation,
        };
        let change = Change::Panel {
            rotation,
            fast: wishes.fast,
            light: wishes.light,
            margins,
        };
        add(change, &mut state)?;
    }
    if !wishes.buttons.is_empty() || wishes.labels.is_some() {
        let form = buttons(wishes.buttons, wishes.labels, &state.setup.settings);
        let edit = form::read(&form, &state, None).map_err(refused)?;
        add(edit.change, &mut state)?;
    }

    let (_, draws) = save(&site, &english, edits).await?;
    Ok(said(&site, draws, json!({})))
}

fn unknown(field: &str) -> Refusal {
    Refusal::Wrong {
        field: field.to_owned(),
        reason: "unknown",
    }
}

/// The form for the buttons with the roles that they have, and these in their place.
fn buttons(new: BTreeMap<String, String>, labels: Option<bool>, settings: &Settings) -> Form {
    let mut form = Form::default();
    form.set("change", ["buttons".to_owned()]);
    for (button, its) in &settings.buttons {
        form.set(&format!("buttons.{button}"), [role(Some(its))]);
    }
    for (button, its) in new {
        form.set(&format!("buttons.{button}"), [its]);
    }
    if labels.unwrap_or(settings.labels) {
        form.set("labels", ["on".to_owned()]);
    }
    form
}

/// Like the page About, and what the board is at.
async fn board(Of(site): Of<Arc<Site>>, headers: HeaderMap, uri: Uri) -> Response {
    let newest = site.newest().await;
    let visit = look(&site, &headers, &uri);
    answer(json!({
        "version": own_version().to_string(),
        "newest": newest.map(|version| version.to_string()),
        "possible": visit.state.system.is_some(),
        "doing": visit.under_way().map(|(wish, _)| wish.name()),
        "failed": visit.undone(),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    #[serde(rename = "do")]
    wish: Word,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Word {
    Update,
    Restart,
    Off,
}

async fn ask(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, Response> {
    let wish = match read::<Asked>(body)?.wish {
        Word::Update => Wish::Update,
        Word::Restart => Wish::Restart,
        Word::Off => Wish::Off,
    };
    let conflict = |error, text: &str| refuse(StatusCode::CONFLICT, error, text, None);
    let busy = |other: Wish| {
        let text = format!("The board is at something else: {}.", other.name());
        refuse(StatusCode::CONFLICT, "busy", text, Some(MOMENT))
    };
    if lock(&site.state).system.is_none() {
        let text =
            "Nobody is there who could do it: this Inkberry was not set up by its installer.";
        return Err(conflict("no_system", text));
    }

    let mut done = json!({ "result": "doing" });
    match site.progress() {
        Some(Progress::Waiting(_) | Progress::Doing(_)) => {} // it is said below
        _ => {
            if wish == Wish::Update {
                let newest = site.newest().await.filter(|its| *its > own_version());
                let newest = newest.ok_or_else(|| {
                    let text = "No newer version is known. GET /api/system says which one is the \
                                newest, or null if nobody has answered.";
                    conflict("no_update", text)
                })?;
                if lock(&site.state).lacks_panel() {
                    let text = "An update has to wait until the panel works again. The problems in \
                                GET /api/status say what to do.";
                    let status = StatusCode::SERVICE_UNAVAILABLE;
                    return Err(refuse(status, "no_panel", text, None));
                }
                done["version"] = newest.to_string().into();
            }
            site.wish(wish);
        }
    }

    // For the word of root. After its patience the wish is taken back.
    let start = Instant::now();
    loop {
        match site.progress() {
            Some(Progress::Waiting(other) | Progress::Doing(other)) if other != wish => {
                return Err(busy(other));
            }
            Some(Progress::Doing(_)) => return Ok(answer(done)),
            Some(Progress::Waiting(_)) if start.elapsed() <= PATIENCE + MOMENT => {
                sleep(LOOKS_EVERY).await;
            }
            progress => {
                let error = match progress {
                    Some(Progress::Early) => "too_early",
                    _ => "failed",
                };
                let text = look(&site, &headers, &uri).undone();
                let text = text.unwrap_or_else(|| "The board has not reacted.".to_owned());
                return Err(conflict(error, &text));
            }
        }
    }
}

impl Site {
    fn progress(&self) -> Option<Progress> {
        let now = (self.links.now)().steady;
        lock(&self.state).system.as_ref()?.progress(now)
    }

    /// Leaves the wish for root, and takes it back if nobody hears it.
    fn wish(self: &Arc<Site>, wish: Wish) {
        let now = (self.links.now)().steady;
        if let Some(system) = &mut lock(&self.state).system {
            system.ask(wish, now);
            tokio::spawn(take_back(self.clone()));
        }
    }
}
