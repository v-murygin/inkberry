use std::collections::BTreeMap;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, HOST, ORIGIN};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use inkberry::display::{Display, png};
use inkberry::web::dev::{Field, Input, Page, Status, Switches, router};
use inkberry::web::live::{self, Live, VirtualPanel};
use inkberry::web::{Limits, guarded, serve};
use inkberry_core::app::{Blink, Command};
use inkberry_core::image::{Frame, Palette};
use inkberry_core::input::Entry;
use inkberry_core::settings::Turn;
use serde_json::{Value, json};
use tower::ServiceExt;

fn frame(width: u32, height: u32) -> Frame {
    let pixels = (0..width * height).map(|i| (i / 40 % 6) as u8).collect();
    Frame {
        width,
        height,
        palette: Palette::Spectra6,
        pixels,
    }
}

fn switches() -> Switches {
    Switches {
        width: 800,
        height: 480,
        palette: Palette::Spectra6,
        lang: "en".to_owned(),
        theme: "colour".to_owned(),
        buttons: 4,
        slow: false,
        time: None,
        sample: Some("berlin".to_owned()),
    }
}

fn page() -> Page {
    let pairs = |pairs: &[(&str, &str)]| {
        let pairs = pairs.iter();
        pairs.map(|&(a, b)| (a.to_owned(), b.to_owned())).collect()
    };
    let mut live = Live::new(
        switches().panel(),
        pairs(&[("weather", "Weather"), ("one", "Card 2")]),
    );
    live.show(png(&frame(800, 480)));
    live.status.screen = Some("weather".to_owned());
    live.status.actions = pairs(&[("switch", "Hours")]);
    live.status.buttons = pairs(&[("A", "Next"), ("B", "Hours"), ("C", ""), ("D", "One")]);
    let status = Status {
        error: None,
        samples: vec!["berlin".to_owned(), "cold".to_owned()],
        looks: BTreeMap::from([("weather".to_owned(), vec!["calendar", "colour"])]),
        inputs: BTreeMap::from([(
            "weather".to_owned(),
            Field {
                kind: "text",
                key: "message".to_owned(),
                label: "Message".to_owned(),
            },
        )]),
        switches: switches(),
        data: json!({ "place": { "name": "<b>Berlin</b>" } }),
        state: json!({}),
        states: BTreeMap::new(),
        log: vec!["weather: drawn".to_owned()],
    };
    Page {
        status: Arc::new(Mutex::new(status)),
        live: Arc::new(Mutex::new(live)),
    }
}

/// The router, and what it has passed on.
fn site(page: &Page) -> (Router, Arc<Mutex<Vec<Input>>>) {
    let inputs = Arc::new(Mutex::new(Vec::new()));
    let sent = inputs.clone();
    let send = move |input| sent.lock().unwrap().push(input);
    (router(page.clone(), send), inputs)
}

async fn get(router: &Router, path: &str) -> Response {
    let request = Request::get(path).body(Body::empty()).unwrap();
    router.clone().oneshot(request).await.unwrap()
}

async fn post(router: &Router, body: impl Into<Body>) -> Response {
    let request = Request::post("/input").body(body.into()).unwrap();
    router.clone().oneshot(request).await.unwrap()
}

async fn body(response: Response) -> Vec<u8> {
    to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap()
        .into()
}

#[tokio::test]
async fn the_page_shows_what_is_published() {
    let page = page();
    let (router, _) = site(&page);

    let html = get(&router, "/").await;
    assert_eq!(html.status(), StatusCode::OK);
    assert_eq!(html.headers()[CONTENT_TYPE], "text/html; charset=utf-8");
    let html = String::from_utf8(body(html).await).unwrap();
    for option in ["ru", "board"] {
        assert!(
            html.contains(&format!("<option>{option}</option>")),
            "{html}"
        );
    }

    let status = get(&router, "/status").await;
    assert_eq!(status.headers()[CONTENT_TYPE], "application/json");
    let status: Value = serde_json::from_slice(&body(status).await).unwrap();
    let mut published = serde_json::to_value(&page.live.lock().unwrap().status).unwrap();
    let own = serde_json::to_value(&*page.status.lock().unwrap()).unwrap();
    let published_fields = published.as_object_mut().unwrap();
    published_fields.extend(own.as_object().unwrap().clone());
    assert_eq!(status, published);

    let scripts = [("/live.js", live::SCRIPT), ("/virtual.js", live::VIRTUAL)];
    for (address, content) in scripts {
        assert!(html.contains(&format!("from \"{address}\"")));
        let script = get(&router, address).await;
        let kind = &script.headers()[CONTENT_TYPE];
        assert_eq!(kind, "text/javascript; charset=utf-8");
        assert_eq!(body(script).await, content.as_bytes());
    }

    let picture = get(&router, "/picture").await;
    assert_eq!(picture.headers()[CONTENT_TYPE], "image/png");
    assert_eq!(picture.headers()[CACHE_CONTROL], "no-store");
    assert_eq!(body(picture).await, page.live.lock().unwrap().picture);
}

#[tokio::test]
async fn inputs_are_passed_on() {
    let (router, inputs) = site(&page());
    let switches = Switches {
        time: Some("2026-12-29T18:00".parse().unwrap()),
        ..switches()
    };
    let command = |command| Input::Panel(live::Input::Command(command));
    let cases = [
        (
            json!({ "button": { "place": 1, "down": true } }),
            Input::Panel(live::Input::Button {
                place: 1,
                down: true,
            }),
        ),
        (json!({ "command": "next" }), command(Command::Next)),
        (
            json!({ "command": { "show": "a" } }),
            command(Command::Show("a".to_owned())),
        ),
        (
            json!({ "switches": {
                "width": 800, "height": 480, "palette": "Spectra6", "lang": "en", "theme": "colour",
                "buttons": 4, "slow": false, "time": "2026-12-29T18:00", "sample": "berlin"
            } }),
            Input::Switches { switches },
        ),
        (
            json!({ "screen": "a", "entry": { "text": { "text": "Hello", "seen": null } } }),
            Input::Entry {
                screen: "a".to_owned(),
                entry: Entry::Text {
                    text: "Hello".to_owned(),
                    seen: None,
                },
            },
        ),
    ];
    for (sent, expected) in cases {
        let answer = post(&router, sent.to_string()).await;
        assert_eq!(answer.status(), StatusCode::NO_CONTENT, "{sent}");
        assert_eq!(inputs.lock().unwrap().pop(), Some(expected));
    }
}

#[tokio::test]
async fn bad_inputs_are_refused() {
    let (router, inputs) = site(&page());
    let with = |key: &str, value: Value| {
        let mut switches = serde_json::to_value(switches()).unwrap();
        switches[key] = value;
        json!({ "switches": switches }).to_string()
    };
    assert_eq!(
        post(&router, with("width", json!(2000))).await.status(),
        StatusCode::NO_CONTENT
    );
    inputs.lock().unwrap().clear();

    let long = json!({ "command": { "show": "a".repeat(64 * 1024) } });
    for sent in [
        "next".to_owned(),
        json!({ "command": "explode" }).to_string(),
        json!({ "screen": "a", "entry": "explode" }).to_string(),
        with("buttons", json!(6)),
        with("width", json!(0)),
        with("height", json!(0)),
        with("width", json!(2001)),
        with("height", json!(2001)),
        long.to_string(),
    ] {
        let answer = post(&router, sent.clone()).await;
        assert!(answer.status().is_client_error(), "{sent}");
        assert!(!body(answer).await.is_empty(), "no reason for {sent}");
    }
    assert_eq!(*inputs.lock().unwrap(), []);
}

#[tokio::test]
async fn foreign_hosts_and_pages_are_refused() {
    let (router, inputs) = site(&page());
    let router = guarded(router, |host| {
        ["localhost:8080", "127.0.0.1:8080"].contains(&host)
    });
    let status = async |request: Request<Body>| {
        let answer = router.clone().oneshot(request).await.unwrap();
        answer.status()
    };

    for (host, expected) in [
        (Some("localhost:8080"), StatusCode::OK),
        (Some("127.0.0.1:8080"), StatusCode::OK),
        (Some("evil.example"), StatusCode::FORBIDDEN),
        (Some("localhost:8081"), StatusCode::FORBIDDEN),
        (None, StatusCode::FORBIDDEN),
    ] {
        for path in ["/", "/status", "/picture"] {
            let mut request = Request::get(path);
            if let Some(host) = host {
                request = request.header(HOST, host);
            }
            let request = request.body(Body::empty()).unwrap();
            assert_eq!(status(request).await, expected, "{host:?} {path}");
        }
    }

    for (origin, expected) in [
        (Some("http://localhost:8080"), StatusCode::NO_CONTENT),
        (Some("https://evil.example"), StatusCode::FORBIDDEN),
        (Some("null"), StatusCode::FORBIDDEN),
        (None, StatusCode::FORBIDDEN),
    ] {
        let mut request = Request::post("/input").header(HOST, "localhost:8080");
        if let Some(origin) = origin {
            request = request.header(ORIGIN, origin);
        }
        let request = request.body(r#"{"command":"next"}"#.into()).unwrap();
        assert_eq!(status(request).await, expected, "{origin:?}");
    }
    assert_eq!(inputs.lock().unwrap().len(), 1);
}

#[test]
fn switches_describe_a_panel() {
    let slow = Switches {
        width: 480,
        height: 800,
        buttons: 3,
        slow: true,
        ..switches()
    };
    let panel = slow.panel();
    assert_eq!((panel.width, panel.height), (480, 800));
    assert_eq!(panel.palette, Palette::Spectra6);
    assert_eq!(panel.buttons, ["A", "B", "C"]);
    assert_eq!(panel.normal, Duration::from_secs(19));
    assert_eq!(panel.fast, Some(Duration::from_millis(9500)));
    assert_eq!(panel.min_interval, Duration::from_secs(180));

    let panel = switches().panel();
    assert_eq!(panel.normal, Duration::ZERO);
    assert_eq!(panel.fast, Some(Duration::ZERO));
    assert_eq!(panel.min_interval, Duration::ZERO);
}

#[test]
fn the_virtual_panel_takes_its_time() {
    let page = page();
    let mut panel = VirtualPanel {
        live: page.live.clone(),
    };
    let frame = frame(480, 800);
    let expected = png(&frame);

    let start = Instant::now();
    panel.show(&frame, Turn::None, false).unwrap();
    assert!(start.elapsed() < Duration::from_millis(100));
    let published = page.live.lock().unwrap();
    assert_eq!(published.status.version, 2);
    assert!(published.picture == expected, "another picture");
}

#[test]
fn a_slow_refresh_ends_with_its_switch() {
    let page = page();
    let slow = Switches {
        slow: true,
        ..switches()
    };
    page.live.lock().unwrap().panel = slow.panel();
    let mut panel = VirtualPanel {
        live: page.live.clone(),
    };
    let start = Instant::now();
    let refresh = thread::spawn(move || panel.show(&frame(480, 800), Turn::None, true));
    thread::sleep(Duration::from_millis(500));
    assert!(!refresh.is_finished());
    assert_eq!(page.live.lock().unwrap().status.version, 1);
    page.live.lock().unwrap().panel = switches().panel();
    refresh.join().unwrap().unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(page.live.lock().unwrap().status.version, 2);
}

/// For work on the page: every input is refused or taken over by a made-up status.
/// `cargo test -p inkberry --test dev_page -- --ignored --nocapture`
#[test]
#[ignore = "serves the page until it is stopped"]
fn serve_a_made_up_page() {
    let page = page();
    let shared = page.clone();
    let send = move |input| {
        let own = &mut shared.status.lock().unwrap();
        let status = &mut shared.live.lock().unwrap().status;
        own.log.push(format!("{input:?}"));
        match input {
            Input::Switches { switches } => own.switches = switches,
            Input::Panel(live::Input::Command(Command::Show(screen))) => {
                status.screen = Some(screen)
            }
            Input::Panel(live::Input::Button { place: 0, down }) => status.light = down,
            Input::Panel(live::Input::Button { down: false, .. }) => {}
            _ => {
                status.blinks += 1;
                status.blink = Some(Blink::Refused);
            }
        }
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = format!("localhost:{}", listener.local_addr().unwrap().port());
    println!("Open http://{host}");
    let router = guarded(router(page, send), move |name| name == host);
    serve(listener, router, Limits::default()).unwrap();
}
