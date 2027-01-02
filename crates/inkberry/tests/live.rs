//! The panel on a page: what the loop reports, and how its picture is coloured.

mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use axum::response::Response;
use inkberry::display::{Display, png};
use inkberry::plugins;
use inkberry::problems::{Cause, Kind, Topic};
use inkberry::run::Report;
use inkberry::web::live::{Inks, Input, Live, Mirror, note, routes, soften};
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
    draw_with(live, page, line, Map::new());
}

fn draw_with(live: &Mutex<Live>, page: &Page, line: &[(&str, &str)], data: Map) {
    let plugin = plugins::open("weather").unwrap();
    let request = JobRequest {
        view: Some("days".to_owned()),
        line: pairs(line),
        data,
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
    let list = Report::List {
        by_hand: None,
        taken_over: None,
        waits: false,
        buttons,
    };
    note(live, &list);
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
        assert_eq!(live.view.as_deref(), Some("days"));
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

/// Without a panel no other picture comes.
#[test]
fn a_page_without_a_picture_has_the_shape_of_the_panel() {
    let size = |picture: &[u8]| {
        let side = |place: usize| u32::from_be_bytes(picture[place..][..4].try_into().unwrap());
        (side(16), side(20)) // where a PNG file has them
    };
    let live = live();
    let live = &mut *live.lock().unwrap();
    assert_eq!(size(&live.picture), (800, 480));
    live.renew(known()[0].panel(Turn::Right), Vec::new());
    assert_eq!(size(&live.picture), (480, 800));
    live.show(live.picture.clone());
    live.renew(known()[0].panel(Turn::None), Vec::new());
    assert_eq!(size(&live.picture), (480, 800), "this one is still there");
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
    let showing = |fast| Report::Showing {
        fast,
        is_own: false,
    };
    assert_eq!(drawing(showing(true)), fast);
    assert_eq!(drawing(shown()), None);
    assert_eq!(drawing(showing(false)), normal);
    assert_eq!(drawing(trouble(Topic::Clock, Some("not set"))), normal);
    assert_eq!(drawing(trouble(Topic::Panel, None)), normal);
    assert_eq!(drawing(trouble(Topic::Panel, Some("no answer"))), None);
}

#[test]
fn a_picture_has_the_code_until_another_one_is_there() {
    let live = live();
    let has_code = |report| {
        note(&live, &report);
        live.lock().unwrap().has_code
    };
    let showing = |is_own| Report::Showing {
        fast: false,
        is_own,
    };
    let shown = || Report::Shown {
        fast: false,
        took: Duration::ZERO,
    };
    let failed = || Report::Trouble {
        topic: Topic::Panel,
        cause: Some(Cause::new(Kind::Plain, "no answer")),
        kept: None,
    };
    assert!(!has_code(showing(false)));
    assert!(!has_code(shown()));
    assert!(has_code(showing(true)), "before the panel has drawn it");
    assert!(has_code(shown()));
    assert!(has_code(showing(false)), "the code still hangs there");
    assert!(has_code(failed()), "and now too");
    assert!(has_code(showing(false)));
    assert!(!has_code(shown()));
    // Nobody knows how much of Home the panel has drawn.
    assert!(has_code(showing(true)));
    assert!(has_code(failed()));
}

#[test]
fn a_page_knows_that_a_picture_is_on_its_way() {
    let live = live();
    assert!(!live.lock().unwrap().is_busy);
    for is_busy in [true, false] {
        note(&live, &Report::Busy(is_busy));
        assert_eq!(live.lock().unwrap().is_busy, is_busy);
    }
}

/// A page has the new picture while the panel still draws it, and the old one if that fails.
#[test]
fn the_picture_is_there_before_the_panel_has_drawn_it() {
    type Seen = Vec<(u64, Vec<u8>)>;
    struct Slow {
        live: Arc<Mutex<Live>>,
        seen: Arc<Mutex<Seen>>,
        result: Result<(), String>,
    }
    impl Display for Slow {
        fn show(&mut self, _: &Frame, _: Turn, _: bool) -> Result<(), String> {
            let live = self.live.lock().unwrap();
            let its = (live.status.version, live.picture.clone());
            self.seen.lock().unwrap().push(its);
            self.result.clone()
        }
    }
    let frame = stripes(Palette::Spectra6);
    for result in [Ok(()), Err("no answer".to_owned())] {
        let live = live();
        let old = live.lock().unwrap().picture.clone();
        let seen = Arc::default();
        let display = Slow {
            live: live.clone(),
            seen: Arc::clone(&seen),
            result: result.clone(),
        };
        let mut mirror = Mirror {
            display: Box::new(display),
            live: live.clone(),
        };
        assert_eq!(mirror.show(&frame, Turn::None, false), result);
        assert_eq!(*seen.lock().unwrap(), [(1, png(&frame))]);
        let live = live.lock().unwrap();
        let (version, picture) = match result {
            Ok(()) => (1, png(&frame)),
            Err(_) => (2, old),
        };
        assert_eq!(live.status.version, version);
        assert!(live.picture == picture);
    }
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
    let white = [0xe8, 0xe9, 0xe6];
    let six = [
        [0x2e, 0x21, 0x35],
        white,
        [0xf8, 0xe5, 0x01],
        [0xa3, 0x22, 0x18],
        [0x28, 0x5f, 0xb9],
        [0x3e, 0x76, 0x54],
    ];
    let two = [[0x1e, 0x1f, 0x21], white];
    for (palette, soft) in [(Palette::Spectra6, &six[..]), (Palette::Mono, &two)] {
        let frame = stripes(palette);
        let pure = png(&frame);
        let mut softened = pure.clone();
        soften(&mut softened, palette);

        let expected: Vec<_> = frame.pixels.iter().map(|&i| soft[usize::from(i)]).collect();
        assert!(colors(&softened) == expected, "{palette:?}");
        let (pure, softened) = (parts(&pure), parts(&softened));
        assert_eq!(pure.len(), softened.len());
        for ((kind, pure), (_, soft)) in pure.iter().zip(&softened) {
            assert_eq!(pure != soft, kind == "PLTE", "{kind}");
        }
    }
}

/// The dev page has pure colours otherwise.
#[test]
fn a_photo_has_the_inks_of_the_panel() {
    let live = live();
    let page = Page::Screen("weather".to_owned());
    let pure = png(&stripes(Palette::Spectra6));
    let mut soft = pure.clone();
    soften(&mut soft, Palette::Spectra6);
    let shown = |data: Value| {
        draw_with(&live, &page, &[], data.as_object().unwrap().clone());
        let mut live = live.lock().unwrap();
        live.show(pure.clone());
        live.picture.clone()
    };
    assert!(shown(json!({ "photos": { "name": "a.png" } })) == soft);
    assert!(shown(json!({})) == pure);
}

#[test]
fn what_is_no_picture_stays() {
    let picture = png(&stripes(Palette::Mono));
    for bytes in [&picture[..20], b"", b"nothing of the kind"] {
        let mut same = bytes.to_vec();
        soften(&mut same, Palette::Mono);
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
