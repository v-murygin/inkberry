//! What a program can write and set. Each change goes the way of a form, so the same is checked: the
//! board fills in what the program does not name, and what the form would have seen.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path, State as Of};
use axum::http::header::HeaderMap;
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use inkberry_core::Map;
use inkberry_core::change::{Change, Edit, Refusal};
use inkberry_core::data::Place;
use inkberry_core::input::{Entry, Seen, SentLine, TAKES_OVER, mark};
use inkberry_core::manifest::{Input, InputKind, Manifest, SettingKind};
use inkberry_core::settings::{Screen, Secret, Settings, Weekday};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use tokio::time::timeout;

use super::{PATIENCE, answer, look, no_clock, read, refuse, whole_seconds, word};
use crate::fetch::places::Found;
use crate::run::Word;
use crate::web::live::lock;
use crate::web::pages::Visit;
use crate::web::pages::form::{self, Form};
use crate::web::site::{Site, status};

type Body = Result<Bytes, BytesRejection>;

pub(super) fn routes() -> Router<Arc<Site>> {
    Router::new()
        .route("/note", post(write_note))
        .route("/tasks", post(write_tasks))
        .route("/schedule", post(change_schedule))
        .route("/plugins", post(add))
        .route("/plugins/{id}", post(change))
        .route("/plugins/{id}/delete", post(delete))
}

/// For what can be taken away with `null`: whether it is named at all.
pub(super) fn named<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

/// The answer to a change. `draws` as in `Saved`.
pub(super) fn said(site: &Site, draws: Option<bool>, mut more: Value) -> Response {
    match draws {
        Some(true) => {
            more["result"] = "drawing".into();
            // Nobody has pressed a button, so it is never the fast refresh.
            let time = lock(&site.state).setup.panel.normal;
            more["seconds"] = whole_seconds(time).into();
        }
        Some(false) => more["result"] = "saved".into(),
        None => {
            more["result"] = "pending".into();
            return (StatusCode::ACCEPTED, answer(more)).into_response();
        }
    }
    answer(more)
}

/// Why a change is not made. `visit` is that of `look`.
pub(super) fn refused(visit: &Visit, refusal: &Refusal) -> Response {
    let (error, text) = match refusal {
        Refusal::Wrong { field, reason } => {
            // As the setup calls them, and not the forms.
            let named = &match field.strip_prefix("margin.") {
                Some(side) => format!("margins.{side}"),
                None if field == "lang" => "language".to_owned(),
                None if field == "calendar" => "calendars".to_owned(),
                None => field.clone(),
            };
            let mut text = format!("`{named}`: {}", visit.wrong(field, reason));
            if *reason == "unknown" {
                text += " GET /api/setup says what there is.";
            }
            return wrong(named, reason, &text);
        }
        Refusal::Changed => (
            "changed",
            "Somebody else has changed this at the same moment. Look at it again before you send \
             your change once more."
                .to_owned(),
        ),
        Refusal::NotSaved(_) => ("not_saved", visit.text("refused.card")),
        Refusal::NoClock => return no_clock(),
        Refusal::Gone => return no_such_plugin(),
    };
    refuse(status(refusal), error, text, None)
}

pub(super) fn wrong(field: &str, reason: &str, text: &str) -> Response {
    let body = json!({ "error": "wrong", "text": text, "field": field, "reason": reason });
    (StatusCode::UNPROCESSABLE_ENTITY, answer(body)).into_response()
}

pub(super) fn no_such_plugin() -> Response {
    let text = "No plugin in the list has this id, or its files are gone. GET /api/status names them \
                all.";
    refuse(StatusCode::NOT_FOUND, "no_such_plugin", text, None)
}

/// The plugin into which people write this. Without an id it has to be the only one.
fn writes<'a>(
    visit: &'a Visit,
    id: Option<&str>,
    wanted: InputKind,
) -> Result<(&'a Screen, &'a Manifest, &'a Input), Response> {
    let list = visit.state.setup.list();
    let list = list.filter_map(|(screen, manifest)| {
        let input = manifest.inputs.first().filter(|its| its.kind == wanted)?;
        Some((screen, manifest, input))
    });
    let list: Vec<_> = list
        .filter(|(screen, ..)| id.is_none_or(|id| screen.id == id))
        .collect();
    let what = match wanted {
        InputKind::Text => "note",
        InputKind::List => "tasks",
    };
    match list[..] {
        [its] => Ok(its),
        [] => {
            let text = match id {
                Some(_) => format!(
                    "No plugin in the list with this id takes this. GET /api/status shows those \
                     with `{what}`."
                ),
                None => format!(
                    "No plugin for this is in the list. POST /api/plugins with {{\"plugin\": \
                     \"{what}\"}} adds one."
                ),
            };
            Err(refuse(StatusCode::NOT_FOUND, "no_such_plugin", text, None))
        }
        _ => {
            let ids = list.iter().map(|(screen, ..)| &*screen.id);
            let ids = ids.collect::<Vec<_>>().join("`, `");
            let text = format!("Several plugins take this. Send the `id` of one: `{ids}`.");
            Err(refuse(StatusCode::CONFLICT, "several", text, None))
        }
    }
}

/// Sends what is written, and says whether the panel draws. None: it takes longer.
pub(super) async fn enter(
    site: &Site,
    visit: &Visit,
    id: &str,
    entry: Entry,
) -> Result<Option<bool>, Response> {
    site.take_turn()?;
    let (word, drawn) = word();
    let draws = async {
        match site.enter_with(id.to_owned(), entry, Some(word)).await {
            Ok(true) => Ok(drawn.await.ok()), // the picture can be the same all the same
            other => other.map(Some),
        }
    };
    let draws = timeout(PATIENCE, draws).await.unwrap_or(Ok(None));
    let draws = draws.map_err(|refusal| {
        site.give_turn_back();
        refused(visit, &refusal)
    })?;
    if draws == Some(false) {
        site.give_turn_back();
    }
    Ok(draws)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewNote {
    /// None takes the note away. It has to be there.
    #[serde(deserialize_with = "Option::deserialize")]
    text: Option<String>,
    id: Option<String>,
}

/// A new note takes the place of the old one, whoever has written it.
async fn write_note(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Body,
) -> Result<Response, Response> {
    let NewNote { text, id } = read(body)?;
    let visit = look(&site, &headers, &uri);
    let (screen, manifest, _) = writes(&visit, id.as_deref(), InputKind::Text)?;
    let old = visit.message(&screen.id);
    let seen = old.as_ref().map(|note| note.sent);
    let mut more = json!({ "id": screen.id });
    if text.is_some() && visit.takes_over(screen, manifest) {
        more["minutes"] = TAKES_OVER.as_mins().into();
    }
    let entry = match (text, seen) {
        (Some(text), seen) => Entry::Text { text, seen },
        (None, Some(seen)) => Entry::Clear { seen },
        (None, None) => return Ok(said(&site, Some(false), more)),
    };
    if let Some(old) = old {
        more["replaced"] = old.text.into();
    }
    let draws = enter(&site, &visit, &screen.id, entry).await?;
    Ok(said(&site, draws, more))
}

/// All of it is one change.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Tasks {
    id: Option<String>,
    add: Vec<String>,
    done: Vec<u64>,
    /// Put back.
    open: Vec<u64>,
    change: BTreeMap<u64, String>,
    delete: Vec<u64>,
    /// Those that come first.
    order: Vec<u64>,
}

async fn write_tasks(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Body,
) -> Result<Response, Response> {
    let sent: Tasks = read(body)?;
    let visit = look(&site, &headers, &uri);
    let (screen, _, input) = writes(&visit, sent.id.as_deref(), InputKind::List)?;
    let (open, done) = visit.tasks(&screen.id, input).unwrap_or_default();
    let lines: Vec<_> = open.into_iter().chain(done).collect();

    let lists = [&sent.done, &sent.open, &sent.delete, &sent.order];
    let mut ids = lists.into_iter().flatten().chain(sent.change.keys());
    if let Some(id) = ids.find(|id| lines.iter().all(|line| line.id != **id)) {
        let text = format!("There is no task {id}. GET /api/status names them all.");
        return Err(refuse(StatusCode::NOT_FOUND, "no_such_task", text, None));
    }

    // As the page sends them: an empty text deletes, and another order moves.
    let lines = lines.iter().enumerate().map(|(place, line)| {
        let is_done = line.done.is_some();
        let text = match sent.delete.contains(&line.id) {
            true => Some(String::new()),
            false => sent.change.get(&line.id).cloned(),
        };
        SentLine {
            id: line.id,
            text,
            done: sent.done.contains(&line.id) || is_done && !sent.open.contains(&line.id),
            seen: Seen {
                mark: mark(&line.text),
                done: is_done,
                place,
            },
        }
    });
    let mut lines: Vec<_> = lines.collect();
    let place = |id| sent.order.iter().position(|its| *its == id);
    lines.sort_by_key(|line| place(line.id).unwrap_or(usize::MAX));
    let entry = Entry::List {
        lines,
        new: sent.add,
        button: None,
    };
    let draws = enter(&site, &visit, &screen.id, entry).await?;
    Ok(said(&site, draws, json!({ "id": screen.id })))
}

/// Makes all changes or none. Gives the id of a new plugin and whether the panel draws.
pub(super) async fn save(
    site: &Site,
    visit: &Visit,
    edits: Vec<Edit>,
) -> Result<(Option<String>, Option<bool>), Response> {
    if edits.is_empty() {
        return Ok((None, Some(false)));
    }
    let change = |word| site.change(edits, Some(word));
    let (saved, draws) = with_turn(site, visit, change).await?;
    Ok((saved.screen, draws))
}

/// Does something for which the panel can draw, as it tells the `Word`.
pub(super) async fn with_turn<T, Done>(
    site: &Site,
    visit: &Visit,
    change: impl FnOnce(Word) -> Done,
) -> Result<(T, Option<bool>), Response>
where
    Done: Future<Output = Result<T, Refusal>>,
{
    site.take_turn()?;
    let (word, drawn) = word();
    let done = change(word).await.map_err(|refusal| {
        site.give_turn_back();
        refused(visit, &refusal)
    })?;
    Ok((done, site.hear(drawn).await))
}

/// A change of what is there now.
pub(super) fn edit(change: Change, settings: &Settings) -> Edit {
    let seen = change.seen(settings);
    Edit { change, seen }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Schedule {
    /// Those that come first. The others follow as they are.
    order: Option<Vec<String>>,
    change_every_minutes: Option<u32>,
    by_hand_minutes: Option<u32>,
}

async fn change_schedule(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Body,
) -> Result<Response, Response> {
    let sent: Schedule = read(body)?;
    let visit = look(&site, &headers, &uri);
    let settings = &visit.state.setup.settings;
    let mut order = sent.order.unwrap_or_default();
    let ids = settings.screens.iter().map(|screen| &screen.id);
    let rest: Vec<_> = ids.filter(|id| !order.contains(id)).cloned().collect();
    order.extend(rest);
    let every = sent.change_every_minutes;
    let by_hand = sent.by_hand_minutes;
    let change = Change::Schedule {
        order,
        when: BTreeMap::new(),
        change_every_minutes: every.unwrap_or(settings.change_every_minutes),
        by_hand_minutes: by_hand.unwrap_or(settings.by_hand_minutes),
    };
    let (_, draws) = save(&site, &visit, vec![edit(change, settings)]).await?;
    Ok(said(&site, draws, json!({})))
}

async fn delete(
    Of(site): Of<Arc<Site>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    uri: Uri,
) -> Result<Response, Response> {
    let visit = look(&site, &headers, &uri);
    let settings = &visit.state.setup.settings;
    if settings.screens.iter().all(|screen| screen.id != id) {
        return Err(no_such_plugin());
    }
    let change = Change::Remove { id: id.clone() };
    let (_, draws) = save(&site, &visit, vec![edit(change, settings)]).await?;
    Ok(said(&site, draws, json!({ "id": id })))
}

/// What a program wants of a plugin. What it does not name stays.
#[derive(Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Wishes {
    plugin: Option<String>,
    /// None: that of the plugin.
    #[serde(deserialize_with = "named")]
    name: Option<Option<String>>,
    /// None: always.
    #[serde(deserialize_with = "named")]
    hours: Option<Option<When>>,
    out: Option<bool>,
    /// For today.
    rest: Option<bool>,
    look: Option<String>,
    view: Option<String>,
    /// None: that of the panel.
    #[serde(deserialize_with = "named")]
    place: Option<Option<Where>>,
    /// None: as at home.
    #[serde(deserialize_with = "named")]
    units: Option<Option<Units>>,
    settings: Map,
    /// None takes one away.
    secrets: BTreeMap<String, Option<String>>,
    /// The certificate of a device at home.
    trust: Option<Trust>,
}

/// The times as people type them.
#[derive(PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct When {
    from: Option<String>,
    to: Option<String>,
    days: Option<Vec<Weekday>>,
}

#[derive(PartialEq, Deserialize)]
#[serde(
    untagged,
    expecting = "`place` is a name, or has `name`, `latitude`, `longitude` and `time_zone`"
)]
pub(super) enum Where {
    /// To look for.
    Name(String),
    Found(Spot),
}

/// A place with its country, which only the panel keeps.
#[derive(PartialEq, Serialize, Deserialize)]
pub(super) struct Spot {
    #[serde(flatten)]
    place: Place,
    /// Like "DE".
    #[serde(default)]
    region: Option<String>,
}

#[derive(PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Units {
    Metric,
    Imperial,
}

#[derive(PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Trust {
    site: String,
    fingerprint: String,
}

async fn add(
    Of(site): Of<Arc<Site>>,
    headers: HeaderMap,
    uri: Uri,
    body: Body,
) -> Result<Response, Response> {
    let wishes: Wishes = read(body)?;
    let Some(plugin) = wishes.plugin.clone() else {
        let text = "`plugin` is missing: the id of a plugin on the board.";
        return Err(refuse(StatusCode::BAD_REQUEST, "bad_request", text, None));
    };
    if !lock(&site.state).plugins.contains_key(&plugin) {
        let text = "There is no plugin with this id on the board. POST /api/install reads one from \
                    the store.";
        return Err(refuse(StatusCode::NOT_FOUND, "no_such_plugin", text, None));
    }
    set(&site, &headers, &uri, None, plugin, wishes).await
}

async fn change(
    Of(site): Of<Arc<Site>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    uri: Uri,
    body: Body,
) -> Result<Response, Response> {
    let wishes: Wishes = read(body)?;
    let plugin = {
        let state = lock(&site.state);
        let screen = state.setup.screen(&id);
        screen.map(|(screen, _)| screen.plugin.clone())
    };
    let plugin = wishes
        .plugin
        .clone()
        .or(plugin)
        .ok_or_else(no_such_plugin)?;
    set(&site, &headers, &uri, Some(id), plugin, wishes).await
}

/// Changes a plugin, or adds one to the list if it has no id yet.
async fn set(
    site: &Site,
    headers: &HeaderMap,
    uri: &Uri,
    id: Option<String>,
    plugin: String,
    mut wishes: Wishes,
) -> Result<Response, Response> {
    let english = look(site, headers, uri);
    let refused = |refusal: Refusal| refused(&english, &refusal);
    // What a page proposes and saves, such as the name of a second one, is in the language of the
    // panel.
    let visit = site.visit(None, headers, uri, String::new());
    let settings = &visit.state.setup.settings;
    let (rest, trust) = (wishes.rest.take(), wishes.trust.take());
    let is_set = id.is_none() || wishes != Wishes::default();
    let mut edits = Vec::new();

    // First, because it goes again if the address changes.
    if let Some(trust) = trust {
        let id = of_listed(&id, "trust").map_err(refused)?;
        let read = form::read(&trust.form(id), &visit.state, visit.today());
        edits.push(edit(read.map_err(refused)?.change, settings));
    }
    let mut forgotten = Vec::new();
    if is_set {
        let place = match wishes.place.take() {
            Some(Some(wanted)) => Some(Some(find(site, &visit.lang, wanted).await?.0)),
            other => other.map(|_| None),
        };
        let kept = |key: &String| !matches!(wishes.secrets.get(key), Some(None));
        let screen = settings
            .screens
            .iter()
            .find(|its| Some(&its.id) == id.as_ref());
        let secrets = screen.into_iter().flat_map(|its| its.secrets.keys());
        forgotten = secrets.filter(|key| kept(key)).cloned().collect();
        let wished = wished(&visit, id.as_deref(), &plugin, place, wishes).map_err(refused)?;
        // Before anything is saved.
        let made = form::made(wished.clone(), &visit.state).map_err(refused)?;
        let screen = made.screens.iter().find(|its| Some(&its.id) == id.as_ref());
        forgotten.retain(|key| screen.is_some_and(|its| !its.secrets.contains_key(key)));
        edits.push(wished);
    }
    if let Some(rests) = rest {
        let id = of_listed(&id, "rest").map_err(refused)?.to_owned();
        let day = rests.then(|| visit.today().ok_or(Refusal::NoClock));
        let day = day.transpose().map_err(refused)?;
        edits.push(edit(Change::Rest { id, day }, settings));
    }

    let (new, draws) = save(site, &english, edits).await?;
    let mut more = json!({ "id": id.or(new) });
    if !forgotten.is_empty() {
        more["forgotten"] = json!(forgotten);
    }
    Ok(said(site, draws, more))
}

/// For what only one that is in the list has.
fn of_listed<'a>(id: &'a Option<String>, field: &str) -> Result<&'a str, Refusal> {
    id.as_deref().ok_or_else(|| Refusal::Wrong {
        field: field.to_owned(),
        reason: "unknown",
    })
}

impl Trust {
    fn form(self, id: &str) -> Form {
        let mut form = Form::default();
        for (name, value) in [
            ("change", "trust".to_owned()),
            ("id", id.to_owned()),
            ("site", self.site),
            ("fingerprint", self.fingerprint),
        ] {
            form.set(name, [value]);
        }
        form
    }
}

/// Finds a place by its name, as the pages do, if there is only one. Gives its country, too.
pub(super) async fn find(
    site: &Site,
    lang: &str,
    wanted: Where,
) -> Result<(Place, Option<String>), Response> {
    let name = match wanted {
        Where::Found(Spot { place, region }) => return Ok((place, region)),
        Where::Name(name) => name,
    };
    let found = match name.trim() {
        "" => Ok(Vec::new()),
        name => site.find(name.to_owned(), lang.to_owned()).await,
    };
    let mut found = found.map_err(|_| {
        let text = "The search for places does not answer. Try again later, or send the place with \
                    `name`, `latitude`, `longitude` and `time_zone`.";
        refuse(StatusCode::CONFLICT, "failed", text, None)
    })?;
    match found.len() {
        0 => Err(wrong(
            "place",
            "unknown",
            "`place`: No place with this name is found. Try the next larger town.",
        )),
        1 => {
            let Found { place, region, .. } = found.remove(0);
            Ok((place, region))
        }
        _ => {
            let text =
                "There are several places with this name. Send the `place` of the right one.";
            let places = found.into_iter();
            let places = places.map(
                |Found {
                     place,
                     region,
                     detail,
                 }| {
                    json!({ "detail": detail, "place": Spot { place, region } })
                },
            );
            let body = json!({
                "error": "several", "text": text, "places": places.collect::<Vec<_>>()
            });
            Err((StatusCode::CONFLICT, answer(body)).into_response())
        }
    }
}

/// The form of the plugin with what the program names in it.
fn wished(
    visit: &Visit,
    id: Option<&str>,
    plugin: &str,
    own_place: Option<Option<Place>>,
    wishes: Wishes,
) -> Result<Edit, Refusal> {
    let state = &visit.state;
    let form = match id {
        Some(id) => visit.form_of(id),
        None => visit.new_form(plugin, own_place.clone().flatten()),
    };
    let mut form = form.ok_or(Refusal::Gone)?;
    form.set("plugin", [plugin.to_owned()]);
    match wishes.hours {
        Some(Some(when)) => {
            let screen = id.and_then(|id| state.setup.screen(id));
            if screen.is_none_or(|(screen, _)| screen.when.is_none()) {
                // Until now it was always there: a day alone means the whole of it.
                for name in ["from", "to"] {
                    form.set(name, ["00:00".to_owned()]);
                }
            }
            form.set("when", ["chosen".to_owned()]);
            for (name, time) in [("from", when.from), ("to", when.to)] {
                if let Some(time) = time {
                    form.set(name, [time]);
                }
            }
            if let Some(days) = when.days {
                let days = days.iter().map(|day| json!(day));
                form.set("day", days.filter_map(|day| Some(day.as_str()?.to_owned())));
            }
        }
        Some(None) => form.set("when", ["always".to_owned()]),
        None => {}
    }
    let mut edit = form::read(&form, state, visit.today())?;
    let Change::Screen {
        name,
        view,
        out,
        theme,
        place,
        imperial,
        settings,
        secrets,
        ..
    } = &mut edit.change
    else {
        unreachable!("it is the form of a plugin");
    };
    // In a form the choice of hours also puts a plugin back.
    *out = wishes.out;
    if let Some(new) = wishes.name {
        *name = Some(new.unwrap_or_default());
    }
    *theme = wishes.look.or(theme.take());
    *view = wishes.view.or(view.take());
    if let Some(own) = own_place {
        *place = Some(own);
    }
    if let Some(units) = wishes.units {
        *imperial = Some(units.map(|units| units == Units::Imperial));
    }
    let manifest = state.setup.plugins.get(plugin);
    let kind = |key: &str| {
        let mut all = manifest?.settings.iter();
        Some(all.find(|its| its.key == key)?.kind)
    };
    for (key, value) in wishes.settings {
        let value = match (kind(&key), value) {
            (Some(SettingKind::Address), Value::String(typed)) => form::address(&typed).into(),
            (Some(SettingKind::Calendar), names @ (Value::Array(_) | Value::String(_))) => {
                // A text is one of them, or none. That stands in old settings, so the core takes it.
                let names = match names {
                    Value::Array(names) => names,
                    name if name == "" => Vec::new(),
                    name => vec![name],
                };
                let names: Option<Vec<_>> = names.iter().map(Value::as_str).collect();
                let all = &state.setup.settings;
                let names = names.filter(|its| its.iter().all(|its| all.calendar(its).is_some()));
                let names = names.ok_or_else(|| Refusal::Wrong {
                    field: format!("settings.{key}"),
                    reason: "unknown",
                })?;
                form::calendars(names, all).into()
            }
            (_, value) => value,
        };
        settings.insert(key, value);
    }
    for (key, typed) in wishes.secrets {
        let secret = typed.map(|typed| Secret::new(&typed)).transpose();
        let secret = secret.map_err(|_| Refusal::Wrong {
            field: format!("secret.{key}"),
            reason: "no_secret",
        })?;
        secrets.insert(key, secret);
    }
    Ok(edit)
}
