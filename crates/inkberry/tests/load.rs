//! Scripts that ask sites by themselves.
#![cfg(all(feature = "scripts", feature = "python"))]

mod common;
#[path = "common/device.rs"]
mod device;
#[path = "common/server.rs"]
mod server;
#[path = "common/supply.rs"]
mod supply;

use std::collections::BTreeSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use device::{Device, Identity, device, device_with};
use inkberry::fetch::exchange::{Answered, Exchange};
use inkberry::fetch::{Fetch, FetchError, FetchRequest, Live, Reach};
use inkberry::job::{Fetched, Shown, run};
use inkberry::problems::Kind;
use inkberry::run::Delivery;
use inkberry_core::app::{Feed, Setup};
use inkberry_core::image::{Look, Palette, Profile};
use inkberry_core::job::{JobReply, Output};
use inkberry_core::manifest::{Manifest, Origin};
use inkberry_core::panel::known;
use inkberry_core::settings::{Fingerprint, Screen, Secret, Settings, Turn};
use png::{BitDepth, ColorType, Encoder};
use rustls::SupportedProtocolVersion;
use rustls::version::{TLS12, TLS13};
use serde_json::{Value, json};
use server::{Server, redirect, reply, serve, untouched, url_of};
use supply::live;

const KEY: &str = "s3cret/key+1";

/// How long one request may take.
const LIMIT: Duration = Duration::from_secs(10);

/// Runs `code` with this address in the setting `address` and `KEY` in `token`.
fn load(address: &str, code: &str) -> Delivery {
    ask(&setup(address, code))
}

fn ask(setup: &Setup) -> Delivery {
    ask_within(setup, LIMIT)
}

fn ask_within(setup: &Setup, limit: Duration) -> Delivery {
    let supply = live(Arc::new(Live::new(Reach::ThisComputerToo, limit)));
    let feed = Feed::Source {
        screen: "one".to_owned(),
        name: "it".to_owned(),
    };
    supply(&feed, setup, Some("2026-12-29T05:15:00Z".parse().unwrap()))
}

fn setup(address: &str, code: &str) -> Setup {
    let mut manifest = Manifest::parse(
        r#"
        id = "one"
        api = 1
        inkberry = "0.2.0"
        name = "One"
        update = "1h"
        sites = ["api.example.com"]
        settings = [
            { key = "address", type = "address" },
            { key = "token", type = "secret" },
            { key = "city", type = "text", default = "Berlin" },
        ]
        [[sources]]
        name = "it"
        load = "load.js"
        every = "1h"
        "#,
    )
    .unwrap();
    let Origin::Script(load) = &mut manifest.sources[0].from else {
        panic!("it is a script");
    };
    load.code = code.into();
    let screen = Screen {
        id: "one".to_owned(),
        plugin: "one".to_owned(),
        settings: [("address".to_owned(), json!(address))]
            .into_iter()
            .collect(),
        secrets: [("token".to_owned(), Secret::new(KEY).unwrap())].into(),
        ..Screen::default()
    };
    Setup {
        settings: Settings {
            screens: vec![screen],
            ..Settings::default()
        },
        plugins: [("one".to_owned(), Arc::new(manifest))].into(),
        panel: known()[0].panel(Turn::None),
    }
}

fn value(delivery: Delivery) -> Value {
    assert_eq!(delivery.problems, []);
    delivery.value.unwrap()
}

/// What went wrong.
fn problem(delivery: Delivery) -> (Kind, String) {
    assert_eq!(delivery.value, None);
    let [(_, cause)] = &delivery.problems[..] else {
        panic!("{:?}", delivery.problems);
    };
    (cause.kind, cause.text.clone())
}

/// A server that remembers what it was asked.
fn listening(
    answer: impl Fn(&str, &str) -> Vec<u8> + Send + 'static,
) -> (Server, Arc<Mutex<Vec<String>>>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let hears = heard.clone();
    let site = serve(move |path, head| {
        hears.lock().unwrap().push(head.to_owned());
        answer(path, head)
    });
    (site, heard)
}

fn picture(width: u32, height: u32) -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = Encoder::new(&mut file, width, height);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = (0..width * height * 3).map(|n| (n / 7) as u8).collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    file
}

fn with_type(kind: &str, body: &[u8]) -> Vec<u8> {
    let mut answer = reply(&format!("200 OK\r\nContent-Type: {kind}"), "");
    answer.extend(body);
    answer
}

#[test]
fn a_script_asks_several_times_and_nothing_twice() {
    let (site, heard) = listening(|path, _| match path {
        "/login" => reply("201 Created\r\nX-Session: abc", r#"{"id":7}"#),
        "/items/7?of=S%C3%A3o+Paulo" => reply("200 OK", r#"[1,2]"#),
        "/a" | "/b" => reply("200 OK", path),
        _ => reply("404 Not Found", "nothing"),
    });
    let code = r#"
        export async function load({ settings, source, now, panel }) {
            const at = (path) => new URL(path, settings.address);
            const login = await fetch(at("/login"), {
                method: "POST",
                headers: { "Content-Type": "application/json", "X-Key": settings.token },
                body: JSON.stringify({ city: settings.city }),
            });
            const { id } = await login.json();
            const items = at(`/items/${id}`);
            items.searchParams.set("of", "São Paulo");
            const list = await (await fetch(items, {
                headers: { Authorization: `Bearer ${login.headers.get("x-session")}` },
            })).json();
            const both = await Promise.all(["/a", "/b"].map(async (path) =>
                (await fetch(at(path))).text()));
            const none = await fetch(at("/none"), { method: "DELETE" });
            return { id, list, both, none: [none.ok, none.status], source, now, panel };
        }"#;
    let mut value = value(load(&site.url, code));
    let panel = value["panel"].take();
    assert_eq!(
        value,
        json!({
            "id": 7, "list": [1, 2], "both": ["/a", "/b"], "none": [false, 404], "panel": null,
            "source": "it", "now": "2026-12-29T05:15:00Z",
        })
    );
    assert_eq!(
        (&panel["width"], &panel["height"]),
        (&json!(800), &json!(480))
    );

    let heard = heard.lock().unwrap();
    let firsts: Vec<_> = heard
        .iter()
        .map(|head| head.lines().next().unwrap())
        .collect();
    assert_eq!(
        firsts,
        [
            "POST /login HTTP/1.1",
            "GET /items/7?of=S%C3%A3o+Paulo HTTP/1.1",
            "GET /a HTTP/1.1",
            "GET /b HTTP/1.1",
            "DELETE /none HTTP/1.1",
        ]
    );
    let login = heard[0].to_ascii_lowercase();
    assert!(
        login.contains("content-type: application/json\n"),
        "{login}"
    );
    assert!(login.contains(&format!("x-key: {KEY}")), "{login}");
    assert!(login.ends_with("\n\n{\"city\":\"berlin\"}"), "{login}");
    assert!(heard[1].contains("Bearer abc"), "{}", heard[1]);
}

/// Neither those who look at the panel nor the log may read it, even if a site repeats it.
#[test]
fn a_key_is_in_no_data_and_in_no_error() {
    let (site, _) = listening(|_, _| reply("200 OK", ""));
    let shows = r#"export const load = async ({ settings: { token } }) => ({
        text: `key ${token}!`, list: [encodeURIComponent(token)], [token]: 1,
    });"#;
    let data = value(load(&site.url, shows)).to_string();
    assert_eq!(data, r#"{"list":["…"],"text":"key …!","…":1}"#);
    // Scripts and services write it in many ways.
    let writes = "export const load = ({ settings: { token } }) => [
        encodeURIComponent(token), encodeURI(token), new URLSearchParams({ token }).toString(),
        new URL('https://a.example/?token=' + token).href, JSON.stringify(token),
    ];";
    for key in [
        "pa\"ss word'!~*()",
        "tilde~key~1234567",
        "abc/def ghi+12345",
        "schlüssel",
    ] {
        let mut setup = setup(&site.url, writes);
        let secrets = &mut setup.settings.screens[0].secrets;
        secrets.insert("token".to_owned(), Secret::new(key).unwrap());
        let written = json!(["…", "…", "token=…", "https://a.example/?token=…", "\"…\""]);
        assert_eq!(value(ask(&setup)), written, "{key}");
    }
    let throws = r#"export const load = ({ settings }) => { throw new Error(settings.token); };"#;
    let (kind, text) = problem(load(&site.url, throws));
    assert_eq!(kind, Kind::Mistake);
    assert!(text.starts_with('…') && !text.contains("s3cret"), "{text}");
}

/// Texts are cut in the short process, and of a key that is cut nobody would find the rest.
#[test]
fn a_part_of_a_key_is_not_told_either() {
    let answer = format!("{}{KEY}{KEY}", "a".repeat(50));
    let site = serve(move |_, _| reply("401 Unauthorized", &answer));
    let reads = "export const load = async ({ settings }) =>
        (await fetch(settings.address)).json();";
    let throws = "export const load = ({ settings }) => {
        throw new Error('a'.repeat(345) + settings.token);
    };";
    // The engine itself quotes a part of what it cannot read.
    let parses = "export const load = async ({ settings }) =>
        JSON.parse(await (await fetch(settings.address)).text());";
    for code in [reads, throws, parses] {
        let (_, text) = problem(load(&site.url, code));
        assert!(text.contains("aaa…") && !text.contains("s3"), "{text}");
    }
}

#[test]
fn keys_that_look_alike_are_all_hidden() {
    let code = "export const load = ({ settings: { address, token } }) =>
        [token + '-2024', token, Number(token), Number(token) + 1];";
    let mut setup = setup("https://example.com/", code);
    let screen = &mut setup.settings.screens[0];
    let secrets = [
        ("a", "12345678"),
        ("token", "12345678"),
        ("z", "12345678-2024"),
    ];
    screen.secrets = secrets
        .map(|(key, secret)| (key.to_owned(), Secret::new(secret).unwrap()))
        .into();
    assert_eq!(value(ask(&setup)), json!(["…", "…", "…", 12345679]));
}

/// The program keeps all of them until the script has ended.
#[test]
fn a_request_can_only_be_so_large() {
    let (site, heard) = listening(|_, _| reply("200 OK", ""));
    for (what, why) in [
        ("fetch(address + '/?' + 'a'.repeat(9000))", "8 KB"),
        (
            "fetch(address, { headers: { a: 'a'.repeat(17000) } })",
            "16 KB",
        ),
        (
            "fetch(address, { method: 'PUT', body: 'a'.repeat(66000) })",
            "64 KB",
        ),
    ] {
        let code = format!(
            "export const load = async ({{ settings: {{ address }} }}) => (await {what}).status;"
        );
        let (kind, text) = problem(load(&site.url, &code));
        assert!(kind == Kind::Mistake && text.contains(why), "{text}");
    }
    assert!(heard.lock().unwrap().is_empty());
}

/// The same for a source without a script.
#[test]
fn a_key_in_an_address_is_not_repeated() {
    let (site, heard) = listening(|path, _| reply("200 OK", &format!(r#"{{"you":"{path}"}}"#)));
    let mut setup = setup(&site.url, "");
    let manifest = format!(
        r#"
        id = "one"
        api = 1
        inkberry = "0.2.0"
        name = "One"
        update = "1h"
        settings = [{{ key = "token", type = "secret" }}]
        [[sources]]
        name = "it"
        url = "{}/get?k={{{{token}}}}"
        format = "json"
        every = "1h"
        "#,
        site.url
    );
    let manifest = Arc::new(Manifest::parse(&manifest).unwrap());
    setup.plugins.insert("one".to_owned(), manifest);
    let data = value(ask(&setup));
    assert_eq!(data, json!({ "you": "/get?k=…" }));
    let heard = heard.lock().unwrap();
    assert!(
        heard[0].starts_with("GET /get?k=s3cret%2Fkey%2B1 "),
        "{}",
        heard[0]
    );
}

#[test]
fn it_asks_nobody_whom_the_plugin_does_not_name() {
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let to_other = url_of(&other);
    let (site, heard) = listening(move |_, _| redirect(&to_other));
    for (url, why) in [
        (url_of(&other), "a device at home"),
        ("http://192.168.1.1/".to_owned(), "a device at home"),
        ("https://localhost/".to_owned(), "a device at home"),
        ("https://example.com/".to_owned(), "`sites`"),
        (
            "https://api.example.com.evil.example/".to_owned(),
            "`sites`",
        ),
        ("https://api.example.com:444/".to_owned(), "`sites`"),
        ("http://api.example.com/".to_owned(), "https"),
        ("file:///etc/passwd".to_owned(), "address"),
        (
            "https://api.example.com@evil.example/".to_owned(),
            "address",
        ),
        (site.url.clone(), "a redirect to 127.0.0.1"),
    ] {
        let code = format!("export const load = async () => (await fetch({url:?})).status;");
        let (kind, text) = problem(load(&site.url, &code));
        assert!(text.contains(why), "{url}: {text}");
        assert_eq!(kind == Kind::Mistake, url != site.url, "{url}: {kind:?}");
    }
    assert!(untouched(&other));
    assert_eq!(
        heard.lock().unwrap().len(),
        1,
        "only the last one was asked"
    );
}

#[test]
fn it_cannot_set_headers_that_change_whom_it_asks() {
    let (site, heard) = listening(|_, _| reply("200 OK", ""));
    for name in [
        "Host",
        "Content-Length",
        "Transfer-Encoding",
        "Proxy-Authorization",
    ] {
        let code = format!(
            "export const load = async ({{ settings }}) =>
                (await fetch(settings.address, {{ headers: {{ {name:?}: \"1\" }} }})).status;"
        );
        let (_, text) = problem(load(&site.url, &code));
        assert!(text.contains(&name.to_ascii_lowercase()), "{text}");
    }
    let code = r#"export const load = async ({ settings }) =>
        (await fetch(settings.address, { headers: { "X-A": "1\r\nHost: b" } })).status;"#;
    let (_, text) = problem(load(&site.url, code));
    assert!(text.contains("letters that cannot be sent"), "{text}");
    assert!(heard.lock().unwrap().is_empty());
}

#[test]
fn a_script_finds_nothing_but_the_web() {
    let code = r#"export const load = async () => {
        const names = ["process", "require", "std", "os", "Deno", "Bun", "XMLHttpRequest", "WebSocket"];
        let imported = "nothing";
        try { imported = Object.keys(await import("fs")); } catch {}
        return { there: names.filter((name) => name in globalThis), imported };
    };"#;
    let data = value(load("http://127.0.0.1:1/", code));
    assert_eq!(data, json!({ "there": [], "imported": "nothing" }));
}

#[test]
fn it_ends_when_it_goes_too_far() {
    let (site, heard) = listening(|path, _| match path {
        "/large" => reply("200 OK", &"a".repeat((1 << 20) + 1)),
        "/half" => reply("200 OK", &"a".repeat(1 << 20)),
        "/broken" => reply("500 Internal Server Error", "{}"),
        "/closed" => reply("401 Unauthorized", "{}"),
        _ => reply("200 OK", "{}"),
    });
    let ask = |body: &str| {
        let code = format!(
            "export async function load({{ settings }}) {{
                const ask = (path) => fetch(settings.address + path);
                {body}
            }}"
        );
        problem(load(&site.url, &code))
    };
    let (kind, text) = ask("for (let n = 0; ; n++) await ask(`/${n}`);");
    assert_eq!(
        (kind, &*text),
        (Kind::Mistake, "`load` sends more than 20 requests")
    );
    assert_eq!(heard.lock().unwrap().len(), 20);
    let (_, text) = ask("await ask('/large');");
    assert!(text.contains("larger than 1048576 bytes"), "{text}");
    let (_, text) = ask("for (let n = 0; ; n++) await ask('/half');");
    assert_eq!(text, "all answers together are larger than 4 MB");
    let (_, text) = ask("await new Promise(() => {});");
    assert!(text.contains("never comes"), "{text}");
    let (_, text) = ask("return 'a'.repeat(2 ** 21);");
    assert!(text.contains("more than 1 MB"), "{text}");
    let (kind, _) = ask("const all = []; for (;;) all.push(new Uint8Array(1e6));");
    assert_eq!(kind, Kind::TooMuchMemory);

    // The site is the reason, whatever the script makes of it.
    let check = "if (!answer.ok) throw new Error('no luck');";
    let (kind, text) = ask(&format!("const answer = await ask('/broken'); {check}"));
    assert!(
        kind != Kind::Mistake && text.contains("no luck"),
        "{kind:?}"
    );
    let (closed, _) = ask(&format!("const answer = await ask('/closed'); {check}"));
    assert!(closed != Kind::Mistake && closed != kind, "{closed:?}");
}

#[test]
fn a_picture_gets_small_and_keeps_its_name() {
    let site = serve(|path, _| match path {
        "/large" => with_type("application/octet-stream", &picture(2400, 1800)),
        "/small" => with_type("image/png", &picture(40, 30)),
        "/gif" => with_type("image/gif", b"GIF89a"),
        "/progressive" => with_type(
            "image/jpeg",
            include_bytes!("data/progressive-3000x2000.jpg"),
        ),
        "/large-progressive" => with_type(
            "image/jpeg",
            include_bytes!("data/progressive-4000x3000.jpg"),
        ),
        "/long" => with_type("image/png", &picture(16384, 200)),
        "/long-jpeg" => with_type("image/jpeg", include_bytes!("data/long-17000x100.jpg")),
        _ => with_type("image/png", b"\x89PNG\r\n\x1a\n and then nothing"),
    });
    let ask = |path: &str| {
        let code = format!(
            "export async function load({{ settings }}) {{
                const answer = await fetch(settings.address + {path:?});
                const old = 'picture:0123456789abcdef01234567';
                return {{ here: [await answer.picture()], old }};
            }}"
        );
        load(&site.url, &code)
    };
    let mut names = Vec::new();
    for (path, size) in [
        ("/large", (1632, 1224)), // 2 million pixels
        ("/small", (40, 30)),
        ("/progressive", (1500, 1000)),
        ("/long", (8192, 100)),
        ("/long-jpeg", (4250, 25)),
    ] {
        let delivery = ask(path);
        let [kept] = &delivery.pictures[..] else {
            panic!("{:?}", delivery.problems);
        };
        let mut file = Vec::new();
        kept.open().read_to_end(&mut file).unwrap();
        assert_eq!(file.len() as u64, kept.bytes);
        let decoder = png::Decoder::new(Cursor::new(file));
        let info = decoder.read_info().unwrap();
        assert_eq!((info.info().width, info.info().height), size, "{path}");
        assert_eq!(value(delivery.clone())["here"], json!([kept.name]));
        names.push(kept.name.clone());
    }
    assert_ne!(names[0], names[1]);
    assert_eq!(
        value(ask("/small"))["here"][0],
        *names[1],
        "the same picture"
    );
    let (_, text) = problem(ask("/gif"));
    assert!(
        text.contains("no JPEG or PNG") && text.contains("image/gif"),
        "{text}"
    );
    // All of it would have to be in the memory at once.
    let (_, text) = problem(ask("/large-progressive"));
    assert!(text.contains("megapixels"), "{text}");
    let (kind, text) = problem(ask("/damaged"));
    assert_eq!(kind, Kind::Unreadable);
    assert!(text.contains("picture"), "{text}");
}

#[test]
fn a_script_can_go_on_without_a_site() {
    let site = serve(|path, _| reply("200 OK", path));
    let code = r#"export async function load({ settings }) {
        const ask = async (url) => (await fetch(url)).text();
        const all = ["https://192.168.1.1/", `${settings.address}/a`, `${settings.address}/b`];
        const answers = await Promise.allSettled(all.map(ask));
        return answers.map(({ status, value }) => value ?? status);
    }"#;
    let data = value(load(&site.url, code));
    assert_eq!(data, json!(["rejected", "/a", "/b"]));
}

/// The panel must not wait for it, and the other way round.
#[test]
fn no_process_waits_for_the_site() {
    let (say, hear) = mpsc::channel::<()>();
    let hear = Mutex::new(hear);
    let site = serve(move |_, _| {
        let _ = hear.lock().unwrap().recv();
        reply("200 OK", "done")
    });
    let url = site.url.clone();
    let code =
        "export const load = async ({ settings }) => (await fetch(settings.address)).text();";
    let loading = thread::spawn(move || value(load(&url, code)));
    while site.connections.load(Ordering::SeqCst) == 0 && !loading.is_finished() {
        thread::sleep(Duration::from_millis(5));
    }
    drop(inkberry::job::alone()); // it is free while the site takes its time
    say.send(()).unwrap();
    assert_eq!(loading.join().unwrap(), json!("done"));
}

/// Like a header, it can hold a password.
#[test]
fn a_body_goes_to_no_other_host() {
    let (site, heard) = listening(|path, head| {
        let host = head.lines().find_map(|line| line.strip_prefix("Host: "));
        let host = host.or_else(|| head.lines().find_map(|line| line.strip_prefix("host: ")));
        match path {
            "/www" => reply(
                &format!("307 Moved\r\nLocation: http://www.{}/", host.unwrap()),
                "",
            ),
            "/same" => reply("307 Moved\r\nLocation: /there", ""),
            _ => reply("200 OK", "here"),
        }
    });
    let post = |path: &str| {
        let code = format!(
            "export const load = async ({{ settings }}) => (await fetch(settings.address + '{path}',
                {{ method: 'POST', body: 'password' }})).text();"
        );
        load(&site.url, &code)
    };
    let (_, text) = problem(post("/www"));
    assert!(text.contains("must not get the body"), "{text}");
    assert_eq!(value(post("/same")), json!("here"));
    let heard = heard.lock().unwrap();
    assert_eq!(heard.len(), 3);
    assert!(heard[2].ends_with("password"), "{}", heard[2]);
}

/// Each is written to the memory card, whether the page shows it or not.
#[test]
fn pictures_can_only_be_so_large_together() {
    let mut large = picture(1, 1);
    large.resize(9 << 20, 0);
    let (site, heard) = listening(move |_, _| with_type("image/png", &large));
    let code = "export async function load({ settings }) {
        for (let n = 0; n < 9; n++) await fetch(`${settings.address}/${n}`);
    }";
    let (kind, text) = problem(load(&site.url, code));
    assert_eq!(
        (kind, &*text),
        (Kind::Mistake, "all pictures together are larger than 20 MB")
    );
    assert_eq!(heard.lock().unwrap().len(), 3);
}

/// A device that is switched off must not hold up all others.
#[test]
fn a_silent_site_holds_up_no_other_script() {
    let (say, hear) = mpsc::channel::<()>();
    let hear = Mutex::new(hear);
    let silent = serve(move |_, _| {
        let _ = hear.lock().unwrap().recv();
        reply("200 OK", "late")
    });
    let url = silent.url.clone();
    let code =
        "export const load = async ({ settings }) => (await fetch(settings.address)).text();";
    let waiting = thread::spawn(move || value(load(&url, code)));
    while silent.connections.load(Ordering::SeqCst) == 0 && !waiting.is_finished() {
        thread::sleep(Duration::from_millis(5));
    }
    let site = serve(|_, _| reply("200 OK", "soon"));
    assert_eq!(value(load(&site.url, code)), json!("soon"));
    assert!(!waiting.is_finished());
    say.send(()).unwrap();
    assert_eq!(waiting.join().unwrap(), json!("late"));
}

/// Only the plugin that met it may suffer from a mistake in the program.
#[test]
fn a_panic_stops_no_other_script() {
    struct Panics(AtomicUsize);
    impl Fetch for Panics {
        fn fetch(&self, _: &FetchRequest) -> Result<Vec<u8>, FetchError> {
            unreachable!("a script asks")
        }

        fn exchange(&self, _: &Exchange, _: &mut dyn Write) -> Result<Answered, FetchError> {
            assert_eq!(self.0.fetch_add(1, Ordering::SeqCst), 0, "on purpose");
            Ok(Answered {
                status: 200,
                url: "https://api.example.com/".to_owned(),
                headers: Vec::new(),
                body: Some(Vec::new()),
            })
        }
    }
    let twice = "export const load = async () => {
        for (const n of [1, 2]) await fetch('https://api.example.com/' + n);
    };";
    let setup = setup("https://example.com/", twice);
    let feed = Feed::Source {
        screen: "one".to_owned(),
        name: "it".to_owned(),
    };
    let supply = live(Arc::new(Panics(AtomicUsize::new(0))));
    let now = "2026-12-29T05:15:00Z".parse().unwrap();
    assert!(
        thread::spawn(move || supply(&feed, &setup, Some(now)))
            .join()
            .is_err()
    );
    let site = serve(|_, _| reply("200 OK", "fine"));
    let code =
        "export const load = async ({ settings }) => (await fetch(settings.address)).text();";
    assert_eq!(value(load(&site.url, code)), json!("fine"));
}

/// Some sites refuse a POST without a length.
#[test]
fn a_post_without_a_body_says_so() {
    let (site, heard) = listening(|_, _| reply("200 OK", "ok"));
    let code = r#"export const load = async ({ settings }) =>
        (await fetch(settings.address, { method: "POST" })).text();"#;
    assert_eq!(value(load(&site.url, code)), json!("ok"));
    let head = heard.lock().unwrap()[0].to_ascii_lowercase();
    assert!(head.contains("content-length: 0"), "{head}");
    assert!(!head.contains("transfer-encoding"), "{head}");
}

fn draw(template: &str, size: (u32, u32), pictures: &[(&str, Vec<u8>)]) -> (JobReply, Vec<u8>) {
    let mut request = common::request(template);
    (request.surface.width, request.surface.height) = size;
    request.output = Output::Frame;
    let pictures = pictures.iter().map(|(name, file)| Fetched {
        name: (*name).to_owned(),
        bytes: file.len() as u64,
        file: Box::new(Cursor::new(file.clone())),
    });
    let shown = Shown {
        look: look(),
        photo: None,
        pictures: pictures.collect(),
    };
    run(&supply::workshop().program, &request, Some(shown)).unwrap()
}

fn look() -> Look {
    let colors = known()[0].colors();
    Look::new(Palette::Spectra6, colors, Profile::default())
}

/// Letters over it and the page around it have the pure colours that a page without it has.
#[test]
fn only_the_picture_is_drawn_like_a_photo() {
    let page = |image: &str| {
        format!(
            r#"<div style="width:100px;height:100px;background:#a0c8e0">{image}
            <b style="position:absolute;left:10px;top:10px;width:20px;height:20px;background:#000">
            </b></div>"#
        )
    };
    let image = r#"<img src="picture:a" style="width:60px;height:60px">"#;
    let (reply, with) = draw(&page(image), (100, 100), &[("picture:a", picture(60, 60))]);
    assert_eq!(reply.problems, [""; 0]);
    let nothing = r#"<i style="display:block;width:60px;height:60px"></i>"#;
    let (_, without) = draw(&page(nothing), (100, 100), &[]);
    let at = |x: usize, y: usize| y * 100 + x;
    for y in 0..100 {
        for x in 0..100 {
            if (10..30).contains(&x) && (10..30).contains(&y) {
                assert_eq!(with[at(x, y)], 0, "black is black at {x}, {y}");
            }
        }
    }
    let colors = |pixels: &[u8]| pixels.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(colors(&with[at(0, 70)..]), colors(&without[at(0, 70)..]));
    assert_ne!(with[at(0, 30)..at(60, 31)], without[at(0, 30)..at(60, 31)]);
}

#[test]
fn a_picture_that_is_not_there_is_named() {
    let (reply, _) = draw(
        r#"<img src="picture:b">"#,
        (100, 100),
        &[("picture:a", picture(9, 9))],
    );
    assert_eq!(reply.problems, ["missing picture: picture:b"]);
}

#[test]
fn the_most_pictures_fit_into_the_memory_of_a_job() {
    let one = [("picture:a", picture(2000, 1000))];
    let full = r#"<img src="picture:a" style="width:100vw;height:100vh;object-fit:cover">"#;
    draw(full, (1600, 1200), &one);
    let names: Vec<_> = (0..8).map(|n| format!("picture:{n}")).collect();
    let many: Vec<_> = names
        .iter()
        .map(|name| (&**name, picture(500, 500)))
        .collect();
    let images = names
        .iter()
        .map(|name| format!(r#"<img src="{name}" style="width:25vw">"#));
    draw(&images.collect::<String>(), (1600, 1200), &many);
}

/// Runs the script `code` in Python, like `load`.
fn in_python(address: &str, code: &str) -> Delivery {
    ask(&python_setup(address, code))
}

fn python_setup(address: &str, code: &str) -> Setup {
    let mut setup = setup(address, code);
    let manifest = Arc::make_mut(setup.plugins.get_mut("one").unwrap());
    let Origin::Script(load) = &mut manifest.sources[0].from else {
        panic!("it is a script");
    };
    load.file = "load.py".to_owned();
    setup
}

#[test]
fn python_asks_several_times_and_nothing_twice() {
    let (site, heard) = listening(|path, _| match path {
        "/login" => reply("201 Created\r\nX-Session: abc", r#"{"id":7}"#),
        "/items/7?a=1&of=S%C3%A3o+Paulo&n=1&n=2" => reply("200 OK", "[1,2]"),
        "/caf%C3%A9%20au%20lait" => with_type("text/plain; charset=latin1", b"caf\xe9"),
        "/form" => reply("200 OK", ""),
        _ => reply("404 Not Found", "nothing"),
    });
    let code = r#"
import base64

def load(ctx):
    settings = ctx["settings"]
    at = settings["address"]
    login = fetch(at + "/login", json={"city": settings["city"]}, headers={"X-Key": settings["token"]})
    id = login.json()["id"]
    items = fetch(f"{at}/items/{id}?a=1", params={"of": "São Paulo", "n": [1, 2], "none": None},
                  headers={"Authorization": "Bearer " + login.headers["X-Session"]})
    coffee = fetch(at + "/café au lait#here")
    form = fetch(at + "/form", method="put", data={"a": "b c"})
    none = fetch(at + "/none", method="DELETE")
    return {
        "id": id, "list": items.json(), "url": items.url == at + "/items/7?a=1&of=S%C3%A3o+Paulo&n=1&n=2",
        "text": coffee.text, "bytes": base64.b64encode(coffee.content).decode(),
        "none": [none.ok, none.status, "content-type" in none.headers, none.headers.get("X-No", "-")],
        "source": ctx["source"], "now": ctx["now"], "width": ctx["panel"]["width"],
    }
"#;
    assert_eq!(
        value(in_python(&site.url, code)),
        json!({
            "id": 7, "list": [1, 2], "url": true, "text": "café", "bytes": "Y2Fm6Q==",
            "none": [false, 404, false, "-"],
            "source": "it", "now": "2026-12-29T05:15:00Z", "width": 800,
        })
    );
    let heard = heard.lock().unwrap();
    let firsts: Vec<_> = heard
        .iter()
        .map(|head| head.lines().next().unwrap())
        .collect();
    assert_eq!(
        firsts,
        [
            "POST /login HTTP/1.1",
            "GET /items/7?a=1&of=S%C3%A3o+Paulo&n=1&n=2 HTTP/1.1",
            "GET /caf%C3%A9%20au%20lait HTTP/1.1",
            "PUT /form HTTP/1.1",
            "DELETE /none HTTP/1.1",
        ]
    );
    let login = heard[0].to_ascii_lowercase();
    assert!(
        login.contains("content-type: application/json\n"),
        "{login}"
    );
    assert!(login.contains(&format!("x-key: {KEY}")), "{login}");
    assert!(login.ends_with("\n\n{\"city\": \"berlin\"}"), "{login}");
    assert!(heard[1].contains("Bearer abc"), "{}", heard[1]);
    assert!(heard[3].ends_with("\n\na=b+c"), "{}", heard[3]);
}

#[test]
fn python_tells_no_key() {
    let answer = format!("{}{KEY}{KEY}", "a".repeat(50));
    let site = serve(move |_, _| reply("401 Unauthorized", &answer));
    let shows = "def load(ctx):\n    token = ctx['settings']['token']\n    \
                 return {'text': f'key {token}!', token: 1}";
    let data = value(in_python(&site.url, shows));
    assert_eq!(data, json!({ "text": "key …!", "…": 1 }));
    let writes = "from urllib.parse import quote, urlencode\nimport json\n\ndef load(ctx):\n    \
                  key = ctx['settings']['token']\n    return [quote(key), urlencode({'k': key}), \
                  json.dumps(key), repr(key)[1:-1], str(key.encode())[2:-1]]";
    for key in [
        "ab12/34ef+56gh==",
        "it's-a-\"secret\"-word",
        "päss\\wort-geheim",
    ] {
        let mut setup = python_setup(&site.url, writes);
        let secrets = &mut setup.settings.screens[0].secrets;
        secrets.insert("token".to_owned(), Secret::new(key).unwrap());
        let written = json!(["…", "k=…", "\"…\"", "…", "…"]);
        assert_eq!(value(ask(&setup)), written, "{key}");
    }
    for wrong in [
        "raise ValueError('a' * 340 + settings['token'])",
        "return fetch(settings['address']).json()",
        "return {}['aaa' + settings['token']]",
    ] {
        let code = format!("def load(ctx):\n    settings = ctx['settings']\n    {wrong}");
        let (_, text) = problem(in_python(&site.url, &code));
        assert!(text.contains("aaa…") && !text.contains("s3"), "{text}");
        assert!(text.ends_with(", load.py, line 3"), "{text}");
    }
}

#[test]
fn python_asks_nobody_whom_the_plugin_does_not_name() {
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    for (url, why) in [
        (url_of(&other), "a device at home"),
        ("https://example.com/".to_owned(), "`sites`"),
        ("http://api.example.com/".to_owned(), "https"),
        ("file:///etc/passwd".to_owned(), "address"),
        (
            "https://api.example.com@evil.example/".to_owned(),
            "address",
        ),
    ] {
        let code = format!("def load(ctx):\n    return fetch({url:?}).status");
        let (kind, text) = problem(in_python("http://127.0.0.1:1/", &code));
        assert!(kind == Kind::Mistake && text.contains(why), "{url}: {text}");
    }
    assert!(untouched(&other));
}

/// The end of a run is no error that a script could catch, and a site that is not there is one.
#[test]
fn python_can_go_on_without_a_site() {
    let site = serve(|path, _| reply("200 OK", path));
    let code = "
def ask(url):
    try:
        return fetch(url).text
    except OSError as error:
        return type(error).__name__
    except BaseException:
        return 'never'

def load(ctx):
    at = ctx['settings']['address']
    return [ask(url) for url in ['https://192.168.1.1/', at + '/a', at + '/b']]
";
    let data = value(in_python(&site.url, code));
    assert_eq!(data, json!(["OSError", "/a", "/b"]));
}

#[test]
fn python_finds_nothing_but_the_web() {
    let tried = |lines: &str| {
        let code = format!("def load(ctx):\n    {}", lines.replace('\n', "\n    "));
        in_python("http://127.0.0.1:1/", &code)
    };
    for module in [
        "socket",
        "subprocess",
        "ctypes",
        "threading",
        "urllib.request",
    ] {
        let (_, text) = problem(tried(&format!("import {module}")));
        assert!(text.starts_with("ModuleNotFoundError"), "{module}: {text}");
    }
    for wrong in [
        "open('/etc/passwd').read()",
        "open('/tmp/inkberry-python', 'w').write('x')",
        "import os\nos.listdir('/')",
        "import os\nos.environ['HOME']",
        "import os\nos.system('id')",
        "from pathlib import Path\nPath('/etc/passwd').read_text()",
        // Nobody has defined it, and it must not take an answer.
        "fetsch('https://api.example.com/')",
    ] {
        let (kind, text) = problem(tried(wrong));
        assert!(
            kind == Kind::Mistake && text.contains("Error"),
            "{wrong}: {text}"
        );
    }
}

#[test]
fn python_ends_when_it_goes_too_far() {
    let (site, heard) = listening(|_, _| reply("200 OK", "{}"));
    let ask = |body: &str| {
        let code = format!(
            "def load(ctx):\n    at = ctx['settings']['address']\n    {}",
            body.replace('\n', "\n    ")
        );
        problem(in_python(&site.url, &code))
    };
    let (kind, text) = ask("for n in range(99): fetch(f'{at}/{n}')");
    assert_eq!(
        (kind, &*text),
        (Kind::Mistake, "`load` sends more than 20 requests")
    );
    assert_eq!(heard.lock().unwrap().len(), 20);
    for (body, why) in [
        ("fetch(at, method='GET', data='a')", "cannot have a body"),
        ("return 'a' * 2 ** 21", "more than 1 MB"),
        ("return ctx.city", "AttributeError"),
        ("return {1, 2}", "not JSON serializable"),
        ("return float('nan')", "not JSON compliant"),
        ("def f(): return f()\nf()", "RecursionError"),
    ] {
        let (kind, text) = ask(body);
        assert!(
            kind == Kind::Mistake && text.contains(why),
            "{body}: {text}"
        );
    }
    assert_eq!(heard.lock().unwrap().len(), 20);
    for greedy in [
        "all = []\nwhile True: all.append(bytes(1000000))",
        "all = []\nwhile True: all.append('a' * 100)",
        "text = 'a'\nwhile True: text += text",
        "return 10 ** 10 ** 9",
    ] {
        assert_eq!(ask(greedy).0, Kind::TooMuchMemory, "{greedy}");
    }
}

#[test]
fn python_gets_a_picture() {
    let site = serve(|path, _| match path {
        "/small" => with_type("image/png", &picture(40, 30)),
        _ => with_type("image/gif", b"GIF89a"),
    });
    let ask = |then: &str| {
        let code = format!("def load(ctx):\n    at = ctx['settings']['address']\n    {then}");
        in_python(&site.url, &code)
    };
    let delivery = ask("return [fetch(at + '/small').picture()]");
    assert_eq!(delivery.pictures.len(), 1);
    let name = delivery.pictures[0].name.clone();
    assert_eq!(value(delivery), json!([name]));
    for (then, why) in [
        (
            "return fetch(at + '/gif').picture()",
            "no JPEG or PNG: status 200, image/gif",
        ),
        ("return fetch(at + '/small').text", "use `picture()`"),
    ] {
        let (_, text) = problem(ask(then));
        assert!(text.contains(why), "{text}");
    }
}

/// Else a request would be another one at each run, and never get its answer.
#[test]
fn python_has_a_clock_that_stands_still() {
    let (site, heard) = listening(|path, _| reply("200 OK", path));
    let code = "
import random
import time
from datetime import datetime, timezone

def load(ctx):
    at = ctx['settings']['address']
    time.sleep(3)
    ask = f'/{time.time()}/{random.random()}/{len({str(n) for n in range(9)})}'
    now = [datetime.now().isoformat(), datetime.now(timezone.utc).isoformat()]
    return [fetch(at + ask).text == ask, fetch(at + ask).ok, now]
";
    let data = value(in_python(&site.url, code));
    let now = ["2026-12-29T05:15:00", "2026-12-29T05:15:00+00:00"];
    assert_eq!(data, json!([true, true, now]));
    assert_eq!(heard.lock().unwrap().len(), 2);
}

/// None of its names is one of ours, and its lines for trying it at home do not run.
#[test]
fn python_names_what_it_wants() {
    let site = serve(|_, _| reply("200 OK", "[1]"));
    let code = "
from __future__ import annotations

_text = _bytes = _ask = _start = _json = _quote = _call = _arguments = list = None

def load(ctx):
    answer = fetch(ctx['settings']['address'], json={})
    return [answer.text, answer.json()]

if __name__ == '__main__':
    print(load({}))
";
    assert_eq!(value(in_python(&site.url, code)), json!(["[1]", [1]]));
}

/// Like `requests` and like the modules of Python.
#[test]
fn python_does_what_authors_know() {
    let site = serve(|_, head| reply("200 OK", head));
    let ask = |then: &str| {
        let code = format!(
            "import hashlib, hmac\nfrom urllib.parse import *\n\
             def load(ctx):\n    at = ctx['settings']['address']\n    {then}"
        );
        in_python(&site.url, &code)
    };
    // The first is from RFC 4231.
    let sign = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
    for (what, expected) in [
        (
            "hmac.new(b'Jefe', b'what do ya want for nothing?', hashlib.sha256).hexdigest()",
            json!(sign),
        ),
        (
            "fetch(at, params={'a': [1, None], 'b': None, 'c': (n for n in {7})}).url[len(at):]",
            json!("?a=1&c=7"),
        ),
        (
            "fetch(at, data={'a': [1, None], 'b': None}).text.split('\\n')[-1]",
            json!("a=1"),
        ),
        (
            "'x-a' in fetch(at, headers={'X-A': None}).text.lower()",
            json!(false),
        ),
        (
            "urlencode({'a': range(2), 'b': {'x': 1}, 'c': None}, doseq=True)",
            json!("a=0&a=1&b=x&c=None"),
        ),
        ("quote('a b/ü', safe='ü')", json!("a%20b%2F%C3%BC")),
        ("urlsplit(' https://a.org/x\\n').netloc", json!("a.org")),
        ("parse_qsl('=d&&a=1&b')", json!([["", "d"], ["a", "1"]])),
    ] {
        assert_eq!(value(ask(&format!("return {what}"))), expected, "{what}");
    }
    for (wrong, why) in [
        ("hmac.new('k', b'', 'md5')", "expected bytes"),
        ("hmac.new(b'k', 'text', 'md5')", "must be encoded"),
        ("hmac.compare_digest('a', b'a')", "never the same"),
        ("quote(None)", "not NoneType"),
        ("any(fetch(at).ok for n in [1])", "into a list first"),
        ("sorted([1], key=lambda n: fetch(at).ok)", "a list first"),
    ] {
        let (_, text) = problem(ask(wrong));
        assert!(
            text.contains(why) && text.ends_with(", load.py, line 5"),
            "{wrong}: {text}"
        );
    }
    let (_, text) = problem(in_python(&site.url, "async def load(ctx): pass"));
    assert!(text.contains("cannot be `async`"), "{text}");
}

#[test]
fn load_records_a_sample() {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("load-records");
    let _ = fs::remove_dir_all(&folder); // an error means that there was none
    fs::create_dir_all(folder.join("samples")).unwrap();
    let manifest = r#"
        id = "gauge"
        api = 1
        inkberry = "0.2.0"
        name = "Gauge"
        update = "1h"
        settings = [
            { key = "town", type = "text", default = "Bonn" },
            { key = "api-key", type = "secret" },
        ]
        [[sources]]
        name = "it"
        load = "load.js"
        every = "1h"
    "#;
    fs::write(folder.join("plugin.toml"), manifest).unwrap();
    fs::write(folder.join("template.html"), "{{ data.it }}").unwrap();
    let code = "export const load = ({ settings }) => settings;";
    fs::write(folder.join("load.js"), code).unwrap();
    for (name, town) in [("a", "Bern"), ("b", "Berlin")] {
        let sample = json!({
            "now": "2026-12-29T05:15:00Z", "time_zone": "Europe/Berlin", "data": { "it": {} },
            "settings": { "town": town }, "state": { "count": 3 },
        });
        let path = folder.join(format!("samples/{name}.json"));
        fs::write(path, sample.to_string()).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_inkberry"))
        .arg("load")
        .arg(&folder)
        .args(["--sample", "b"])
        .env("INKBERRY_SECRET_API_KEY", "s3cret-key")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let sample = fs::read_to_string(folder.join("samples/b.json")).unwrap();
    let sample: Value = serde_json::from_str(&sample).unwrap();
    // Of this sample and not of the first one, and the key has come but is not told.
    assert_eq!(
        sample["data"]["it"],
        json!({ "town": "Berlin", "api-key": "…" })
    );
    assert_eq!(sample["settings"], json!({ "town": "Berlin" }));
    assert_eq!(sample["state"], json!({ "count": 3 }));
}

/// Asks a device as the setting `address` says, with the key.
const ASKS: &str = r#"
    export const load = async ({ settings: { address, token } }) => {
        const answer = await fetch(address + "/nodes", { headers: { Authorization: token } });
        return answer.json();
    };
"#;

const VERSIONS: [&[&SupportedProtocolVersion]; 2] = [&[&TLS12], &[&TLS13]];

/// A plugin for this device, whose certificate somebody has agreed to if it is given.
fn setup_for(device: &Device, trusted: Option<Fingerprint>) -> Setup {
    let mut setup = setup(&device.url, ASKS);
    let trusted = trusted.map(|its| (device.site.clone(), its));
    setup.settings.screens[0].trusted = trusted.into_iter().collect();
    setup
}

/// The device whose certificate somebody has to agree to. `problem` takes the words.
fn stranger(delivery: &Delivery) -> Option<(String, Fingerprint)> {
    let stranger = delivery.problems[0].1.stranger.as_ref();
    stranger.map(|its| (its.site.name(), its.fingerprint))
}

#[test]
fn a_device_hears_nothing_before_somebody_agrees_to_its_certificate() {
    let device = device(r#"{ "nodes": 3 }"#);
    let first = device.identity.lock().unwrap().fingerprint();
    let refused = ask(&setup_for(&device, None));
    assert_eq!(stranger(&refused), Some((device.site.clone(), first)));
    let (kind, text) = problem(refused);
    assert_eq!(kind, Kind::Stranger);
    let expected = format!("127.0.0.1: nobody has agreed to its certificate, SHA-256 {first}");
    assert_eq!(text, expected);
    assert_eq!(*device.heard.lock().unwrap(), [""; 0]);

    let agreed = setup_for(&device, Some(first));
    assert_eq!(value(ask(&agreed)), json!({ "nodes": 3 }));
    // It takes one connection after another, so this is all that the first one has brought too.
    let heard = std::mem::take(&mut *device.heard.lock().unwrap());
    let [heard] = &heard[..] else {
        panic!("{heard:?}");
    };
    assert!(heard.starts_with("GET /nodes") && heard.contains(KEY));

    // A new certificate of the same device, or another device in its place.
    *device.identity.lock().unwrap() = Identity::new();
    let second = device.identity.lock().unwrap().fingerprint();
    let changed = ask(&agreed);
    assert_eq!(stranger(&changed), Some((device.site.clone(), second)));
    value(ask(&setup_for(&device, Some(second))));
    assert_eq!(device.heard.lock().unwrap().len(), 1);
}

/// Anybody can copy the certificate, because the device shows it to everybody. Each version of TLS has
/// another signature, and many devices at home have only the old one.
#[test]
fn a_certificate_without_its_key_is_refused() {
    for versions in VERSIONS {
        let device = device_with("{}", versions);
        let fingerprint = device.identity.lock().unwrap().fingerprint();
        let agreed = setup_for(&device, Some(fingerprint));
        value(ask(&agreed));
        device.heard.lock().unwrap().clear();

        let mut identity = device.identity.lock().unwrap();
        *identity = Identity::new().with_the_certificate_of(&identity);
        drop(identity);
        let refused = ask(&agreed);
        assert_eq!(stranger(&refused), None);
        let (kind, text) = problem(refused);
        assert_eq!(kind, Kind::NoAnswer, "{text}");
        assert!(text.contains("BadSignature"), "{text}");
        assert_eq!(*device.heard.lock().unwrap(), [""; 0]);
    }
}

/// Few people renew it. That it has run out makes it neither better nor worse than another.
#[test]
fn an_old_certificate_is_agreed_to_like_any_other() {
    for versions in VERSIONS {
        let device = device_with("{}", versions);
        *device.identity.lock().unwrap() = Identity::until(b"210101000000Z");
        let fingerprint = device.identity.lock().unwrap().fingerprint();
        let other = Identity::new().fingerprint();
        for trusted in [None, Some(other)] {
            let refused = ask(&setup_for(&device, trusted));
            assert_eq!(stranger(&refused), Some((device.site.clone(), fingerprint)));
        }
        assert_eq!(*device.heard.lock().unwrap(), [""; 0]);
        value(ask(&setup_for(&device, Some(fingerprint))));
    }
}

/// Whoever sends one byte after another would otherwise stop the plugin for days.
#[test]
fn a_slow_handshake_ends_in_time() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = url_of(&listener).replace("http:", "https:");
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        // A long message of the handshake that never ends.
        let mut next: &[u8] = &[0x16, 3, 3, 0x3f, 0xff, 2, 0, 0xff, 0xff];
        while stream.write_all(next).is_ok() {
            next = &[3];
            thread::sleep(Duration::from_millis(50));
        }
    });
    let begun = Instant::now();
    let slow = ask_within(&setup(&address, ASKS), Duration::from_secs(1));
    assert!(begun.elapsed() < LIMIT);
    let (_, text) = problem(slow);
    assert!(text.starts_with("127.0.0.1: took too long"), "{text}");
}

#[test]
fn an_agreement_is_for_one_host_and_port() {
    let device = device("{}");
    let fingerprint = device.identity.lock().unwrap().fingerprint();
    let port = device.site.split(':').next_back().unwrap();
    for other in [
        format!("localhost:{port}"),
        "127.0.0.1:443".to_owned(),
        "127.0.0.1".to_owned(),
    ] {
        let mut setup = setup(&device.url, ASKS);
        setup.settings.screens[0].trusted = [(other.clone(), fingerprint)].into();
        let (kind, _) = problem(ask(&setup));
        assert_eq!(kind, Kind::Stranger, "{other}");
    }
    assert_eq!(*device.heard.lock().unwrap(), [""; 0]);
    // For a name the case does not matter.
    let mut setup = setup(&format!("https://LOCALHOST:{port}"), ASKS);
    let site = format!("localhost:{port}");
    let refused = ask(&setup);
    assert_eq!(stranger(&refused), Some((site.clone(), fingerprint)));
    setup.settings.screens[0].trusted = [(site, fingerprint)].into();
    value(ask(&setup));
}

/// Not even to another device that the same plugin may ask and that is trusted as well.
#[test]
fn a_trusted_device_leads_nowhere_else() {
    let (device, other) = (device("{}"), device("{}"));
    let fingerprint = device.identity.lock().unwrap().fingerprint();
    let port = device.site.split(':').next_back().unwrap();
    let second = other.identity.lock().unwrap().fingerprint();
    let same = format!("localhost:{port}");
    let mut setup = setup_for(&device, Some(fingerprint));
    let screen = &mut setup.settings.screens[0];
    screen
        .settings
        .insert("second".to_owned(), json!(other.url));
    screen.trusted.insert(other.site.clone(), second);
    screen.trusted.insert(same.clone(), fingerprint);
    let manifest = Arc::make_mut(setup.plugins.get_mut("one").unwrap());
    let mut address = manifest.settings[0].clone();
    address.key = "second".to_owned();
    manifest.settings.push(address);
    for to in [
        other.url.clone(),
        format!("https://{same}"),
        format!("http://{}", device.site),
    ] {
        *device.reply.lock().unwrap() = redirect(&to);
        let (kind, text) = problem(ask(&setup));
        assert_eq!(kind, Kind::Unreadable, "{to}: {text}");
        assert!(text.contains("a redirect to"), "{to}: {text}");
        let heard = std::mem::take(&mut *device.heard.lock().unwrap());
        assert_eq!(heard.len(), 1, "{to}: {heard:?}");
    }
    assert_eq!(*other.heard.lock().unwrap(), [""; 0]);
}

/// The script could show something else in place of the question.
#[test]
fn a_script_cannot_hide_such_a_device() {
    let device = device("{}");
    let code = "export const load = async ({ settings }) => {
        try { await fetch(settings.address); } catch { }
        return 1;
    };";
    assert_eq!(problem(ask(&setup(&device.url, code))).0, Kind::Stranger);
}
