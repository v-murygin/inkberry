//! The way in for a phone that the panel does not know yet.

#[path = "common/site.rs"]
mod common;

use std::net::IpAddr;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::{CONTENT_TYPE, LOCATION, SET_COOKIE};
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry_core::app::{Command, Event};

use common::{ADDRESSES, Answer, Call, World, lose_panel, setup};

/// The address from which `World::ask` comes.
const PHONE: [u8; 4] = [192, 0, 2, 20];
const YEAR: &str = "HttpOnly; SameSite=Lax; Path=/; Max-Age=34560000";

fn world() -> World {
    World::new(setup())
}

fn get(world: &World, address: &str) -> Answer {
    world.ask("GET", address, "", "")
}

fn post(world: &World, address: &str, form: &str) -> Answer {
    world.ask("POST", address, "", form)
}

/// Puts a new code on the panel, as the loop does.
fn show_code(world: &World, lasts: bool) -> String {
    let now = world.now.lock().unwrap().steady;
    let mut auth = world.auth.lock().unwrap();
    let code = auth.code(now, true, lasts);
    auth.on_panel(true);
    code
}

/// Another code of the same length.
fn wrong(code: &str) -> String {
    let code: u32 = code.parse().unwrap();
    format!("{:08}", (code + 1) % 100_000_000)
}

fn wait(world: &World, seconds: u64) {
    world.now.lock().unwrap().steady += Duration::from_secs(seconds);
}

/// Only what an attribute or a text says, whichever way a sign is written.
fn text(answer: &Answer) -> String {
    let text = answer.text().replace("&#x2f;", "/").replace("&quot;", "\"");
    text.replace("&#x27;", "'")
}

#[test]
fn strangers_see_nothing() {
    let world = world();
    {
        let mut state = world.state.lock().unwrap();
        let place = state.setup.settings.place.as_mut().unwrap();
        place.name = "Potsdam".to_owned();
        state.problems = vec![Problem {
            topic: Topic::Screen("one".to_owned()),
            cause: Cause::new(Kind::Mistake, "in English"),
            since: None,
            kept: None,
        }];
        let status = &mut world.live.lock().unwrap().status;
        status.screen = Some("weather".to_owned());
        status.screens = vec![("weather".to_owned(), "Weather".to_owned())];
        status.buttons[1].1 = "Hours".to_owned();
    }
    show_code(&world, false);
    let removed = format!("inkberry={}", world.token);
    world.auth.lock().unwrap().remove(1);

    let gets = ["/status", "/picture", "/tiles/one", "/samples/card"];
    let gets = gets
        .iter()
        .chain(ADDRESSES)
        .map(|address| ("GET", *address));
    let others = [
        ("GET", "/c/48392071"),
        ("GET", "/nowhere"),
        ("GET", "/?pressed=B&blinks=0"),
        ("GET", "/preview?change=language&lang=ru"),
        ("POST", "/sign-in"),
        ("POST", "/input"),
        ("POST", "/change"),
        ("POST", "/preview"),
        ("POST", "/clock"),
        ("POST", "/plugins/again"),
        ("POST", "/setup/place"),
        ("POST", "/problems/again"),
        ("POST", "/phones/remove"),
        ("POST", "/phones/remove-others"),
    ];
    for (method, address) in gets.chain(others) {
        for cookies in ["", &removed] {
            let answer = world.ask(method, address, cookies, "change=start&show=one");
            let is_open = address.starts_with("/c/");
            let status = match is_open {
                true => StatusCode::OK,
                false => StatusCode::UNAUTHORIZED,
            };
            assert_eq!(answer.status, status, "{method} {address}");
            assert!(answer.header(CONTENT_TYPE).starts_with("text/html"));
            assert_eq!(answer.header(SET_COOKIE), "");
            // It says its own address again.
            let page = match address {
                "/" => text(&answer),
                _ => text(&answer).replace(address, ""),
            };
            assert!(page.contains("<h1>"), "{method} {address}: {page}");
            for private in [
                "Weather",
                "weather",
                "One",
                "Potsdam",
                "Hours",
                "mistake",
                "problem",
                "/tiles",
                "/picture",
                "/samples",
                "class=\"nav\"",
            ] {
                assert!(!page.contains(private), "{address}: {private} in {page}");
            }
        }
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn the_address_alone_signs_nobody_in() {
    let world = world();
    let code = show_code(&world, false);
    let address = format!("/c/{code}");
    for _ in 0..10 {
        for method in ["GET", "HEAD"] {
            let answer = world.ask(method, &address, "", "");
            assert_eq!(answer.status, StatusCode::OK);
            assert_eq!(answer.header(SET_COOKIE), "");
        }
    }
    let page = text(&get(&world, &address));
    assert!(page.contains("<h1>Let this phone in?</h1>"), "{page}");
    let field = format!("type=\"hidden\" name=\"code\" value=\"{code}\"");
    assert!(page.contains(&field), "{page}");
    assert!(page.contains("method=\"post\" action=\"/sign-in\""));
    // Any other one looks the same, or these addresses could be tried until one is right.
    let other = text(&get(&world, &format!("/c/{}", wrong(&code))));
    assert_eq!(other.replace(&wrong(&code), &code), page);
    assert_eq!(world.calls(), []);
    assert_eq!(world.auth.lock().unwrap().phones().len(), 1);

    let answer = post(&world, "/sign-in", &format!("code={code}"));
    assert_eq!(answer.status, StatusCode::SEE_OTHER);

    let page = text(&get(&world, &address));
    assert!(
        page.contains("<h1>This code is no longer valid</h1>"),
        "{page}"
    );
    assert!(page.contains("method=\"post\" action=\"/code\"") && page.contains("Show a new code"));
    assert!(page.contains("href=\"/\""), "the digits can be typed");

    // Not even an address of ours.
    let page = text(&get(&world, "/c/%22%3E%3Cscript%3E"));
    assert!(page.contains("Type the code from the panel") && !page.contains("><script>"));
    // Who is in already goes on.
    let answer = world.get(&address);
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), "/");
}

#[test]
fn a_code_signs_in() {
    let world = world();
    for grouped in [false, true] {
        let code = show_code(&world, false);
        let typed = match grouped {
            true => format!("{}+{}+", &code[..4], &code[4..]),
            false => code,
        };
        let answer = post(&world, "/sign-in", &format!("code={typed}"));
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert_eq!(answer.header(LOCATION), "/");
        let cookie = answer.header(SET_COOKIE);
        let (token, rest) = cookie.split_once("; ").unwrap();
        assert_eq!(rest, YEAR);
        let [Call::Send(Event::SignedIn), Call::Phones(phones)] = &world.calls()[..] else {
            panic!("Home closes, and the phone is saved");
        };
        assert_eq!(phones.len(), 2 + usize::from(grouped));
        let page = world.ask("GET", "/status", token, "");
        assert_eq!(page.status, StatusCode::OK);
        // It stays signed in as long as it comes.
        let page = world.ask("GET", "/", token, "");
        assert_eq!(page.header(SET_COOKIE), cookie);
        world.calls();
    }

    let code = show_code(&world, false);
    let refuse = |typed: &str, title: &str, sentence: &str| {
        let answer = post(&world, "/sign-in", &format!("code={typed}"));
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        assert_eq!(answer.header(SET_COOKIE), "");
        let page = text(&answer);
        assert!(page.contains(&format!("<h1>{title}</h1>")), "{page}");
        assert!(page.contains(sentence), "{page}");
        page
    };
    // It hangs there, so nobody has to ask for it.
    let title = "The code is on the panel";
    let short = "The code has 8 digits. Check that none is missing.";
    for typed in ["", "4839+207", "code", "483920711", "%22%3E"] {
        for _ in 0..3 {
            let page = refuse(typed, title, short);
            assert!(page.contains("id=\"wrong\" role=\"alert\""));
            assert!(!page.contains("Hold button A") && !page.contains("class=\"keys"));
            assert!(!page.contains("action=\"/code\""), "{page}");
        }
    }
    let page = refuse("4839+207", title, short);
    assert!(page.contains("value=\"4839 207\"") && page.contains("aria-invalid=\"true\""));

    let other = wrong(&code);
    let sentence = "This is not the code. Compare the digits with the panel.";
    let page = refuse(&other, title, sentence);
    let typed = format!("value=\"{} {}\"", &other[..4], &other[4..]);
    assert!(page.contains(&typed), "{page}");
    for _ in 0..3 {
        refuse(&other, title, sentence);
    }
    let over = "This code is no longer valid";
    let sentence = "A code works once and for 10 minutes. After five wrong tries it is no longer valid either.";
    for typed in [&other, &code] {
        let page = refuse(typed, over, sentence);
        assert!(page.contains("Show a new code") && page.contains("action=\"/code\""));
    }
    assert_eq!(world.calls(), []);

    // One that does not hang there has to be asked for.
    world.auth.lock().unwrap().on_panel(false);
    let page = refuse("1", "Type the code from the panel", short);
    assert!(page.contains("Hold button A") && page.contains("action=\"/code\""));

    // In the language of the panel.
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    let page = text(&post(&world, "/sign-in", "code=1"));
    assert!(page.contains("В коде 8 цифр.") && page.contains("action=\"/sign-in\""));
    for address in ["/sign-in", "/code"] {
        let answer = get(&world, address);
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert_eq!(answer.header(LOCATION), "/");
    }
    let long = format!("code={}", "1".repeat(10_000));
    let answer = post(&world, "/sign-in", &long);
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[test]
fn a_stranger_asks_for_a_code() {
    let world = world();
    let code = |new| Call::Send(Event::Command(Command::Code { new }));
    let ask = || {
        let answer = post(&world, "/code", "");
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        answer.header(LOCATION).to_owned()
    };

    let page = text(&get(&world, "/"));
    assert!(
        page.contains("<h1>Type the code from the panel</h1>"),
        "{page}"
    );
    assert!(page.contains("Hold button A on the frame for about a second"));
    assert!(page.contains("src=\"/img/code.svg\""));

    let next = ask();
    assert_eq!(world.calls(), [code(true)]);
    let page = text(&get(&world, &next));
    assert!(
        page.contains("<h1>The panel is drawing the code</h1>"),
        "{page}"
    );
    // The panel's own time, without script too.
    assert!(page.contains("about 10 seconds") && page.contains("class=\"glass drawing\""));
    let (_, later) = page
        .split_once("<meta http-equiv=\"refresh\" content=\"10;url=")
        .unwrap();
    let later = later.split_once('"').unwrap().0;
    assert!(!text(&get(&world, later)).contains("is drawing"));
    world.live.lock().unwrap().status.drawing = Some(19);
    let page = text(&get(&world, later));
    assert!(page.contains("is drawing") && page.contains("about 19 seconds"));
    world.live.lock().unwrap().status.drawing = None;

    let shown = show_code(&world, false);
    for address in [later, "/", &next] {
        let page = text(&get(&world, address));
        assert!(page.contains("<h1>The code is on the panel</h1>"), "{page}");
        assert!(page.contains("It is valid until 08:25."), "{page}");
        assert!(!page.contains(&shown) && !page.contains("http-equiv"));
    }
    let twelve = |is| world.state.lock().unwrap().setup.settings.twelve_hours = is;
    twelve(true);
    let page = text(&get(&world, "/"));
    assert!(page.contains("until 8:25\u{202f}AM."), "{page}");
    twelve(false);
    wait(&world, 5);
    let next = ask();
    assert_eq!(world.calls(), [code(false)]);
    assert!(text(&get(&world, &next)).contains("The code is on the panel"));

    // That of a notice lasts as long as its picture.
    show_code(&world, true);
    let page = text(&get(&world, "/"));
    assert!(page.contains("The code is on the panel") && !page.contains("It is valid until"));
    assert!(page.contains("Type the 8 digits from the panel."));
    world.auth.lock().unwrap().on_panel(false);

    // The first code was given at the beginning, so the next one waits for a minute.
    let next = ask();
    assert_eq!(world.calls(), []);
    let page = text(&get(&world, &next));
    assert!(page.contains("You can ask again in 1 minute."), "{page}");
    assert!(page.contains("Hold button A on the frame"));
    wait(&world, 60);
    ask();
    let next = ask();
    assert_eq!(world.calls(), [code(true)]);
    let page = text(&get(&world, &next));
    assert!(page.contains("You can ask again in 2 minutes."), "{page}");
    let page = text(&get(&world, "/?wait=99999999999"));
    assert!(!page.contains("99999"), "{page}");

    // Each address has its own five tries, and who has used them up needs another code.
    show_code(&world, false);
    for _ in 0..5 {
        let from = IpAddr::from(PHONE);
        let now = world.now.lock().unwrap().steady;
        let mut auth = world.auth.lock().unwrap();
        assert!(auth.sign_in("none", from, "", None, now, None).is_err());
    }
    assert!(!text(&get(&world, "/")).contains("The code is on the panel"));

    // A phone that is signed in never waits, and goes back to the panel.
    world.calls();
    for _ in 0..3 {
        world.auth.lock().unwrap().on_panel(false);
        let answer = world.post("/code", "");
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert_eq!(world.calls(), [code(true)]);
    }
}

#[test]
fn a_panel_without_buttons_names_none() {
    let mut setup = setup();
    setup.panel.buttons.clear();
    let world = World::new(setup);
    for address in ["/", "/?wait=2", "/c/48392071"] {
        let page = text(&get(&world, address));
        for part in ["button A", "Hold ", "class=\"keys", "reach the frame"] {
            assert!(!page.contains(part), "{address}: {part} in {page}");
        }
    }
    let page = text(&get(&world, "/"));
    assert!(
        page.contains("Ask the panel to show the code, then type it here."),
        "{page}"
    );
    for typed in ["1", "48392071"] {
        let page = text(&post(&world, "/sign-in", &format!("code={typed}")));
        assert!(!page.contains("button A") && page.contains("action=\"/code\""));
    }

    let page = text(&get(&self::world(), "/"));
    let (_, keys) = page.split_once("<ol class=\"keys n4\"").unwrap();
    let (keys, _) = keys.split_once("</ol>").unwrap();
    assert_eq!(keys.matches("<span>").count(), 1, "only A has a word");
    assert!(keys.contains("<b>A</b> <span>hold</span>"));
}

/// Everyone may see the drawing beside the form.
#[test]
fn the_drawing_holds_no_code() {
    let world = world();
    let answer = get(&world, "/img/code.svg");
    assert_eq!(answer.status, StatusCode::OK);
    let picture = answer.text();
    assert!(picture.starts_with("<svg ") && !picture.contains("<text"));
}

/// A stranger learns neither more nor which of the three it is.
#[test]
fn nobody_new_comes_in_without_the_panel() {
    let mut pages = Vec::new();
    for kind in [Kind::NotFound, Kind::OtherPanel, Kind::Taken] {
        let world = world();
        let code = show_code(&world, false);
        lose_panel(&world, kind);
        for (method, address, form) in [
            ("GET", "/".to_owned(), String::new()),
            ("GET", "/?code=asked".to_owned(), String::new()),
            ("GET", "/settings".to_owned(), String::new()),
            ("GET", format!("/c/{code}"), String::new()),
            ("POST", "/sign-in".to_owned(), format!("code={code}")),
            ("POST", "/sign-in".to_owned(), "code=1".to_owned()),
        ] {
            let answer = world.ask(method, &address, "", &form);
            assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{address}");
            assert_eq!(answer.header(SET_COOKIE), "");
            let page = text(&answer);
            assert!(page.contains("<h1>The panel is not found</h1>"), "{page}");
            assert!(page.contains("no new phone can sign in now"), "{page}");
            for part in ["<form", "<button", "/code", "code.svg", "pin 8", &code] {
                assert!(!page.contains(part), "{address}: {part} in {page}");
            }
            pages.push(page);
        }
        // Also for a phone that is signed in.
        for answer in [post(&world, "/code", ""), world.post("/code", "")] {
            assert_eq!(answer.header(LOCATION), "/");
        }
        assert_eq!(world.calls(), []);

        let answer = world.get(&format!("/c/{code}"));
        assert_eq!(answer.header(LOCATION), "/", "it is signed in");
        assert_eq!(world.get("/").status, StatusCode::OK);
    }
    pages.dedup();
    assert_eq!(pages.len(), 1);
}
