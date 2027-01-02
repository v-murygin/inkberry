//! What programs on a computer at home can change beside the plugins: the panel, the calendars, the
//! photos, and the board itself.

#[path = "common/site.rs"]
mod common;

use std::fs;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use inkberry::fetch::ical::Fault;
use inkberry::fetch::places::Found;
use inkberry::photos::{MOST_BYTES, Refusal as PhotoRefusal};
use inkberry::problems::Kind;
use inkberry::release::own_version;
use inkberry::system::PATIENCE;
use inkberry::web::site::Saved;
use inkberry_core::app::Page;
use inkberry_core::data::{Fit, Place};
use inkberry_core::input::Entry;
use inkberry_core::job::JobError;
use inkberry_core::settings::{Margins, Role, Settings};
use serde_json::{Value, json};
use tokio::join;
use tokio::runtime::{Builder, Runtime};
use tokio::time::sleep;

use common::{
    Answer, CLUB, Call, FAMILY, World, expect_error, json, lose_panel, setup, trial,
    with_calendars, with_inputs, with_system,
};

/// Changes are made as the loop makes them, and the panel does not draw.
fn world() -> World {
    let world = World::new(setup());
    makes(&world);
    world
}

fn makes(world: &World) {
    world.is_real.store(true, Ordering::SeqCst);
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: None,
        draws: Some(false),
    });
}

fn settings(world: &World) -> Settings {
    world.state.lock().unwrap().setup.settings.clone()
}

fn post(world: &World, address: &str, body: &Value) -> Answer {
    world.post(address, &body.to_string())
}

fn done(answer: &Answer) -> Value {
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    json(answer)
}

fn expect_wrong(answer: &Answer, field: &str, reason: &str) -> String {
    let text = expect_error(answer, 422, "wrong");
    let body = json(answer);
    let its = (&body["field"], &body["reason"]);
    assert_eq!(its, (&json!(field), &json!(reason)), "{body}");
    text
}

fn found(name: &str, region: &str) -> Found {
    Found {
        place: Place {
            name: name.to_owned(),
            latitude: 42.1,
            longitude: -72.6,
            time_zone: "America/New_York".to_owned(),
        },
        region: Some(region.to_owned()),
        detail: format!("{name}, somewhere"),
    }
}

fn panel(world: &World, body: &Value) -> Answer {
    post(world, "/api/panel", body)
}

#[test]
fn a_program_sets_the_panel() {
    let world = world();
    world.state.lock().unwrap().setup.settings.region = Some("DE".to_owned());
    let before = settings(&world);
    let said = done(&panel(
        &world,
        &json!({
            "language": "de", "clock": "12", "rotation": 90, "light": false,
            "margins": { "left": 3 }, "buttons": { "C": "refresh", "D": "screen.weather" },
            "labels": false,
        }),
    ));
    assert_eq!(said, json!({ "result": "saved" }));
    let after = settings(&world);
    assert_eq!(after.lang.as_deref(), Some("de"));
    assert!(after.twelve_hours && !after.light && !after.labels);
    assert_eq!(json!(after.rotation), 90);
    let left = Margins {
        left: 3,
        ..before.margins
    };
    assert_eq!(after.margins, left);
    assert_eq!(after.buttons["C"], Role::Refresh);
    assert_eq!(after.buttons["D"], Role::Screen("weather".to_owned()));
    // What is not named stays.
    assert_eq!(after.fast, before.fast);
    assert_eq!(after.imperial, before.imperial);
    assert_eq!(after.place, before.place);
    assert_eq!(after.screens, before.screens);

    done(&panel(&world, &json!({ "units": "imperial" })));
    let units = settings(&world);
    assert!(units.imperial && units.twelve_hours);
    assert_eq!(units.lang.as_deref(), Some("de"));
    done(&panel(&world, &json!({ "buttons": { "C": "offer" } })));
    let buttons = settings(&world).buttons;
    assert!(!buttons.contains_key("C") && buttons.contains_key("D"));

    world.calls();
    done(&panel(&world, &json!({})));
    assert_eq!(world.calls(), []);
}

/// What GET /api/setup shows can be sent as it is.
#[test]
fn a_program_sends_back_what_is_set() {
    let world = world();
    let before = settings(&world);
    let mut body = json(&world.get("/api/setup"))["panel"].take();
    body.as_object_mut().unwrap().remove("languages");
    done(&panel(&world, &body));
    let after = settings(&world);
    assert_eq!(
        Settings {
            lang: before.lang.clone(),
            ..after
        },
        before
    );
}

#[test]
fn a_program_moves_the_panel() {
    let world = world();
    world.state.lock().unwrap().setup.settings.place = None;
    *world.places.lock().unwrap() = Ok(vec![found("Springfield", "US")]);
    done(&panel(&world, &json!({ "place": "Springfield" })));
    let after = settings(&world);
    assert_eq!(after.place, Some(found("Springfield", "US").place));
    assert_eq!(after.region.as_deref(), Some("US"));
    assert!(after.imperial, "as in the setup");

    // Whoever names the units means them.
    {
        let settings = &mut world.state.lock().unwrap().setup.settings;
        (settings.place, settings.imperial) = (None, false);
    }
    let body = json!({ "place": "Springfield", "units": "metric" });
    done(&panel(&world, &body));
    assert!(!settings(&world).imperial);

    *world.places.lock().unwrap() = Ok(vec![found("Paris", "US"), found("Paris", "FR")]);
    let answer = panel(&world, &json!({ "place": "Paris" }));
    expect_error(&answer, 409, "several");
    let right = json(&answer)["places"][1]["place"].take();
    done(&panel(&world, &json!({ "place": right })));
    assert_eq!(settings(&world).region.as_deref(), Some("FR"));
    // The same place without its country keeps it.
    let place = json!(found("Paris", "FR").place);
    done(&panel(&world, &json!({ "place": place })));
    assert_eq!(settings(&world).region.as_deref(), Some("FR"));
}

#[test]
fn a_mistake_changes_nothing_of_the_panel() {
    let world = world();
    let before = settings(&world);
    for (body, field, reason) in [
        (json!({ "language": "tlh" }), "language", "unknown"),
        (json!({ "rotation": 45 }), "rotation", "unknown"),
        (
            json!({ "margins": { "top": 500 } }),
            "margins.top",
            "millimetres",
        ),
        (
            json!({ "buttons": { "A": "refresh" } }),
            "buttons.A",
            "first",
        ),
        (
            json!({ "buttons": { "X": "refresh" } }),
            "buttons.X",
            "unknown",
        ),
        (
            json!({ "buttons": { "B": "screen.nobody" } }),
            "buttons.B",
            "unknown",
        ),
        (
            json!({ "buttons": { "B": "dance" } }),
            "buttons.B",
            "unknown",
        ),
    ] {
        let mut body = body;
        body["clock"] = "12".into();
        expect_wrong(&panel(&world, &body), field, reason);
    }
    for body in [
        json!({ "clock": "13" }),
        json!({ "units": 5 }),
        json!({ "colour": "red" }),
        json!({ "margins": { "middle": 1 } }),
    ] {
        expect_error(&panel(&world, &body), 400, "bad_request");
    }
    // What this panel does not have.
    {
        let panel = &mut world.state.lock().unwrap().setup.panel;
        (panel.fast, panel.light, panel.most_margin) = (None, false, 0);
        panel.buttons.clear();
    }
    for (field, value) in [
        ("fast", json!(true)),
        ("light", json!(true)),
        ("margins", json!({ "top": 1 })),
        ("labels", json!(true)),
    ] {
        expect_wrong(&panel(&world, &json!({ field: value })), field, "unknown");
    }
    assert_eq!(settings(&world), before);
}

fn calendars(world: &World, body: &Value) -> Answer {
    post(world, "/api/calendars", body)
}

#[test]
fn a_program_connects_a_calendar() {
    let world = with_calendars();
    makes(&world);
    *world.trial.lock().unwrap() = Ok(trial(Some("Club")));
    let said = done(&calendars(&world, &json!({ "link": format!("<{CLUB}>") })));
    assert_eq!(world.calls()[0], Call::Try(CLUB.to_owned()));
    assert_eq!(
        (&said["result"], &said["name"]),
        (&json!("saved"), &json!("Club"))
    );
    let events = said["events"].as_array().unwrap();
    assert_eq!(events.len(), 5);
    assert_eq!(events[0]["title"], "Training");
    let after = settings(&world);
    assert!(after.calendar("Club").is_some());
    // As the boxes of the page are ticked at first: everywhere.
    let shown = |id: &str| {
        let its = settings(&world)
            .screens
            .into_iter()
            .find(|its| its.id == id);
        its.unwrap().settings["calendar"].clone()
    };
    assert_eq!(shown("calendar"), json!([]));
    assert_eq!(shown("today"), json!(["Family", "Club"]));

    *world.trial.lock().unwrap() = Ok(trial(None));
    let link = "https://outlook.office365.com/owa/calendar/secret-2/calendar.ics";
    let body = json!({ "link": link, "name": "Sport", "shown_by": ["today"] });
    done(&calendars(&world, &body));
    assert!(settings(&world).calendar("Sport").is_some());
    assert_eq!(shown("calendar"), json!(["Family", "Work", "Club"]));
    assert_eq!(shown("today"), json!(["Family", "Club", "Sport"]));
}

#[test]
fn a_program_hears_why_a_calendar_does_not_open() {
    let world = with_calendars();
    makes(&world);
    let wrong = |link: &str, reason: &str| {
        let answer = calendars(&world, &json!({ "link": link }));
        let text = expect_wrong(&answer, "link", reason);
        let secrets = ["secret-", "private-family", "/u/0/"];
        assert!(
            !secrets.iter().any(|its| answer.text().contains(its)),
            "{text}"
        );
        text
    };
    wrong("hello there", "no_address");
    let text = wrong(FAMILY, "connected");
    assert!(text.contains("“Family”"), "{text}");
    wrong("https://calendar.google.com/calendar/u/0/r", "google");
    assert_eq!(world.calls(), []);
    for (fault, reason) in [
        (Fault::WebPage, "page"),
        (Fault::Forbidden, "forbidden"),
        (Fault::NoAnswer, "no_answer"),
    ] {
        *world.trial.lock().unwrap() = Err(fault);
        let text = wrong(CLUB, reason);
        assert!(text.contains("club.example"), "{text}");
    }
    *world.trial.lock().unwrap() = Ok(trial(None));
    for (body, field, reason) in [
        (json!({ "link": CLUB, "name": "Work" }), "name", "taken"),
        (
            json!({ "link": CLUB, "shown_by": ["nobody"] }),
            "shown_by",
            "unknown",
        ),
    ] {
        expect_wrong(&calendars(&world, &body), field, reason);
    }
    assert_eq!(settings(&world).calendars.len(), 2);
    let answer = world.post("/api/calendars", r#"{"url": "https://secret"}"#);
    expect_error(&answer, 400, "bad_request");
}

#[test]
fn a_program_adds_photos() {
    let world = with_inputs("photos-by-programs");
    let send = |id: &str| world.post(&format!("/api/photos/{id}"), "a photo");
    let said = done(&send("photos"));
    let added = json!({ "result": "saved", "id": "photos", "name": "1767000000.png" });
    assert_eq!(said, added);
    assert_eq!(world.calls(), [Call::Upload("photos".to_owned())]);
    for id in ["weather", "nobody"] {
        expect_error(&send(id), 404, "no_such_plugin");
    }
    let large = "a".repeat(MOST_BYTES as usize + 1);
    expect_error(&world.post("/api/photos/photos", &large), 413, "too_large");
    for (refusal, status, error) in [
        (PhotoRefusal::NotAPicture, 415, "not_a_picture"),
        (PhotoRefusal::Damaged, 422, "damaged"),
        (PhotoRefusal::TooManyPixels, 413, "too_large"),
        (PhotoRefusal::TooMany, 409, "too_many"),
        (PhotoRefusal::CardFull, 507, "card_full"),
        (
            PhotoRefusal::Failed(JobError::NotStarted("no".to_owned())),
            500,
            "not_saved",
        ),
    ] {
        *world.uploaded.lock().unwrap() = Err(refusal);
        expect_error(&send("photos"), status, error);
    }
}

/// A plugin comes on the panel with its first photo. Others beside it change nothing there.
#[test]
fn only_a_first_photo_counts_as_a_change() {
    let world = with_inputs("photos-that-count");
    let send = || world.post("/api/photos/photos", "a");
    world.live.lock().unwrap().page = Some(Page::Screen("photos".to_owned()));
    for _ in 0..10 {
        assert_eq!(done(&send())["result"], "saved");
    }
    let empty = || {
        let state = &mut *world.state.lock().unwrap();
        state.photos.insert("photos".to_owned(), Vec::new());
    };
    empty();
    *world.draws.lock().unwrap() = Some(false);
    for _ in 0..10 {
        assert_eq!(done(&send())["result"], "saved");
    }
    *world.draws.lock().unwrap() = Some(true);
    for _ in 0..5 {
        let said = done(&send());
        assert_eq!(
            (&said["result"], &said["seconds"]),
            (&json!("drawing"), &json!(19))
        );
    }
    expect_error(&send(), 429, "too_soon");
    expect_error(
        &world.post("/api/photos/nobody", "a"),
        404,
        "no_such_plugin",
    );
}

const PHOTO: &str = "/api/photos/photos/1767000000.png";

/// A photo on the card, as far as its size is read.
fn put(world: &World, name: &str, width: u32, height: u32) {
    let folder = world.state.lock().unwrap().data.join("photos/photos");
    fs::create_dir_all(&folder).unwrap();
    let mut head = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    head.extend([width, height].map(u32::to_be_bytes).concat());
    fs::write(folder.join(name), head).unwrap();
}

#[test]
fn a_program_lists_the_photos() {
    let world = with_inputs("photos-listed");
    put(&world, "1767000000.png", 1200, 800);
    let hand =
        json!({ "fits": { "1767000001.png": { "hand": { "x": 0.25, "y": 1.0, "size": 1.5 } } } });
    {
        let state = &mut *world.state.lock().unwrap();
        let hand = serde_json::from_value(hand).unwrap();
        state.states.insert("photos".to_owned(), hand);
        let due = "1767000000.png".to_owned();
        state.due.insert("photos".to_owned(), due);
    }
    let said = done(&world.get("/api/photos/photos"));
    assert_eq!(
        said,
        json!({
            "id": "photos", "most": 50, "due": "1767000000.png",
            "photos": [
                { "name": "1767000001.png", "added": "2025-12-29T09:20:01Z", "width": null, "height": null,
                  "fit": "hand", "x": 0.25, "y": 1.0, "size": 1.5 },
                { "name": "1767000000.png", "added": "2025-12-29T09:20:00Z", "width": 1200, "height": 800,
                  "fit": "auto" },
            ],
        })
    );
    for id in ["weather", "nobody"] {
        let answer = world.get(&format!("/api/photos/{id}"));
        expect_error(&answer, 404, "no_such_plugin");
    }
}

#[test]
fn a_program_looks_at_a_photo() {
    let world = with_inputs("photos-looked-at");
    let drawn = |query: &str| {
        let answer = world.get(&format!("{PHOTO}{query}"));
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
        assert_eq!(answer.header(CONTENT_TYPE), "image/png");
        match world.calls().remove(0) {
            Call::With { photo, entry } => (photo, entry),
            other => panic!("{other:?}"),
        }
    };
    let name = "1767000000.png".to_owned();
    assert_eq!(drawn(""), (Some(name.clone()), None));
    let (photo, fit) = (name.clone(), Some(Fit::Whole));
    let entry = Some(Entry::Fit { photo, fit });
    assert_eq!(drawn("?fit=whole"), (Some(name), entry));
    expect_wrong(&world.get(&format!("{PHOTO}?fit=round")), "fit", "unknown");
    for path in [
        "photos/1767000009.png",
        "photos/..%2Fx",
        "nobody/1767000000.png",
    ] {
        let answer = world.get(&format!("/api/photos/{path}"));
        expect_error(&answer, 404, "no_such_photo");
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn a_program_changes_and_deletes_a_photo() {
    let world = with_inputs("photos-changed");
    world.is_real.store(true, Ordering::SeqCst);
    let send = |body: Value| post(&world, PHOTO, &body);
    let hand = |x, y, size| Some(Fit::Hand { x, y, size });
    for (body, fit) in [
        (json!({ "fit": "whole" }), Some(Fit::Whole)),
        (json!({ "fit": "fill" }), Some(Fit::Fill)),
        (json!({ "fit": "auto" }), None),
        // What is not named is in the middle, or stays.
        (json!({ "fit": "hand", "x": 0.25 }), hand(0.25, 0.5, 1.0)),
        (json!({ "fit": "hand", "size": 1.5 }), hand(0.25, 0.5, 1.5)),
    ] {
        world.calls();
        let said = done(&send(body));
        let expected = json!({
            "result": "drawing", "seconds": 19, "id": "photos", "name": "1767000000.png",
        });
        assert_eq!(said, expected);
        let photo = "1767000000.png".to_owned();
        let entry = Entry::Fit { photo, fit };
        assert_eq!(world.calls(), [Call::Enter("photos".to_owned(), entry)]);
        world.now.lock().unwrap().steady += Duration::from_secs(180);
    }
    for body in [
        json!({ "fit": "round" }),
        json!({ "fit": "hand", "x": 1.1 }),
        json!({ "fit": "hand", "size": 0 }),
    ] {
        expect_wrong(&send(body), "fit", "unknown");
    }
    for body in [
        json!({}),
        json!({ "fit": "whole", "delete": true }),
        json!({ "fit": "whole", "x": 0.5 }),
        json!({ "delete": false }),
        json!({ "delete": true, "size": 1 }),
        json!({ "turn": 90 }),
    ] {
        expect_error(&send(body), 400, "bad_request");
    }
    assert_eq!(world.calls(), []);

    *world.draws.lock().unwrap() = Some(false);
    let said = done(&send(json!({ "delete": true })));
    let expected = json!({ "result": "saved", "id": "photos", "name": "1767000000.png" });
    assert_eq!(said, expected);
    let name = "1767000000.png".to_owned();
    assert_eq!(
        world.calls(),
        [Call::RemovePhoto("photos".to_owned(), name)]
    );
    for body in [json!({ "delete": true }), json!({ "fit": "fill" })] {
        expect_error(&send(body), 404, "no_such_photo");
    }
    let photos = done(&world.get("/api/photos/photos"))["photos"].take();
    assert_eq!(photos.as_array().unwrap().len(), 1);
}

/// A program would count on a size that nobody sees.
#[test]
fn a_program_hears_the_size_that_is_drawn() {
    let world = with_inputs("photos-sized");
    put(&world, "1767000000.png", 1200, 800);
    let drawn = |size: f64| {
        let said = done(&post(
            &world,
            PHOTO,
            &json!({ "fit": "hand", "size": size }),
        ));
        world.now.lock().unwrap().steady += Duration::from_secs(180);
        said["size"].as_f64().unwrap()
    };
    let (least, most) = (drawn(0.01), drawn(100.0));
    assert!(0.01 < least && least < 1.0, "{least}");
    assert!(1.0 < most && most < 100.0, "{most}");
    assert!((drawn(1.25) - 1.25).abs() < 1e-9);
    let whole = done(&post(&world, PHOTO, &json!({ "fit": "whole" })));
    assert_eq!(whole["size"], json!(null));

    // What a phone has saved is limited in the same way.
    let far =
        json!({ "fits": { "1767000000.png": { "hand": { "x": 0.5, "y": 0.5, "size": 100.0 } } } });
    let far = serde_json::from_value(far).unwrap();
    world
        .state
        .lock()
        .unwrap()
        .states
        .insert("photos".to_owned(), far);
    let list = done(&world.get("/api/photos/photos"));
    assert_eq!(list["photos"][1]["size"], json!(most));
}

/// The next photo comes on the panel if the one that is there goes.
#[test]
fn a_photo_that_goes_has_its_turn() {
    let world = with_inputs("photos-that-go");
    let delete = || post(&world, PHOTO, &json!({ "delete": true }));
    *world.draws.lock().unwrap() = Some(false);
    for _ in 0..8 {
        assert_eq!(done(&delete())["result"], "saved");
    }
    *world.draws.lock().unwrap() = Some(true);
    for _ in 0..5 {
        assert_eq!(done(&delete())["result"], "drawing");
    }
    world.calls();
    expect_error(&delete(), 429, "too_soon");
    assert_eq!(world.calls(), []);
}

fn paused() -> Runtime {
    Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap()
}

/// What a program hears if root says this. Without a word nobody takes the wish.
fn ask(world: &World, wish: &str, word: Option<&str>) -> Answer {
    let (wishes, its_word) = with_system(world);
    let body = json!({ "do": wish }).to_string();
    paused().block_on(async {
        let root = async {
            sleep(Duration::from_secs(1)).await;
            assert!(wishes.join(wish).exists());
            match word {
                Some(word) => {
                    fs::write(&its_word, word).unwrap();
                    fs::remove_file(wishes.join(wish)).unwrap();
                }
                None => world.now.lock().unwrap().steady += PATIENCE,
            }
        };
        let (answer, ()) = join!(world.send("POST", "/api/system", &body), root);
        answer
    })
}

#[test]
fn a_program_restarts_and_updates_the_board() {
    for wish in ["restart", "off", "update"] {
        let world = world();
        let said = done(&ask(&world, wish, Some(wish)));
        let mut expected = json!({ "result": "doing" });
        if wish == "update" {
            expected["version"] = "9.0.0".into();
        }
        assert_eq!(said, expected);
        let state = done(&world.get("/api/system"));
        assert_eq!(state["doing"], wish);
        // The same again is under way, another has to wait.
        let again = post(&world, "/api/system", &json!({ "do": wish }));
        assert_eq!(done(&again), json!({ "result": "doing" }));
        let other = if wish == "off" { "restart" } else { "off" };
        let answer = post(&world, "/api/system", &json!({ "do": other }));
        expect_error(&answer, 409, "busy");
    }
}

#[test]
fn a_program_hears_why_the_board_does_not() {
    let world = world();
    let answer = ask(&world, "off", Some("early"));
    let text = expect_error(&answer, 409, "too_early");
    assert!(text.contains("five minutes"), "{text}");
    for (wish, word, part) in [
        ("restart", Some("failed-restart"), "sudo reboot"),
        ("off", None, "sudo poweroff"),
        ("update", Some("network"), "could not fetch the update"),
        ("update", Some("terminal"), "installed at a computer"),
        ("update", None, "The update did not work"),
    ] {
        let text = expect_error(&ask(&world, wish, word), 409, "failed");
        assert!(text.contains(part), "{text}");
    }
    let (_, word) = with_system(&world);
    fs::write(&word, "back").unwrap();
    let state = done(&world.get("/api/system"));
    assert_eq!(
        (&state["version"], &state["newest"], &state["doing"]),
        (
            &json!(own_version().to_string()),
            &json!("9.0.0"),
            &json!(null)
        )
    );
    let failed = state["failed"].as_str().unwrap();
    assert!(failed.contains("The one before is back"), "{failed}");
}

#[test]
fn an_update_has_the_conditions_of_the_page() {
    let world = world();
    let update = || post(&world, "/api/system", &json!({ "do": "update" }));
    // Nobody is there who could do it.
    expect_error(&update(), 409, "no_system");
    assert_eq!(done(&world.get("/api/system"))["possible"], false);
    let (wishes, _) = with_system(&world);
    assert_eq!(done(&world.get("/api/system"))["possible"], true);
    for body in [json!({}), json!({ "do": "dance" })] {
        expect_error(&post(&world, "/api/system", &body), 400, "bad_request");
    }
    world.knows_newest.store(false, Ordering::SeqCst);
    let body = json!({ "do": "update" }).to_string();
    let answer = paused().block_on(world.send("POST", "/api/system", &body));
    expect_error(&answer, 409, "no_update");
    world.knows_newest.store(true, Ordering::SeqCst);
    lose_panel(&world, Kind::NotFound);
    expect_error(&update(), 503, "no_panel");
    assert!(!wishes.join("update").exists());
}
