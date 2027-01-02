//! What programs on a computer at home use, such as an AI assistant.

#[path = "common/site.rs"]
mod common;

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::run::Report;
use inkberry::web::live::{Live, note};
use inkberry_core::app::{Command, Done, Event, Feed, Notice, Obstacle, Page};
use inkberry_core::settings::{Hours, Screen, Secret};
use serde_json::{Value, json};
use tokio::join;
use tokio::runtime::{Builder, Runtime};
use tokio::time::{Instant, sleep};

use common::{
    Answer, Call, FAMILY, WORK, World, expect_error, json, lose_panel, picture, setup,
    with_calendars, with_inputs,
};

fn world() -> World {
    World::new(setup())
}

/// Sends it without an access.
fn post(world: &World, address: &str, body: &str) -> Answer {
    world.ask("POST", address, "", body)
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

    // It comes after what the panel draws now.
    let busy = self::world();
    begin(&busy.live, false);
    let answer = post(&busy, "/api/connect", "{}");
    assert_eq!(json(&answer), json!({ "result": "asked", "seconds": 29 }));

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
    for address in [
        "/api/connect",
        "/api/access",
        "/api/command",
        "/api/note",
        "/api/tasks",
        "/api/schedule",
        "/api/plugins",
        "/api/plugins/one",
        "/api/plugins/one/delete",
        "/api/other",
    ] {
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
        ("POST", "/api/command"),
        ("POST", "/api/note"),
        ("POST", "/api/tasks"),
        ("GET", "/api/setup"),
        ("POST", "/api/schedule"),
        ("POST", "/api/plugins"),
        ("POST", "/api/plugins/one"),
        ("POST", "/api/plugins/one/delete"),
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
        ("GET", "/api/command"),
        ("GET", "/api/plugins/one"),
        ("POST", "/api/setup"),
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
    expect_error(&command(&world, WEATHER), 503, "no_panel");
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
    let missing = rests("today");
    assert_eq!(missing, "Its plugin is not on the board. Install it first.");
    *world.done.lock().unwrap() = Err(Obstacle::NothingToShow);
    let answer = command(&world, r#"{"show": "today"}"#);
    assert_eq!(expect_error(&answer, 409, "nothing_to_show"), missing);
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

    // The forecast and the air lack the same.
    let world = self::world();
    let missing = |feed| Problem {
        topic: Topic::Data(feed),
        cause: Cause::new(Kind::Setting, "the settings have no place"),
        since: None,
        kept: None,
    };
    let problems = [Feed::Weather(None), Feed::Air(None)].map(missing).into();
    world.state.lock().unwrap().problems = problems;
    let found = status(&world);
    assert_eq!(found["problems"].as_array().unwrap().len(), 1, "{found:#}");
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

fn paused() -> Runtime {
    let mut runtime = Builder::new_current_thread();
    runtime.enable_time().start_paused(true).build().unwrap()
}

const WEATHER: &str = r#"{"show": "weather"}"#;

fn command(world: &World, body: &str) -> Answer {
    world.post("/api/command", body)
}

#[test]
fn a_command_says_what_comes_of_it() {
    let world = world();
    let show = Command::Show("weather".to_owned());
    for (body, expected) in [
        (WEATHER, show),
        (r#"{"next": true}"#, Command::Next),
        (r#"{"back": true}"#, Command::List),
        (r#"{"refresh": true}"#, Command::Refresh),
        (
            r#"{"press": "switch"}"#,
            Command::Action("switch".to_owned()),
        ),
    ] {
        let answer = command(&world, body);
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
        let drawing = json!({
            "result": "drawing", "id": "weather", "seconds": 10, "stays_minutes": 10
        });
        assert_eq!(json(&answer), drawing);
        assert_eq!(world.calls(), [Call::Ask(expected)]);
        pass(&world, 1000);
    }

    let done = |page, draws, stays| {
        *world.done.lock().unwrap() = Ok(Done { page, draws, stays });
        pass(&world, 1000);
        json(&command(&world, WEATHER))
    };
    let one = || Page::Screen("one".to_owned());
    let unchanged = json!({ "result": "unchanged", "id": "one" });
    assert_eq!(done(one(), false, None), unchanged, "the schedule decides");
    let found = done(one(), false, Some(None));
    assert_eq!(found["stays_minutes"], Value::Null, "until another choice");
    assert!(found.as_object().unwrap().contains_key("stays_minutes"));
    let found = done(one(), false, Some(Some(Duration::from_secs(61))));
    assert_eq!(found["stays_minutes"], 2);
    let notice = done(Page::Notice(Notice::Start), true, None);
    assert_eq!(notice["id"], "notice", "as in the status");
}

#[test]
fn a_command_is_exactly_one() {
    let world = world();
    for body in [
        "",
        "{}",
        r#""next""#,
        r#"{"next": false}"#,
        r#"{"next": 1}"#,
        r#"{"show": true}"#,
        r#"{"home": true}"#,
        r#"{"next": true, "refresh": true}"#,
    ] {
        expect_error(&command(&world, body), 400, "bad_request");
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn a_command_says_why_nothing_comes_of_it() {
    let world = world();
    for (obstacle, status, error) in [
        (Obstacle::NoClock, 503, "no_clock"),
        (Obstacle::NoSuchScreen, 404, "no_such_plugin"),
        (Obstacle::NoSuchAction, 404, "no_such_button"),
        (Obstacle::Busy, 409, "busy"),
        (Obstacle::NothingToShow, 409, "nothing_to_show"),
        (Obstacle::NeedsSetup, 409, "needs_setup"),
        (Obstacle::Failed, 409, "failed"),
        (Obstacle::Replaced, 409, "replaced"),
    ] {
        *world.done.lock().unwrap() = Err(obstacle);
        for body in [WEATHER, r#"{"show": "nobody"}"#, r#"{"press": "switch"}"#] {
            let answer = command(&world, body);
            expect_error(&answer, status, error);
            let wait = json(&answer).get("retry_after").cloned();
            assert_eq!(wait, (error == "busy").then(|| json!(5)), "{error}");
        }
    }

    // As long as the refresh takes.
    *world.done.lock().unwrap() = Err(Obstacle::Busy);
    begin(&world.live, false);
    assert_eq!(json(&command(&world, WEATHER))["retry_after"], 19);

    // What is missing, and for whom.
    *world.done.lock().unwrap() = Err(Obstacle::NeedsSetup);
    world.state.lock().unwrap().setup.settings.place = None;
    let text = expect_error(&command(&world, WEATHER), 409, "needs_setup");
    let place = "No place chosen. POST /api/panel with a `place` sets one for all plugins.";
    assert_eq!(text, place);
    let world = with_calendars();
    *world.done.lock().unwrap() = Err(Obstacle::NeedsSetup);
    world.state.lock().unwrap().setup.settings.calendars.clear();
    let text = expect_error(
        &command(&world, r#"{"show": "calendar"}"#),
        409,
        "needs_setup",
    );
    assert!(text.contains("POST /api/calendars"), "{text}");
    let world = with_inputs("needs-photos");
    *world.done.lock().unwrap() = Err(Obstacle::NeedsSetup);
    let text = expect_error(
        &command(&world, r#"{"show": "photos"}"#),
        409,
        "needs_setup",
    );
    assert!(text.contains("POST /api/photos/"), "{text}");
}

/// A loop of an assistant would have it flash for hours.
#[test]
fn the_panel_is_not_drawn_all_the_time() {
    let world = world();
    let is_drawn = || command(&world, WEATHER).status == StatusCode::OK;
    for _ in 0..5 {
        assert!(is_drawn());
    }
    world.calls();
    let answer = command(&world, WEATHER);
    let text = expect_error(&answer, 429, "too_soon");
    assert_eq!(json(&answer)["retry_after"], 180);
    assert!(text.contains("180 seconds"), "{text}");
    assert_eq!(world.calls(), [], "nothing is done");

    // Looking is free, and the pages still do everything.
    assert_eq!(status(&world)["drawing"], false);
    world.post("/input", r#"{"command": "next"}"#);
    assert_eq!(world.calls(), [Call::Send(Event::Command(Command::Next))]);

    pass(&world, 179);
    assert_eq!(json(&command(&world, WEATHER))["retry_after"], 1);
    pass(&world, 1);
    assert!(is_drawn() && !is_drawn(), "one comes back");
    pass(&world, 360);
    assert!(is_drawn() && is_drawn() && !is_drawn());

    // What is refused uses up nothing.
    pass(&world, 180);
    let done = world.done.lock().unwrap().clone();
    *world.done.lock().unwrap() = Err(Obstacle::Busy);
    for _ in 0..10 {
        expect_error(&command(&world, WEATHER), 409, "busy");
        expect_error(&command(&world, "{}"), 400, "bad_request");
    }
    // And so does what the panel shows already.
    *world.done.lock().unwrap() = done.clone().map(|done| Done {
        draws: false,
        ..done
    });
    for _ in 0..10 {
        assert_eq!(json(&command(&world, WEATHER))["result"], "unchanged");
    }
    *world.done.lock().unwrap() = done;
    assert!(is_drawn() && !is_drawn());

    // A mistake is said at once, and not after the wait.
    world.calls();
    show(&world, Page::Screen("weather".to_owned()));
    for (body, error) in [
        (r#"{"show": "nobody"}"#, "no_such_plugin"),
        (r#"{"press": "nothing"}"#, "no_such_button"),
    ] {
        expect_error(&command(&world, body), 404, error);
    }
    expect_error(&command(&world, r#"{"press": "switch"}"#), 429, "too_soon");
    assert_eq!(world.calls(), []);

    // There are never more than five.
    pass(&world, 100_000);
    assert_eq!((0..10).filter(|_| is_drawn()).count(), 5);
}

fn pass(world: &World, seconds: u64) {
    world.now.lock().unwrap().steady += Duration::from_secs(seconds);
}

/// The server has one thread for everybody.
#[test]
fn a_command_that_waits_holds_up_nobody() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    paused().block_on(async {
        let start = Instant::now();
        let waits = async {
            let answer = world.send("POST", "/api/command", WEATHER).await;
            (answer, start.elapsed())
        };
        let others = async {
            sleep(Duration::from_secs(1)).await;
            let answer = world.send("GET", "/api/status", "").await;
            assert_eq!(answer.status, StatusCode::OK);
            start.elapsed()
        };
        let ((answer, waited), other) = join!(waits, others);
        assert_eq!(answer.status, StatusCode::ACCEPTED);
        assert_eq!(json(&answer), json!({ "result": "pending" }));
        assert_eq!(waited.as_secs(), 30);
        assert_eq!(other.as_secs(), 1);

        // The answer comes in time, or to nobody any more.
        let answers = async {
            sleep(Duration::from_secs(29)).await;
            let late = std::mem::take(&mut *world.late.lock().unwrap());
            assert_eq!(late.len(), 2);
            late.into_iter().for_each(|answer| answer());
        };
        let (answer, ()) = join!(world.send("POST", "/api/command", WEATHER), answers);
        assert_eq!(json(&answer)["result"], "drawing");

        // The program ends.
        let (answer, ()) = join!(world.send("POST", "/api/command", WEATHER), async {
            sleep(Duration::from_secs(1)).await;
            world.late.lock().unwrap().clear();
        });
        expect_error(&answer, 409, "failed");
    });
}
