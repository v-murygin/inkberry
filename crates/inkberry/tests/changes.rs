//! What programs on a computer at home can change: notes, tasks, the schedule and the plugins.

#[path = "common/site.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use inkberry::fetch::Site;
use inkberry::fetch::device::Stranger;
use inkberry::fetch::places::Found;
use inkberry::plugins::open_beside;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::web::site::Saved;
use inkberry_core::app::Feed;
use inkberry_core::change::{Change, Edit, Refusal};
use inkberry_core::data::Place;
use inkberry_core::input::Entry;
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::{Fingerprint, Screen, Settings};
use serde_json::{Value, json};
use tokio::runtime::Builder;

use common::{
    Answer, Call, EDIT, FAMILY, WORK, World, encoded, expect_error, json, lose_panel, sent,
    with_calendars, with_inputs,
};

/// With everything that a page can set.
const HOUSE: &str = r#"
id = "house"
api = 1
name = "House"
about = "How warm it is."
another = "Another house"
looks = ["board", "colour"]
update = "1h"
uses = ["weather", "calendars"]
views = ["rooms", "garden"]
sites = ["api.example.com"]

[[settings]]
key = "maker"
label = "t:maker"
type = "choice"
options = ["near", "far"]
default = "near"

[[settings]]
key = "address"
label = "Address of the device"
type = "address"
needs = { maker = ["near"] }

[[settings]]
key = "token"
label = "Token"
type = "secret"
help = { cost = "Free", link = "https://far.example/keys", steps = ["Sign in"] }

[[settings]]
key = "spare"
label = "Spare"
type = "secret"
optional = true

[[settings]]
key = "room"
label = "Name of the room, such as Kitchen"
type = "text"
default = "Hall"

[[settings]]
key = "since"
type = "date"
default = ""

[[settings]]
key = "night"
type = "bool"
default = true

[[settings]]
key = "shown"
type = "calendar"
default = ""

[[settings]]
key = "tint"
type = "choice"
options = ["red", "blue"]
default = "red"
needs = "color"

[[sources]]
name = "house"
load = "load.js"
every = "1h"
"#;
const HOUSE_EN: &str = r#"{ "maker": "Maker", "views": { "rooms": "Rooms", "garden": "Garden" } }"#;
/// Of a form. None takes it out, as with a box that is not ticked.
type Field<'a> = (&'a str, Option<&'a str>);

const KEY: &str = "k3y&<of>mine";

fn rename(key: &str) -> String {
    HOUSE_EN.replacen("\"maker\": \"Maker\"", key, 1)
}

/// House, Weather, Calendar, Today, and the program's own Note and Tasks. Changes are made as the loop makes them.
fn world() -> World {
    let world = with_calendars();
    {
        let state = &mut *world.state.lock().unwrap();
        let mut house = (*state.plugins["card"]).clone();
        house.manifest = Arc::new(Manifest::parse(HOUSE).unwrap());
        let texts = rename(r#""maker": { "near": "Close by", "far": "Far away" }"#);
        house.texts = vec![("en".to_owned(), texts)];
        let own = ["note", "tasks"].map(|id| open_beside(Path::new(""), id).unwrap());
        for plugin in [house].into_iter().chain(own) {
            let id = plugin.manifest.id.clone();
            let manifest = plugin.manifest.clone();
            state.setup.plugins.insert(id.clone(), manifest);
            Arc::make_mut(&mut state.plugins).insert(id.clone(), Arc::new(plugin));
            let screen = Screen {
                id: id.clone(),
                plugin: id,
                ..Screen::default()
            };
            state.setup.settings.screens.push(screen);
        }
    }
    draws(&world, Some(false)); // what does not draw can be done without end
    *world.entered.lock().unwrap() = Ok(false);
    world
}

fn draws(world: &World, draws: Option<bool>) {
    let screen = None;
    *world.saved.lock().unwrap() = Ok(Saved { screen, draws });
}

fn settings(world: &World) -> Settings {
    world.state.lock().unwrap().setup.settings.clone()
}

fn screen(world: &World, id: &str) -> Screen {
    let screens = settings(world).screens.into_iter();
    screens.into_iter().find(|its| its.id == id).unwrap()
}

fn states(world: &World) -> Value {
    json!(world.state.lock().unwrap().states)
}

fn post(world: &World, address: &str, body: &Value) -> Answer {
    world.post(address, &body.to_string())
}

/// Sends it and expects that it is done.
fn done(world: &World, address: &str, body: &Value) -> Value {
    let answer = post(world, address, body);
    assert!(answer.status.is_success(), "{body}: {}", answer.text());
    json(&answer)
}

fn setup(world: &World) -> Value {
    let answer = world.get("/api/setup");
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    json(&answer)
}

fn in_setup(world: &World, id: &str) -> Value {
    let setup = setup(world);
    let mut plugins = setup["plugins"].as_array().unwrap().iter();
    plugins.find(|its| its["id"] == id).unwrap().clone()
}

/// Opens the page, changes these fields of its form and sends it, as a person does.
fn by_hand(world: &World, page: &str, form: &str, changes: &[Field]) {
    let html = world.get(page).text();
    let mut fields = sent(&html, form);
    // The pattern for new lines is not sent.
    fields.retain(|(name, value)| value != "ID" && !name.ends_with(".ID"));
    fields.retain(|(name, _)| changes.iter().all(|(change, _)| name != change));
    let changes = changes.iter();
    let changes =
        changes.filter_map(|(name, value)| Some((name.to_string(), (*value)?.to_owned())));
    fields.extend(changes);
    let answer = world.post("/change", &encoded(&fields));
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
}

fn lisbon() -> Found {
    Found {
        place: Place {
            name: "Lisbon".to_owned(),
            latitude: 38.72,
            longitude: -9.13,
            time_zone: "Europe/Lisbon".to_owned(),
        },
        region: Some("PT".to_owned()),
        detail: "Portugal".to_owned(),
    }
}

/// Whatever a person does on the page of a plugin, a program does in the same way.
#[test]
fn a_program_changes_the_same_as_the_page() {
    let found = lisbon();
    let town = json!([found.place, found.region]).to_string();
    let place = json!(found.place);
    let week = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let hours = |from, to, days: &[&'static str]| {
        let mut fields = vec![
            ("when", Some("chosen")),
            ("from", Some(from)),
            ("to", Some(to)),
        ];
        fields.push(("day", None));
        fields.extend(days.iter().map(|day| ("day", Some(*day))));
        fields
    };
    let cases: Vec<(Vec<Field>, Value)> = vec![
        (
            hours("06:00", "10:00", &["sat", "sun"]),
            json!({ "hours": { "from": "06:00", "to": "10:00", "days": ["sat", "sun"] } }),
        ),
        (
            hours("06:00", "10:00", &week),
            json!({ "hours": { "from": "06:00", "to": "10:00", "days": week } }),
        ),
        (vec![("when", Some("always"))], json!({ "hours": null })),
        (vec![("when", Some("off"))], json!({ "out": true })),
        (vec![("when", Some("always"))], json!({ "out": false })),
        (vec![("name", Some("Attic"))], json!({ "name": "Attic" })),
        (vec![("name", Some(""))], json!({ "name": null })),
        (vec![("theme", Some("colour"))], json!({ "look": "colour" })),
        (vec![("view", Some("garden"))], json!({ "view": "garden" })),
        (
            vec![("place", Some("own")), ("town", Some(&town))],
            json!({ "place": place }),
        ),
        (vec![("place", Some("panel"))], json!({ "place": null })),
        (
            vec![("units", Some("imperial"))],
            json!({ "units": "imperial" }),
        ),
        (vec![("units", Some("home"))], json!({ "units": null })),
        (
            vec![
                ("settings.maker", Some("far")),
                ("settings.room", Some("Kitchen")),
                ("settings.since", Some("2027-06-19")),
                ("settings.night", None),
                ("settings.tint", Some("blue")),
                ("settings.shown", None),
                ("settings.shown", Some("")),
                ("settings.shown", Some("Work")),
            ],
            json!({ "settings": {
                "maker": "far", "room": "Kitchen", "since": "2027-06-19", "night": false,
                "tint": "blue", "shown": ["Work"]
            } }),
        ),
        // All of them means also those that come later.
        (
            vec![
                ("settings.night", Some("on")),
                ("settings.shown", Some("")),
                ("settings.shown", Some("Family")),
                ("settings.shown", Some("Work")),
            ],
            json!({ "settings": { "night": true, "shown": ["Work", "Family"] } }),
        ),
        (
            vec![
                ("settings.address", Some("192.168.1.20:8006")),
                ("secret.token", Some(KEY)),
                ("secret.spare", Some("second")),
            ],
            json!({
                "settings": { "address": "192.168.1.20:8006" },
                "secrets": { "token": KEY, "spare": "second" }
            }),
        ),
        (
            vec![("forget.spare", Some("on"))],
            json!({ "secrets": { "spare": null } }),
        ),
        (
            vec![("settings.address", Some("https://192.168.1.21"))],
            json!({ "settings": { "address": "https://192.168.1.21" } }),
        ),
    ];
    // One after the other, and for a clock with 12 hours in another language.
    for (lang, twelve_hours) in [("en", false), ("ru", true)] {
        let (page, program) = (world(), world());
        for world in [&page, &program] {
            let settings = &mut world.state.lock().unwrap().setup.settings;
            (settings.lang, settings.twelve_hours) = (Some(lang.to_owned()), twelve_hours);
        }
        for (fields, body) in &cases {
            by_hand(&page, "/plugins/house", EDIT, fields);
            let said = done(&program, "/api/plugins/house", body);
            assert_eq!(said["id"], "house");
            assert_eq!(settings(&program), settings(&page), "{body}");
        }

        // All at once, for a new one.
        for _ in 0..2 {
            by_hand(
                &page,
                "/plugins/add/house",
                EDIT,
                &[
                    ("view", Some("garden")),
                    ("settings.room", Some("Cellar")),
                    ("secret.token", Some(KEY)),
                ],
            );
            let body = json!({
                "plugin": "house", "view": "garden", "settings": { "room": "Cellar" },
                "secrets": { "token": KEY }
            });
            done(&program, "/api/plugins", &body);
            assert_eq!(settings(&program), settings(&page));
        }
        let ids: Vec<_> = settings(&program)
            .screens
            .into_iter()
            .map(|its| its.id)
            .collect();
        assert_eq!(ids[6..], ["house-2", "house-3"]);

        by_hand(&page, "/plugins/house-2", "id=\"ask\"", &[]);
        let said = done(&program, "/api/plugins/house-2/delete", &json!({}));
        assert_eq!(said, json!({ "result": "saved", "id": "house-2" }));
        assert_eq!(settings(&program), settings(&page));
    }
}

#[test]
fn a_program_changes_the_schedule_like_the_page() {
    let (page, program) = (world(), world());
    for (order, fields, body) in [
        (
            vec!["today", "house", "weather", "calendar", "note", "tasks"],
            [
                ("turns", "1"),
                ("change_every_minutes", "30"),
                ("by_hand_minutes", "60"),
            ],
            json!({
                "order": ["today", "house"], "change_every_minutes": 30, "by_hand_minutes": 60
            }),
        ),
        (
            vec!["today", "house", "weather", "calendar", "note", "tasks"],
            [
                ("turns", "0"),
                ("change_every_minutes", "30"),
                ("by_hand_minutes", "60"),
            ],
            json!({ "change_every_minutes": 0 }),
        ),
    ] {
        let mut changes: Vec<_> = order.iter().map(|id| ("order", Some(*id))).collect();
        changes.extend(fields.map(|(name, value)| (name, Some(value))));
        by_hand(&page, "/schedule", EDIT, &changes);
        let said = done(&program, "/api/schedule", &body);
        assert_eq!(said, json!({ "result": "saved" }));
        assert_eq!(settings(&program), settings(&page), "{body}");
    }

    // The buttons beside each plugin.
    for (button, body) in [
        ("rest", json!({ "rest": true })),
        ("wake", json!({ "rest": false })),
    ] {
        by_hand(&page, "/schedule", "id=\"now\"", &[(button, Some("today"))]);
        done(&program, "/api/plugins/today", &body);
        assert_eq!(settings(&program), settings(&page), "{body}");
        let rests = button == "rest";
        assert_eq!(in_setup(&program, "today")["rest"], rests);
        assert_eq!(screen(&program, "today").rests_on.is_some(), rests);
    }

    for (body, field, reason) in [
        (json!({ "order": ["nobody"] }), "order", "unknown"),
        (json!({ "order": ["today", "today"] }), "order", "unknown"),
        (
            json!({ "change_every_minutes": 1 }),
            "change_every_minutes",
            "out_of_range",
        ),
        (
            json!({ "by_hand_minutes": 2000 }),
            "by_hand_minutes",
            "out_of_range",
        ),
    ] {
        expect_wrong(&post(&program, "/api/schedule", &body), field, reason);
    }
}

fn expect_wrong(answer: &Answer, field: &str, reason: &str) -> String {
    let body = json(answer);
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"], "wrong");
    assert_eq!(
        (&body["field"], &body["reason"]),
        (&json!(field), &json!(reason)),
        "{body}"
    );
    let text = body["text"].as_str().unwrap();
    assert!(text.contains(field) && text.contains(' '), "{text}");
    text.to_owned()
}

#[test]
fn what_is_not_named_stays() {
    let world = world();
    let change = |body: Value| {
        done(&world, "/api/plugins/house", &body);
        in_setup(&world, "house")
    };
    let all_week = json!(["mon", "tue", "wed", "thu", "fri", "sat", "sun"]);
    let its = change(json!({ "hours": { "days": ["sat", "sun"] } }));
    let weekend = json!({ "from": "00:00", "to": "00:00", "days": ["sat", "sun"] });
    assert_eq!(its["hours"], weekend, "the whole day");
    change(json!({ "hours": { "from": "9", "to": "24:00" } }));
    let its = change(json!({ "out": true }));
    let hours = json!({ "from": "09:00", "to": "00:00", "days": ["sat", "sun"] });
    assert_eq!((&its["hours"], &its["out"]), (&hours, &json!(true)));

    // New hours do not put it back by themselves.
    let its = change(json!({ "hours": { "days": all_week } }));
    assert_eq!(
        (&its["hours"]["days"], &its["out"]),
        (&all_week, &json!(true))
    );
    let its = change(json!({ "rest": true, "name": "Attic" }));
    assert_eq!((&its["out"], &its["rest"]), (&json!(true), &json!(true)));
    let its = change(json!({ "out": false }));
    assert_eq!(its["hours"]["from"], "09:00");
    assert_eq!(
        (&its["rest"], &its["name"]),
        (&json!(true), &json!("Attic"))
    );
    // What it says can come back as it is.
    let same = change(
        json!({ "hours": its["hours"], "look": its["look"], "view": its["view"],
        "place": its["place"], "units": its["units"], "name": its["name"] }),
    );
    assert_eq!(same, its);

    let before = settings(&world);
    world.calls();
    assert_eq!(change(json!({})), its);
    assert_eq!(world.calls(), [], "nothing is asked for");
    assert_eq!(settings(&world), before);
}

#[test]
fn a_change_says_what_comes_of_it() {
    let world = world();
    let change = || post(&world, "/api/plugins/house", &json!({ "name": "Attic" }));
    draws(&world, Some(true));
    assert_eq!(
        json(&change()),
        json!({ "result": "drawing", "seconds": 19, "id": "house" })
    );
    draws(&world, None);
    let answer = change();
    assert_eq!(answer.status, StatusCode::ACCEPTED);
    assert_eq!(json(&answer), json!({ "result": "pending", "id": "house" }));
    draws(&world, Some(false));
    // What draws nothing uses up nothing.
    for _ in 0..10 {
        assert_eq!(json(&change()), json!({ "result": "saved", "id": "house" }));
    }

    *world.saved.lock().unwrap() = Err(Refusal::NotSaved("the disk is full".to_owned()));
    for _ in 0..10 {
        expect_error(&change(), 500, "not_saved");
    }
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    expect_error(&change(), 409, "changed");

    // The panel is not drawn all the time.
    draws(&world, Some(true));
    for _ in 0..3 {
        assert_eq!(json(&change())["result"], "drawing");
    }
    world.calls();
    for (address, body) in [
        ("/api/plugins/house", json!({ "name": "Attic" })),
        ("/api/plugins/house/delete", json!({})),
        ("/api/plugins", json!({ "plugin": "weather" })),
        ("/api/schedule", json!({ "by_hand_minutes": 5 })),
        ("/api/note", json!({ "text": "Back at six" })),
        ("/api/tasks", json!({ "add": ["Milk"] })),
    ] {
        let answer = post(&world, address, &body);
        expect_error(&answer, 429, "too_soon");
        assert_eq!(json(&answer)["retry_after"], 180, "{address}");
    }
    assert_eq!(world.calls(), [], "nothing is done");

    // Without its panel the settings still change.
    lose_panel(&world, Kind::NotFound);
    world.now.lock().unwrap().steady += Duration::from_secs(1000);
    assert_eq!(json(&change())["result"], "saved");
}

/// One calendar, as a text. All of them are the empty list, as on the page.
#[test]
fn a_calendar_can_be_a_text() {
    let world = world();
    for (sent, kept) in [
        (json!("Work"), json!(["Work"])),
        (json!(""), json!([])),
        (json!(["Family", "Work"]), json!([])),
    ] {
        let body = json!({ "settings": { "shown": sent } });
        done(&world, "/api/plugins/house", &body);
        assert_eq!(screen(&world, "house").settings["shown"], kept, "{sent}");
    }
    let only_family = |settings: &mut Settings| settings.calendars.truncate(1);
    only_family(&mut world.state.lock().unwrap().setup.settings);
    let body = json!({ "settings": { "shown": "Family" } });
    done(&world, "/api/plugins/house", &body);
    assert_eq!(screen(&world, "house").settings["shown"], json!([]));
}

/// Otherwise an assistant would say that all is well, and the plugin would stay empty.
#[test]
fn a_key_that_goes_with_its_address_is_named() {
    let world = world();
    let change = |body: Value| done(&world, "/api/plugins/house", &body);
    let secrets = || -> Vec<String> { screen(&world, "house").secrets.into_keys().collect() };
    let said = change(json!({
        "settings": { "address": "a.example" }, "secrets": { "token": KEY, "spare": "x" }
    }));
    assert_eq!(said.get("forgotten"), None);
    let said = change(json!({ "settings": { "address": "a.example/other" } }));
    assert_eq!(said.get("forgotten"), None, "it is the same site");
    assert_eq!(secrets(), ["spare", "token"]);

    let body = json!({ "settings": { "address": "b.example" }, "secrets": { "token": KEY } });
    assert_eq!(change(body)["forgotten"], json!(["spare"]));
    assert_eq!(secrets(), ["token"]);
    let body = json!({ "settings": { "address": "c.example" }, "secrets": { "token": null } });
    assert_eq!(change(body).get("forgotten"), None, "that was the wish");
}

#[test]
fn what_cannot_be_is_refused() {
    let world = world();
    let before = settings(&world);
    for (body, field, reason) in [
        (
            json!({ "settings": { "nothing": "x" } }),
            "settings.nothing",
            "unknown",
        ),
        (
            json!({ "settings": { "token": "x" } }),
            "settings.token",
            "unknown",
        ),
        (
            json!({ "settings": { "night": "on" } }),
            "settings.night",
            "unknown",
        ),
        (
            json!({ "settings": { "room": null } }),
            "settings.room",
            "unknown",
        ),
        (
            json!({ "settings": { "maker": "other" } }),
            "settings.maker",
            "unknown",
        ),
        (
            json!({ "settings": { "since": "19 June" } }),
            "settings.since",
            "unknown",
        ),
        (
            json!({ "settings": { "shown": ["Wrok"] } }),
            "settings.shown",
            "unknown",
        ),
        (
            json!({ "settings": { "shown": "Wrok" } }),
            "settings.shown",
            "unknown",
        ),
        (
            json!({ "settings": { "address": "two words" } }),
            "settings.address",
            "no_address",
        ),
        (
            json!({ "settings": { "room": "x".repeat(1001) } }),
            "settings.room",
            "too_long",
        ),
        (
            json!({ "secrets": { "nothing": "x" } }),
            "secret.nothing",
            "unknown",
        ),
        (
            json!({ "secrets": { "token": " " } }),
            "secret.token",
            "no_secret",
        ),
        (
            json!({ "secrets": { "token": "k3y\nk3y" } }),
            "secret.token",
            "no_secret",
        ),
        (json!({ "look": "calendar" }), "theme", "unknown"),
        (json!({ "view": "roof" }), "view", "unknown"),
        (json!({ "name": "x".repeat(41) }), "name", "too_long"),
        (json!({ "hours": { "from": "six" } }), "from", "no_time"),
        (json!({ "hours": { "days": [] } }), "days", "no_day"),
        (json!({ "plugin": "weather" }), "plugin", "unknown"),
        (
            json!({ "trust": { "site": "192.168.1.20:8006", "fingerprint": "AB" } }),
            "fingerprint",
            "unknown",
        ),
    ] {
        // Nothing of it is saved, also not what would have been right.
        let mut all = body.clone();
        all["rest"] = true.into();
        let answer = post(&world, "/api/plugins/house", &all);
        expect_wrong(&answer, field, reason);
        assert!(!answer.text().contains("k3y"));
    }
    let note = json!({ "units": "metric" });
    expect_wrong(
        &post(&world, "/api/plugins/note", &note),
        "units",
        "unknown",
    );
    let note = json!({ "place": lisbon().place });
    expect_wrong(
        &post(&world, "/api/plugins/note", &note),
        "place",
        "unknown",
    );

    for body in [
        "",
        r#"{"hours": "always"}"#,
        r#"{"hours": {"days": ["Monday"]}}"#,
        r#"{"units": "k3y"}"#,
        r#"{"colour": "red"}"#,
        r#"{"settings": {"token": "x"}, "secrets": "k3y, expected k3y"}"#,
        r#"{"secrets": {"token": 1234567}}"#,
        r#"{"place": 5}"#,
    ] {
        let answer = world.post("/api/plugins/house", body);
        let text = expect_error(&answer, 400, "bad_request");
        // What was sent can be a key in the wrong place.
        assert!(!text.contains("k3y") && !text.contains("1234567"), "{text}");
    }
    let unknown = json!({ "plugin": "nobody" });
    let answer = post(&world, "/api/plugins", &unknown);
    let text = expect_error(&answer, 404, "no_such_plugin");
    assert!(text.contains("POST /api/install "), "{text}");
    expect_error(
        &post(&world, "/api/plugins", &json!({})),
        400,
        "bad_request",
    );
    for address in ["/api/plugins/nobody", "/api/plugins/nobody/delete"] {
        let answer = post(&world, address, &json!({ "name": "x" }));
        expect_error(&answer, 404, "no_such_plugin");
    }
    assert_eq!(settings(&world), before);

    world.now.lock().unwrap().wall = None;
    let answer = post(&world, "/api/plugins/house", &json!({ "rest": true }));
    expect_error(&answer, 503, "no_clock");
}

#[test]
fn a_program_finds_a_place() {
    let world = world();
    let change = |place: &str| post(&world, "/api/plugins/weather", &json!({ "place": place }));
    let other = Found {
        detail: "North Dakota, United States".to_owned(),
        ..lisbon()
    };
    expect_wrong(&change("Nowhere"), "place", "unknown");
    *world.places.lock().unwrap() = Ok(vec![lisbon(), other]);
    world.calls();
    let answer = change("Lisbon");
    expect_error(&answer, 409, "several");
    let places = json(&answer)["places"].clone();
    assert_eq!(places[1]["detail"], "North Dakota, United States");
    assert_eq!(
        world.calls(),
        [Call::Find("Lisbon".to_owned(), "en".to_owned())]
    );
    // One of them can be sent as it is.
    let body = json!({ "place": places[0]["place"] });
    done(&world, "/api/plugins/weather", &body);
    assert_eq!(screen(&world, "weather").place, Some(lisbon().place));

    done(&world, "/api/plugins/weather", &json!({ "place": null }));
    *world.places.lock().unwrap() = Ok(vec![lisbon()]);
    let said = done(
        &world,
        "/api/plugins",
        &json!({ "plugin": "weather", "place": "Lisbon" }),
    );
    let its = screen(&world, said["id"].as_str().unwrap());
    assert_eq!(its.place, Some(lisbon().place));
    assert_eq!(
        its.name.as_deref(),
        Some("Weather, Lisbon"),
        "as on the page"
    );

    *world.places.lock().unwrap() = Err("no network".to_owned());
    expect_error(&change("Lisbon"), 409, "failed");
}

/// The certificate that a device at home has made itself.
#[test]
fn a_program_trusts_a_device() {
    let world = world();
    let address = json!({ "settings": { "address": "https://192.168.1.20:8006" } });
    done(&world, "/api/plugins/house", &address);
    assert_eq!(in_setup(&world, "house").get("certificate"), None);
    let fingerprint = Fingerprint([0xab; 32]);
    let stranger = Stranger {
        site: Site::of("https://192.168.1.20:8006").unwrap(),
        fingerprint,
    };
    world.state.lock().unwrap().problems = vec![Problem {
        topic: Topic::Data(Feed::Source {
            screen: "house".to_owned(),
            name: "house".to_owned(),
        }),
        cause: Cause {
            stranger: Some(stranger),
            ..Cause::new(Kind::Stranger, "nobody has agreed")
        },
        since: None,
        kept: None,
    }];
    let shown = in_setup(&world, "house")["certificate"].clone();
    let expected = json!({
        "site": "192.168.1.20:8006", "fingerprint": fingerprint.to_string()
    });
    assert_eq!(shown, expected);
    let other = json!({ "trust": {
        "site": "192.168.1.20:8006", "fingerprint": Fingerprint([1; 32]).to_string()
    } });
    let answer = post(&world, "/api/plugins/house", &other);
    expect_wrong(&answer, "fingerprint", "other_certificate");
    // Together with other changes, which do not get in the way of each other.
    world.calls();
    let body = json!({ "trust": shown, "name": "Attic", "rest": true });
    done(&world, "/api/plugins/house", &body);
    assert_eq!(world.calls().len(), 3);
    let its = screen(&world, "house");
    assert_eq!(
        (its.name.as_deref(), its.rests_on.is_some()),
        (Some("Attic"), true)
    );
    let trusted = [("192.168.1.20:8006".to_owned(), fingerprint)];
    assert_eq!(screen(&world, "house").trusted, trusted.into());
    assert_eq!(in_setup(&world, "house").get("certificate"), None);
}

#[test]
fn the_setup_says_what_can_be_set() {
    let world = world();
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    let found = in_setup(&world, "house");
    let choice = |id: &str, label: &str| json!({ "id": id, "label": label });
    let expected = json!({
        "id": "house", "plugin": "house", "title": "House", "name": null,
        "hours": null, "out": false, "rest": false,
        "look": "board", "looks": [choice("board", "Departure board"), choice("colour", "Colour fields")],
        "view": "rooms", "views": [choice("rooms", "Rooms"), choice("garden", "Garden")],
        "place": null, "units": null,
        "settings": [
            {
                "key": "maker", "type": "choice", "label": "maker", "value": "near",
                "options": [choice("near", "Close by"), choice("far", "Far away")]
            },
            {
                "key": "address", "type": "address", "label": "Address of the device", "value": "",
                "optional": false, "needs": { "key": "maker", "values": ["near"] }
            },
            {
                "key": "token", "type": "secret", "label": "Token", "is_set": false,
                "optional": false,
                "help": { "cost": "Free", "link": "https://far.example/keys", "steps": ["Sign in"] }
            },
            {
                "key": "spare", "type": "secret", "label": "Spare", "is_set": false,
                "optional": true
            },
            {
                "key": "room", "type": "text", "label": "Name of the room, such as Kitchen",
                "value": "Hall"
            },
            { "key": "since", "type": "date", "label": "since", "value": "" },
            { "key": "night", "type": "bool", "label": "night", "value": true },
            {
                "key": "shown", "type": "calendar", "label": "shown", "value": [],
                "options": [choice("Family", "Family"), choice("Work", "Work")]
            },
            {
                "key": "tint", "type": "choice", "label": "tint", "value": "red",
                "options": [choice("red", "red"), choice("blue", "blue")]
            }
        ]
    });
    assert_eq!(found, expected, "{found:#}");

    // A plugin without a choice has none, and one whose folder is gone can still be taken out.
    let note = in_setup(&world, "note");
    for key in ["views", "view", "place", "units"] {
        assert_eq!(note.get(key), None, "{key}");
    }
    {
        let state = &mut *world.state.lock().unwrap();
        state.setup.plugins.remove("today");
        Arc::make_mut(&mut state.plugins).remove("today");
    }
    assert_eq!(in_setup(&world, "today")["settings"], json!([]));
    let answer = post(&world, "/api/plugins/today", &json!({ "name": "x" }));
    expect_error(&answer, 404, "no_such_plugin");
    done(&world, "/api/plugins/today/delete", &json!({}));

    let found = setup(&world);
    let expected = json!({
        "order": ["weather", "calendar", "house", "note", "tasks"],
        "change_every_minutes": 0, "by_hand_minutes": 10
    });
    assert_eq!(found["schedule"], expected);
    let mut panel = found["panel"].clone();
    let langs = panel["languages"].take();
    assert!(
        langs
            .as_array()
            .unwrap()
            .contains(&json!({ "id": "de", "label": "Deutsch" }))
    );
    let expected = json!({
        "language": "ru", "languages": null, "units": "metric", "clock": "24",
        "place": {
            "name": "Berlin", "latitude": 52.52, "longitude": 13.41, "time_zone": "Europe/Berlin"
        },
        "rotation": 0, "fast": true, "light": true,
        "margins": { "top": 0, "right": 0, "bottom": 0, "left": 0 },
        "buttons": { "B": "offer", "C": "offer", "D": "offer" }, "labels": true
    });
    assert_eq!(panel, expected, "{panel:#}");
    // What a small panel cannot do is not there.
    {
        let panel = &mut world.state.lock().unwrap().setup.panel;
        (panel.fast, panel.light, panel.most_margin) = (None, false, 0);
        panel.buttons.clear();
    }
    let panel = setup(&world)["panel"].clone();
    for key in ["fast", "light", "margins", "buttons", "labels"] {
        assert_eq!(panel.get(key), None, "{key}");
    }
}

/// An assistant hands on what it reads to whoever makes it.
#[test]
fn no_answer_has_a_key_or_a_link() {
    let world = world();
    let body = json!({ "secrets": { "token": KEY }, "settings": { "address": "a.example" } });
    let change = post(&world, "/api/plugins/house", &body);
    assert!(change.status.is_success());
    let setup = world.get("/api/setup");
    let settings = &in_setup(&world, "house")["settings"];
    assert_eq!(settings[2]["is_set"], true);
    assert_eq!(settings[1]["value"], "https://a.example", "as on the page");
    for answer in [change, setup, world.get("/api/status")] {
        let text = answer.text();
        let links = [FAMILY, WORK, "private-family", "secret-work"];
        for secret in links.into_iter().chain(["k3y", &world.token]) {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
}

#[test]
fn a_new_note_replaces_the_old_one() {
    let world = world();
    let write = |body: Value| done(&world, "/api/note", &body);
    *world.entered.lock().unwrap() = Ok(true);
    let said = write(json!({ "text": "Back at six" }));
    let sent = json!({ "result": "drawing", "seconds": 19, "id": "note", "minutes": 60 });
    assert_eq!(said, sent);
    let said = write(json!({ "text": "Back at\nseven", "id": "note" }));
    assert_eq!(said["replaced"], "Back at six");
    assert_eq!(states(&world)["note"]["message"]["text"], "Back at\nseven");

    // The panel can show the same all the same, and that uses up nothing.
    for (draws, result) in [(Some(false), "saved"), (None, "pending")] {
        *world.draws.lock().unwrap() = draws;
        for _ in 0..if draws.is_some() { 10 } else { 1 } {
            assert_eq!(write(json!({ "text": "Back at\nseven" }))["result"], result);
        }
    }

    *world.entered.lock().unwrap() = Ok(false);
    let said = write(json!({ "text": null }));
    let cleared = json!({ "result": "saved", "id": "note", "replaced": "Back at\nseven" });
    assert_eq!(said, cleared);
    assert_eq!(states(&world)["note"], json!({}));
    assert_eq!(
        write(json!({ "text": null })),
        json!({ "result": "saved", "id": "note" })
    );

    // One that waits for its turn has no hour of its own.
    done(
        &world,
        "/api/plugins/note",
        &json!({ "settings": { "at_once": false } }),
    );
    let said = write(json!({ "text": "Later" }));
    assert_eq!(said, json!({ "result": "saved", "id": "note" }));

    for (text, reason) in [("  ", "no_letters"), (&*"x".repeat(161), "too_long")] {
        let answer = post(&world, "/api/note", &json!({ "text": text }));
        expect_wrong(&answer, "input.text", reason);
    }
    for body in [json!({}), json!({ "text": 5 })] {
        expect_error(&post(&world, "/api/note", &body), 400, "bad_request");
    }
    *world.entered.lock().unwrap() = Err(Refusal::NoClock);
    let answer = post(&world, "/api/note", &json!({ "text": "x" }));
    expect_error(&answer, 503, "no_clock");
}

#[test]
fn a_note_needs_one_plugin() {
    let world = with_inputs("changes-note");
    world.is_real.store(true, Ordering::SeqCst);
    for id in ["weather", "tasks", "nobody"] {
        let body = json!({ "text": "x", "id": id });
        expect_error(&post(&world, "/api/note", &body), 404, "no_such_plugin");
    }
    let screens = world.state.lock().unwrap().setup.settings.screens.clone();
    world.state.lock().unwrap().setup.settings.screens.clear();
    for (address, body, plugin) in [
        ("/api/note", json!({ "text": "x" }), "note"),
        ("/api/tasks", json!({ "add": ["x"] }), "tasks"),
    ] {
        let text = expect_error(&post(&world, address, &body), 404, "no_such_plugin");
        let helps = format!("POST /api/plugins with {{\"plugin\": \"{plugin}\"}} adds one.");
        assert!(text.contains(&helps), "{text}");
    }
    world.state.lock().unwrap().setup.settings.screens = screens;
    // Any plugin into which people write can be meant.
    let second = Screen {
        id: "door".to_owned(),
        plugin: "note".to_owned(),
        ..Screen::default()
    };
    world
        .state
        .lock()
        .unwrap()
        .setup
        .settings
        .screens
        .push(second);
    let text = expect_error(
        &post(&world, "/api/note", &json!({ "text": "x" })),
        409,
        "several",
    );
    assert!(text.contains("note") && text.contains("door"), "{text}");
    assert_eq!(
        done(&world, "/api/note", &json!({ "text": "x", "id": "door" }))["id"],
        "door"
    );
    assert_eq!(states(&world)["door"]["message"]["text"], "x");

    let screens = &mut world.state.lock().unwrap().setup.settings.screens;
    screens.truncate(1);
}

/// The texts of the open tasks and of those that are done, in their order.
fn tasks(world: &World) -> (Vec<String>, Vec<String>) {
    let status = json(&world.get("/api/status"));
    let mut plugins = status["plugins"].as_array().unwrap().iter();
    let tasks = plugins.find(|its| its["id"] == "tasks").unwrap()["tasks"].clone();
    let texts = |done: bool| {
        let tasks = tasks.as_array().unwrap().iter();
        let tasks = tasks.filter(|its| its["done"] == done);
        tasks
            .map(|its| its["text"].as_str().unwrap().to_owned())
            .collect()
    };
    (texts(false), texts(true))
}

#[test]
fn a_program_keeps_the_tasks() {
    let world = world();
    let send = |body: Value| {
        let said = done(&world, "/api/tasks", &body);
        assert_eq!(said, json!({ "result": "saved", "id": "tasks" }));
        let (open, done) = tasks(&world);
        (open.join(" "), done.join(" "))
    };
    let is = |open: &str, done: &str| (open.to_owned(), done.to_owned());
    assert_eq!(
        send(json!({ "add": ["Milk", "Bread", "Tea"] })),
        is("Milk Bread Tea", "")
    );
    let ids: Vec<u64> = {
        let tasks = states(&world)["tasks"]["tasks"].clone();
        tasks
            .as_array()
            .unwrap()
            .iter()
            .map(|its| its["id"].as_u64().unwrap())
            .collect()
    };
    let [milk, bread, tea] = ids[..] else {
        panic!("{ids:?}")
    };
    assert_eq!(send(json!({ "done": [milk, tea] })).0, "Bread");
    assert_eq!(send(json!({ "open": [milk] })), is("Bread Milk", "Tea"));
    let change = json!({ "change": { milk.to_string(): "Oat milk" }, "add": ["Eggs"] });
    assert_eq!(send(change), is("Bread Oat milk Eggs", "Tea"));
    assert_eq!(
        send(json!({ "order": [milk] })),
        is("Oat milk Bread Eggs", "Tea")
    );
    assert_eq!(
        send(json!({ "delete": [bread, tea] })),
        is("Oat milk Eggs", "")
    );

    world.calls();
    for key in ["done", "open", "delete", "order"] {
        let answer = post(&world, "/api/tasks", &json!({ key: [milk, bread] }));
        let text = expect_error(&answer, 404, "no_such_task");
        assert!(text.contains(&bread.to_string()), "{text}");
    }
    let answer = post(&world, "/api/tasks", &json!({ "change": { "5": "x" } }));
    expect_error(&answer, 404, "no_such_task");
    assert_eq!(world.calls(), []);
    let answer = post(
        &world,
        "/api/tasks",
        &json!({ "add": ["ok", "x".repeat(81)] }),
    );
    expect_wrong(&answer, "input.new.2", "too_long");
    expect_error(
        &post(&world, "/api/tasks", &json!({ "add": "x" })),
        400,
        "bad_request",
    );
}

/// A note and a task, typed on the page or sent by a program.
#[test]
fn a_program_writes_the_same_as_the_page() {
    let (page, program) = (world(), world());
    by_hand(
        &page,
        "/plugins/note",
        EDIT,
        &[("input.text", Some("Back at six"))],
    );
    done(&program, "/api/note", &json!({ "text": "Back at six" }));
    by_hand(
        &page,
        "/plugins/tasks",
        EDIT,
        &[("input.new", Some("Milk"))],
    );
    done(&program, "/api/tasks", &json!({ "add": ["Milk"] }));
    assert_eq!(states(&program), states(&page));
}

/// A plugin that is being drawn takes in what was written only after that.
#[test]
fn what_takes_longer_is_pending() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    let mut runtime = Builder::new_current_thread();
    let runtime = runtime.enable_time().start_paused(true).build().unwrap();
    let answer = runtime.block_on(world.send("POST", "/api/note", r#"{"text": "x"}"#));
    assert_eq!(answer.status, StatusCode::ACCEPTED);
    let said = json!({ "result": "pending", "id": "note", "minutes": 60 });
    assert_eq!(json(&answer), said);
    assert!(matches!(&world.calls()[..], [Call::Enter(id, Entry::Text { .. })] if id == "note"));
}

/// Nobody may overwrite what somebody else has changed since the program has looked.
#[test]
fn a_change_goes_the_way_of_a_form() {
    let world = world();
    done(&world, "/api/plugins/house", &json!({ "name": "Attic" }));
    let calls = world.calls();
    let [Call::Change(Edit { change, seen })] = &calls[..] else {
        panic!("{calls:?}");
    };
    assert!(matches!(change, Change::Screen { name: Some(name), .. } if name == "Attic"));
    let mut before = settings(&world);
    before.screens.iter_mut().for_each(|its| its.name = None);
    assert_ne!(*seen, change.seen(&before));
}
