//! What programs on a computer at home use, such as an AI assistant.

#[path = "common/site.rs"]
mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::run::Report;
use inkberry::web::live::{Live, note};
use inkberry_core::app::{Command, Event, Feed, Notice, Page};
use inkberry_core::settings::{Hours, Screen, Secret};
use serde_json::{Value, json};

use common::{
    Answer, Call, FAMILY, WORK, World, lose_panel, picture, setup, with_calendars, with_inputs,
};

fn world() -> World {
    World::new(setup())
}

fn json(answer: &Answer) -> Value {
    assert_eq!(
        answer.header(CONTENT_TYPE),
        "application/json",
        "{}",
        answer.text()
    );
    serde_json::from_slice(&answer.body).unwrap()
}

/// Sends it without an access.
fn post(world: &World, address: &str, body: &str) -> Answer {
    world.ask("POST", address, "", body)
}

/// Its text has to say something, and may be any.
fn expect_error(answer: &Answer, status: u16, error: &str) -> String {
    let body = json(answer);
    assert_eq!(answer.status.as_u16(), status, "{body}");
    assert_eq!(body["error"], error, "{body}");
    let text = body["text"].as_str().unwrap();
    assert!(text.ends_with('.'), "{text}");
    text.to_owned()
}

/// Puts a new code on the panel, as the loop does.
fn show_code(world: &World) -> String {
    let now = world.now.lock().unwrap().steady;
    let mut auth = world.auth.lock().unwrap();
    let code = auth.code(now, true, false);
    auth.on_panel(true);
    code
}

/// Another code of the same length.
fn wrong(code: &str) -> String {
    let code: u32 = code.parse().unwrap();
    format!("{:08}", (code + 1) % 100_000_000)
}

#[test]
fn a_program_asks_for_a_code() {
    let world = world();
    let code = |new| Call::Send(Event::Command(Command::Code { new }));
    let connect = || post(&world, "/api/connect", "{}");

    let answer = connect();
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(json(&answer), json!({ "result": "asked", "seconds": 10 }));
    assert_eq!(world.calls(), [code(true)]);

    show_code(&world);
    assert_eq!(json(&connect()), json!({ "result": "shown" }));
    assert_eq!(world.calls(), [code(false)], "it stays a little longer");

    world.auth.lock().unwrap().on_panel(false);
    let answer = connect();
    let text = expect_error(&answer, 429, "too_soon");
    assert_eq!(json(&answer)["retry_after"], 60);
    assert!(text.contains("button A"), "{text}");
    assert_eq!(world.calls(), []);
    world.now.lock().unwrap().steady += Duration::from_millis(59_100);
    assert_eq!(json(&connect())["retry_after"], 1);
    world.now.lock().unwrap().steady += Duration::from_secs(1);
    assert_eq!(json(&connect())["result"], "asked");

    let mut setup = setup();
    setup.panel.buttons.clear();
    let bare = World::new(setup);
    post(&bare, "/api/connect", "");
    let text = expect_error(&post(&bare, "/api/connect", ""), 429, "too_soon");
    assert!(!text.contains("button"), "{text}");
}

#[test]
fn the_digits_give_an_access() {
    let world = world();
    for (name, expected) in [
        (json!("mac-mini"), "mac-mini (AI)"),
        (json!("mac-mini"), "mac-mini (AI) 2"),
        (json!("<i>\u{202e}"), "i (AI)"),
        (Value::Null, "Browser (AI)"),
    ] {
        let code = show_code(&world);
        // As people say it.
        let typed = format!("{} {}", &code[..4], &code[4..]);
        let body = json!({ "code": typed, "name": name }).to_string();
        let answer = post(&world, "/api/access", &body);
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
        let body = json(&answer);
        assert_eq!(body["name"], expected);
        let access = body["access"].as_str().unwrap();
        assert!(access.len() == 64 && access.bytes().all(|sign| sign.is_ascii_hexdigit()));
        let [Call::Send(Event::SignedIn), Call::Phones(phones)] = &world.calls()[..] else {
            panic!("Home closes, and the computer is saved");
        };
        assert_eq!(phones.last().unwrap(), expected);

        // It is a computer like any other, and can be removed like one.
        let ask = || world.ask("GET", "/status", &format!("inkberry={access}"), "");
        assert_eq!(ask().status, StatusCode::OK);
        let page = world.get("/settings/phones").text();
        let shown = expected.replace("Browser", "Unknown browser");
        assert!(page.contains(&shown), "{page}");
        let code = json!({ "code": code }).to_string();
        expect_error(&post(&world, "/api/access", &code), 401, "code_over");
        if name == Value::Null {
            let id = world.auth.lock().unwrap().phones().last().unwrap().id;
            world.post("/phones/remove", &format!("phone={id}"));
            assert_eq!(ask().status, StatusCode::UNAUTHORIZED);
        }
        world.calls();
    }

    // Who has an access already gets a new one in its place.
    let count = world.auth.lock().unwrap().phones().len();
    let body = json!({ "code": show_code(&world), "name": "mac-mini" }).to_string();
    let answer = world.ask(
        "POST",
        "/api/access",
        &format!("inkberry={}", world.token),
        &body,
    );
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(world.auth.lock().unwrap().phones().len(), count);
    assert_eq!(world.get("/status").status, StatusCode::UNAUTHORIZED);
}

#[test]
fn digits_cannot_be_guessed() {
    let world = world();
    let access = |code: &str| {
        let body = json!({ "code": code, "name": "mac-mini" }).to_string();
        post(&world, "/api/access", &body)
    };
    expect_error(&access("48392071"), 401, "code_over");

    let code = show_code(&world);
    // A slip uses up no try.
    for short in ["", "4839 207", "483920711", "code"].repeat(3) {
        let text = expect_error(&access(short), 401, "wrong_code");
        assert!(text.contains("8 digits"), "{text}");
    }
    for _ in 0..4 {
        let text = expect_error(&access(&wrong(&code)), 401, "wrong_code");
        assert!(!text.contains("8 digits"), "{text}");
    }
    expect_error(&access(&wrong(&code)), 401, "code_over");
    expect_error(&access(&code), 401, "code_over");
    assert_eq!(world.calls(), []);
    assert_eq!(world.auth.lock().unwrap().phones().len(), 1);
}

#[test]
fn what_cannot_be_read_is_refused() {
    let world = world();
    let code = show_code(&world);
    for body in [
        "",
        "code=1",
        "[]",
        "{}",
        r#"{"code": 48392071}"#,
        r#"{"code": "1", "nmae": "mac"}"#,
        &"1".repeat(10_000),
    ] {
        expect_error(&post(&world, "/api/access", body), 400, "bad_request");
    }
    assert_eq!(world.calls(), []);
    let body = json!({ "code": code }).to_string();
    assert_eq!(
        post(&world, "/api/access", &body).status,
        StatusCode::OK,
        "no try is used up"
    );
}

/// A page elsewhere could send a request through the browser of somebody at home.
#[test]
fn other_websites_cannot_use_it() {
    let mut world = world();
    let code = show_code(&world);
    world.origin = "http://elsewhere.example".to_owned();
    for address in ["/api/connect", "/api/access", "/api/other"] {
        let body = json!({ "code": code }).to_string();
        let answer = world.post(address, &body);
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{address}");
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn without_an_access_there_is_only_the_way_in() {
    let world = world();
    let removed = format!("inkberry={}", world.token);
    world.auth.lock().unwrap().remove(1);
    for (method, address) in [
        ("GET", "/api/status"),
        ("GET", "/api/picture"),
        ("GET", "/api/other"),
        ("POST", "/api/other"),
        ("GET", "/api/"),
    ] {
        for cookies in ["", "inkberry=0123", &removed] {
            let answer = world.ask(method, address, cookies, "{}");
            expect_error(&answer, 401, "no_access");
        }
    }
    assert_eq!(world.calls(), []);
}

/// Never with a page, which a program could take for an answer.
#[test]
fn an_unknown_address_is_refused() {
    let world = world();
    for (method, address) in [
        ("GET", "/api/"),
        ("GET", "/api/other"),
        ("POST", "/api/other/one"),
        ("GET", "/api/connect"),
        ("GET", "/api/access"),
    ] {
        let cookies = format!("inkberry={}", world.token);
        let answer = world.ask(method, address, &cookies, "");
        let text = expect_error(&answer, 404, "no_such_route");
        assert!(text.contains(&format!("{method} {address}")), "{text}");
    }
}

#[test]
fn without_its_panel_nobody_comes_in() {
    let world = world();
    let code = show_code(&world);
    lose_panel(&world, Kind::NotFound);
    expect_error(&post(&world, "/api/connect", "{}"), 503, "no_panel");
    let body = json!({ "code": code }).to_string();
    expect_error(&post(&world, "/api/access", &body), 503, "no_panel");
    assert_eq!(world.calls(), []);
}

fn status(world: &World) -> Value {
    let answer = world.get("/api/status");
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    json(&answer)
}

/// What the status says about one in the list.
fn plugin<'a>(status: &'a Value, id: &str) -> &'a Value {
    let mut all = status["plugins"].as_array().unwrap().iter();
    all.find(|its| its["id"] == id).unwrap()
}

fn show(world: &World, page: Page) {
    world.live.lock().unwrap().page = Some(page);
}

#[test]
fn the_status_says_what_there_is() {
    let world = with_inputs("api-status");
    {
        let state = &mut *world.state.lock().unwrap();
        // The texts are English, whatever the panel speaks.
        state.setup.settings.lang = Some("ru".to_owned());
        state
            .setup
            .settings
            .screens
            .retain(|its| its.plugin != "card");
        state.states = serde_json::from_value(json!({
            "note": { "message": {
                "text": "Back at six", "sent": "2026-12-29T07:00:00Z", "until": "2026-12-29T08:00:00Z"
            } },
            "tasks": { "tasks": [
                { "id": 3, "text": "Call", "done": "2026-12-29T07:00:00Z" },
                { "id": 4, "text": "Milk", "done": null },
            ] },
        }))
        .unwrap();
    }
    show(&world, Page::Screen("weather".to_owned()));
    let expected = json!({
        "api": 1,
        "version": env!("CARGO_PKG_VERSION"),
        "panel": {
            "name": "Inky Impression 7.3\"", "width": 800, "height": 480, "color": true,
            "refresh_seconds": 10
        },
        "on_panel": "weather",
        "drawing": false,
        "panel_failed": false,
        "plugins": [
            {
                "id": "weather", "plugin": "weather", "title": "Weather",
                "about": "The temperature now, when rain comes, the next days, the air and the wind.",
                "can_show": true, "schedule": "always",
                "buttons": [{ "id": "switch", "label": "Hours" }]
            },
            {
                "id": "note", "plugin": "note", "title": "Note", "about": null, "can_show": true,
                "schedule": "always", "buttons": [],
                "note": {
                    "text": "Back at six", "sent": "2026-12-29T07:00:00Z",
                    "until": "2026-12-29T08:00:00Z"
                }
            },
            {
                "id": "tasks", "plugin": "tasks", "title": "Tasks", "about": null, "can_show": true,
                "schedule": "always", "buttons": [],
                "tasks": [
                    { "id": 4, "text": "Milk", "done": false },
                    { "id": 3, "text": "Call", "done": true }
                ]
            },
            {
                "id": "photos", "plugin": "photos", "title": "Photos", "about": null,
                "can_show": true, "schedule": "always", "buttons": []
            }
        ],
        "problems": []
    });
    let found = status(&world);
    assert_eq!(found, expected, "{found:#}");
    assert_eq!(world.calls(), []);

    // The view that is there leads on to the next one.
    world.live.lock().unwrap().view = Some("hours".to_owned());
    let found = status(&world);
    assert_eq!(plugin(&found, "weather")["buttons"][0]["label"], "Air");

    world.state.lock().unwrap().states.clear();
    let found = status(&world);
    assert_eq!(plugin(&found, "note")["note"], Value::Null);
    assert_eq!(plugin(&found, "tasks")["tasks"], json!([]));
}

#[test]
fn the_status_says_what_the_panel_does() {
    let world = world();
    assert_eq!(status(&world)["on_panel"], Value::Null);
    for (page, expected) in [
        (Page::Home, "home"),
        (Page::Notice(Notice::Start), "notice"),
        (Page::Screen("one".to_owned()), "one"),
    ] {
        show(&world, page);
        assert_eq!(status(&world)["on_panel"], expected);
    }
    note(&world.live, &Report::Busy(true));
    assert_eq!(status(&world)["drawing"], true);
    note(&world.live, &Report::Busy(false));
    assert_eq!(status(&world)["drawing"], false);

    lose_panel(&world, Kind::Plain);
    let found = status(&world);
    assert_eq!(found["panel_failed"], true);
    assert_eq!(found["problems"][0]["title"], "The panel does not draw");
    assert_eq!(found["problems"][0]["plugins"], json!([]));
}

#[test]
fn the_status_says_when_a_plugin_comes() {
    let world = world();
    let schedule = || plugin(&status(&world), "one")["schedule"].clone();
    let change = |change: &dyn Fn(&mut Screen)| {
        let state = &mut *world.state.lock().unwrap();
        let mut screens = state.setup.settings.screens.iter_mut();
        change(screens.find(|its| its.id == "one").unwrap());
    };
    change(&|its| its.when = None);
    assert_eq!(schedule(), "always");
    change(&|its| its.when = Some(Hours::default()));
    assert_eq!(schedule(), "hours");
    change(&|its| its.rests_on = "2026-12-28".parse().ok());
    assert_eq!(schedule(), "hours", "that was yesterday");
    change(&|its| its.rests_on = "2026-12-29".parse().ok());
    assert_eq!(schedule(), "rest");
    change(&|its| its.out = true);
    assert_eq!(schedule(), "out");
    // It can be shown all the same.
    assert_eq!(plugin(&status(&world), "one")["can_show"], true);
}

#[test]
fn the_status_says_why_a_plugin_cannot_be_shown() {
    let world = with_calendars();
    let rests = |id: &str| {
        world.state.lock().unwrap().resting = BTreeSet::from([id.to_owned()]);
        let status = status(&world);
        let its = plugin(&status, id);
        assert_eq!(its["can_show"], false, "{its}");
        its["why"].as_str().unwrap().to_owned()
    };
    assert_eq!(rests("weather"), "It has nothing to show at the moment.");
    assert_eq!(
        plugin(&status(&world), "calendar").get("why"),
        None,
        "nothing stops it"
    );
    world.state.lock().unwrap().problems = vec![Problem {
        topic: Topic::Data(Feed::Weather(None)),
        cause: Cause::new(Kind::NoAnswer, "status 500"),
        since: None,
        kept: None,
    }];
    assert_eq!(rests("weather"), "api.open-meteo.com does not answer.");
    world.state.lock().unwrap().setup.settings.place = None;
    assert_eq!(rests("weather"), "No place chosen");
    world.state.lock().unwrap().setup.settings.calendars.clear();
    assert_eq!(rests("calendar"), "No calendar connected");

    // One whose folder is gone is still in the list.
    {
        let state = &mut *world.state.lock().unwrap();
        state.setup.plugins.remove("today");
        Arc::make_mut(&mut state.plugins).remove("today");
    }
    assert_eq!(rests("today"), "It has nothing to show at the moment.");
    assert_eq!(plugin(&status(&world), "today")["title"], "today");
}

#[test]
fn the_status_names_what_is_wrong() {
    let world = with_calendars();
    let found = status(&world);
    let problem = &found["problems"][0];
    assert_eq!(problem["title"], "The calendar “Work” does not open");
    assert_eq!(problem["plugins"], json!(["calendar"]));
    for part in ["what", "meanwhile"] {
        assert!(problem[part].as_str().unwrap().ends_with('.'), "{problem}");
    }
}

/// An assistant hands on what it reads to whoever makes it.
#[test]
fn the_status_tells_no_secret() {
    let world = with_calendars();
    {
        let state = &mut *world.state.lock().unwrap();
        let screen = &mut state.setup.settings.screens[0];
        let secret = Secret::new("sk-very-secret").unwrap();
        screen.secrets.insert("key".to_owned(), secret);
    }
    let text = world.get("/api/status").text();
    for secret in [
        "sk-very-secret",
        FAMILY,
        WORK,
        "private-family",
        "secret-work",
        &world.token,
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

/// As the display and the loop do it.
fn draw(live: &Mutex<Live>, is_own: bool, goes_well: bool) {
    note(live, &Report::Busy(true));
    begin(live, is_own);
    match goes_well {
        true => note(
            live,
            &Report::Shown {
                fast: false,
                took: Duration::ZERO,
            },
        ),
        false => note(
            live,
            &Report::Trouble {
                topic: Topic::Panel,
                cause: Some(Cause::new(Kind::Plain, "no answer")),
                kept: None,
            },
        ),
    }
    note(live, &Report::Busy(false));
}

fn begin(live: &Mutex<Live>, is_own: bool) {
    let fast = false;
    note(live, &Report::Showing { fast, is_own });
    live.lock().unwrap().show(picture());
}

#[test]
fn the_picture_is_what_hangs_there() {
    let world = world();
    let get = || world.get("/api/picture");
    expect_error(&get(), 409, "no_picture");

    note(&world.live, &Report::Busy(true));
    let answer = get();
    expect_error(&answer, 409, "busy");
    assert_eq!(json(&answer)["retry_after"], 5, "its data or its job");
    begin(&world.live, false);
    let answer = get();
    expect_error(&answer, 409, "busy");
    assert_eq!(json(&answer)["retry_after"], 19);

    draw(&world.live, false, true);
    let answer = get();
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header(CONTENT_TYPE), "image/png");
    assert_eq!(answer.body, world.get("/picture").body);

    lose_panel(&world, Kind::NotFound);
    expect_error(&get(), 409, "no_picture");
    assert_eq!(world.calls(), []);
}

/// It would go to the maker of the assistant, who could sign in with it.
#[test]
fn no_picture_has_the_code() {
    let world = world();
    let hidden = || expect_error(&world.get("/api/picture"), 409, "code_on_panel");
    draw(&world.live, false, true);
    assert_eq!(world.get("/api/picture").status, StatusCode::OK);

    begin(&world.live, true);
    hidden();
    draw(&world.live, true, true);
    hidden();
    begin(&world.live, false);
    hidden();
    draw(&world.live, false, false);
    hidden();
    draw(&world.live, false, true);
    assert_eq!(world.get("/api/picture").status, StatusCode::OK);
}
