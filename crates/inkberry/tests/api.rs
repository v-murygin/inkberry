//! What programs on a computer at home use, such as an AI assistant.

#[path = "common/site.rs"]
mod common;

use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use inkberry::problems::Kind;
use inkberry_core::app::{Command, Event};
use serde_json::{Value, json};

use common::{Answer, Call, World, lose_panel, setup};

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
