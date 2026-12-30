//! The panel on a page: what the loop reports, and how its picture is coloured.

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use inkberry::display::png;
use inkberry::plugins;
use inkberry::problems::{Cause, Kind, Topic};
use inkberry::run::Report;
use inkberry::web::live::{Inks, Input, Live, note, routes, soften};
use inkberry_core::Map;
use inkberry_core::app::{Blink, Command, Page};
use inkberry_core::image::{Frame, Palette};
use inkberry_core::job::{JobReply, JobRequest};
use inkberry_core::panel::known;
use inkberry_core::settings::Turn;
use serde_json::{Value, json};
use takumi::prelude::ImageSource;
use tower::ServiceExt;

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = pairs.iter();
    pairs.map(|&(a, b)| (a.to_owned(), b.to_owned())).collect()
}

/// The panel of the Inky Impression.
fn live() -> Arc<Mutex<Live>> {
    let panel = known()[0].panel(Turn::None);
    let screens = pairs(&[("weather", "Weather")]);
    Arc::new(Mutex::new(Live::new(panel, screens)))
}

/// Tells that a page of the plugin Weather has been drawn.
fn draw(live: &Mutex<Live>, page: &Page, line: &[(&str, &str)]) {
    let plugin = plugins::open("weather").unwrap();
    let request = JobRequest {
        view: Some("days".to_owned()),
        line: pairs(line),
        ..common::request("")
    };
    let reply = JobReply {
        width: 800,
        height: 480,
        picture_bytes: 0,
        state: Map::new(),
        items: Map::new(),
        page: 0,
        pages: 1,
        problems: Vec::new(),
    };
    let report = Report::Drawn {
        page,
        plugin: &plugin,
        request: &request,
        reply: &reply,
        took: Duration::ZERO,
    };
    note(live, &report);
}

/// Tells what the buttons do now.
fn list(live: &Mutex<Live>, buttons: &[(&str, &str)]) {
    let buttons = pairs(buttons);
    let by_hand = None;
    note(live, &Report::List { by_hand, buttons });
}

#[test]
fn a_page_shows_what_is_on_the_panel() {
    let live = live();
    let names = pairs(&[("A", ""), ("B", ""), ("C", ""), ("D", "")]);
    assert_eq!(live.lock().unwrap().status.buttons, names);

    let page = Page::Screen("weather".to_owned());
    let labels = [("A", "Next"), ("B", "Hours"), ("C", ""), ("D", "Card")];
    list(&live, &labels);
    draw(&live, &page, &[]); // the line can be off
    {
        let live = live.lock().unwrap();
        assert_eq!(live.page, Some(page));
        assert_eq!(live.status.screen.as_deref(), Some("weather"));
        assert_eq!(live.status.actions, pairs(&[("switch", "Hours")]));
        assert_eq!(live.status.buttons, pairs(&labels));
    }

    // Before the first picture the buttons still have their names.
    draw(&live, &Page::Home, &[("A", "Next")]);
    list(&live, &[]);
    let live = &mut *live.lock().unwrap();
    assert_eq!(
        (&live.page, &live.status.screen),
        (&Some(Page::Home), &None)
    );
    assert_eq!(live.status.buttons, names);

    let mut panel = live.panel.clone();
    panel.buttons.pop();
    live.renew(panel, Vec::new());
    assert_eq!(live.status.buttons, names[..3]);
    assert!(live.status.screens.is_empty());
}

#[test]
fn a_refresh_says_how_long_it_takes() {
    let live = live();
    let drawing = |report| {
        note(&live, &report);
        live.lock().unwrap().status.drawing
    };
    let trouble = |topic, text: Option<&str>| Report::Trouble {
        topic,
        cause: text.map(|text| Cause::new(Kind::Plain, text)),
        kept: None,
    };
    let shown = || Report::Shown {
        fast: true,
        took: Duration::ZERO,
    };
    let fast = Some(live_seconds(true));
    let normal = Some(live_seconds(false));
    assert_ne!(fast, normal);
    assert_eq!(drawing(Report::Showing { fast: true }), fast);
    assert_eq!(drawing(shown()), None);
    assert_eq!(drawing(Report::Showing { fast: false }), normal);
    assert_eq!(drawing(trouble(Topic::Clock, Some("not set"))), normal);
    assert_eq!(drawing(trouble(Topic::Panel, None)), normal);
    assert_eq!(drawing(trouble(Topic::Panel, Some("no answer"))), None);
}

fn live_seconds(fast: bool) -> u32 {
    let panel = known()[0].panel(Turn::None);
    let time = if fast {
        panel.fast.unwrap()
    } else {
        panel.normal
    };
    time.as_secs_f64().round() as u32
}

#[test]
fn light_and_blinks_are_counted() {
    let live = live();
    for on in [true, false, true, false] {
        note(&live, &Report::Light(on));
    }
    for blink in [Blink::Failed, Blink::Refused] {
        note(&live, &Report::Blink(blink));
    }
    let status = live.lock().unwrap().status.clone();
    assert_eq!((status.light, status.lights), (false, 2));
    assert_eq!((status.blinks, status.blink), (2, Some(Blink::Refused)));
    let nothing = Report::Missing(&BTreeMap::new());
    note(&live, &nothing);
    assert_eq!(live.lock().unwrap().status, status);
}

fn stripes(palette: Palette) -> Frame {
    let colors = palette.colors().len() as u32;
    let pixels = (0..90 * 40).map(|i| (i / 7 % colors) as u8).collect();
    Frame {
        width: 90,
        height: 40,
        palette,
        pixels,
    }
}

/// The colour of each pixel. Reading also proves the checksums.
fn colors(png: &[u8]) -> Vec<[u8; 3]> {
    let Ok(ImageSource::Bitmap(picture)) = ImageSource::from_bytes(png) else {
        panic!("no picture")
    };
    let (pixels, _) = picture.data().as_chunks::<4>();
    pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect()
}

/// The kinds and contents of the parts of a PNG file.
fn parts(mut png: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut parts = Vec::new();
    png = &png[8..];
    while let Some((length, rest)) = png.split_first_chunk::<4>() {
        let (part, rest) = rest.split_at(4 + u32::from_be_bytes(*length) as usize);
        let kind = String::from_utf8(part[..4].to_vec()).unwrap();
        parts.push((kind, part[4..].to_vec()));
        png = &rest[4..];
    }
    parts
}

#[test]
fn soft_inks_change_the_palette_only() {
    let soft = [
        [0x1e, 0x1f, 0x21],
        [0xe8, 0xe9, 0xe6],
        [0xde, 0xc7, 0x48],
        [0xb0, 0x44, 0x46],
        [0x40, 0x3e, 0x7a],
        [0x3e, 0x70, 0x54],
    ];
    for palette in [Palette::Spectra6, Palette::Mono] {
        let frame = stripes(palette);
        let pure = png(&frame);
        let mut softened = pure.clone();
        soften(&mut softened);

        let expected: Vec<_> = frame.pixels.iter().map(|&i| soft[usize::from(i)]).collect();
        assert!(colors(&softened) == expected, "{palette:?}");
        let (pure, softened) = (parts(&pure), parts(&softened));
        assert_eq!(pure.len(), softened.len());
        for ((kind, pure), (_, soft)) in pure.iter().zip(&softened) {
            assert_eq!(pure != soft, kind == "PLTE", "{kind}");
        }
    }
}

#[test]
fn what_is_no_picture_stays() {
    let picture = png(&stripes(Palette::Mono));
    for bytes in [&picture[..20], b"", b"nothing of the kind"] {
        let mut same = bytes.to_vec();
        soften(&mut same);
        assert_eq!(same, bytes);
    }
}

async fn ask(router: &Router, request: Request<Body>) -> Response {
    router.clone().oneshot(request).await.unwrap()
}

async fn get(router: &Router, path: &str) -> Vec<u8> {
    let request = Request::get(path).body(Body::empty()).unwrap();
    let answer = ask(router, request).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    body.into()
}

#[tokio::test]
async fn a_page_follows_the_panel() {
    let live = live();
    let inputs = Arc::new(Mutex::new(Vec::new()));
    let sent = inputs.clone();
    let send = move |input| sent.lock().unwrap().push(input);
    let phone = routes(live.clone(), Inks::Soft, send);
    let dev = routes(live.clone(), Inks::Pure, |_| {});

    let white = colors(&get(&phone, "/picture").await);
    assert_eq!(white.len(), 800 * 480);
    assert!(white.iter().all(|color| *color == [0xe8, 0xe9, 0xe6]));
    live.lock().unwrap().show(png(&stripes(Palette::Spectra6)));
    assert_eq!(get(&dev, "/picture").await, live.lock().unwrap().picture);
    assert_ne!(get(&phone, "/picture").await, live.lock().unwrap().picture);

    let status: Value = serde_json::from_slice(&get(&phone, "/status").await).unwrap();
    let expected = serde_json::to_value(&live.lock().unwrap().status).unwrap();
    assert_eq!(status, expected);
    assert_eq!(
        (&status["version"], &status["drawing"]),
        (&json!(1), &json!(null))
    );

    for (body, expected) in [
        (r#"{"command":"home"}"#, StatusCode::NO_CONTENT),
        (r#"{"command":"explode"}"#, StatusCode::BAD_REQUEST),
        (r#"{"switches":{}}"#, StatusCode::BAD_REQUEST),
    ] {
        let request = Request::post("/input").body(body.into()).unwrap();
        assert_eq!(ask(&phone, request).await.status(), expected, "{body}");
    }
    assert_eq!(*inputs.lock().unwrap(), [Input::Command(Command::Home)]);
}
