#[path = "common/server.rs"]
mod server;

use std::env;
use std::io::Write;
use std::net::TcpListener;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use inkberry::fetch::{
    ErrorKind, Fetch, FetchRequest, Live, Reach, Site, for_source, join, may_connect,
};
use inkberry::problems::{Cause, Kind};
use inkberry_core::Map;
use inkberry_core::manifest::{Format, Manifest};
use inkberry_core::settings::Settings;
use serde_json::json;
use server::{read_head, redirect, reply, serve, untouched, url_of};

const LIMIT: Duration = Duration::from_secs(10);

/// Allows the site of `url` alone.
fn request(url: &str) -> FetchRequest {
    FetchRequest {
        url: url.to_owned(),
        sites: vec![Site::of(url).unwrap()],
        format: Format::Json,
        largest: 1000,
    }
}

fn live() -> Live {
    Live::new(Reach::ThisComputerToo, LIMIT)
}

#[test]
fn sites_are_compared_whole() {
    let site = Site::of("https://API.example.com/a").unwrap();
    assert_eq!(site, Site::of("https://api.example.com:443/b").unwrap());
    for other in [
        "http://api.example.com/a",
        "https://api.example.com:444/a",
        "https://api.example.com.evil.example/a",
    ] {
        assert_ne!(site, Site::of(other).unwrap(), "{other}");
    }
    for wrong in [
        "ftp://a.example/",
        "https:///a",
        "/a",
        "https://a.example@b.example/",
    ] {
        assert!(Site::of(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn plain_http_stays_at_home() {
    let home = [
        "192.168.1.5",
        "10.0.0.1",
        "172.16.0.1",
        "169.254.1.1",
        "fd00::1",
        "fe80::1",
        "::ffff:192.168.1.5",
    ];
    let elsewhere = ["8.8.8.8", "100.64.0.1", "2001:db8::1", "::ffff:8.8.8.8"];
    for (addresses, by_http) in [(&home[..], true), (&elsewhere[..], false)] {
        for text in addresses {
            let address = text.parse().unwrap();
            assert_eq!(may_connect(false, address, Reach::Home), by_http, "{text}");
            assert!(may_connect(true, address, Reach::Home), "{text}");
        }
    }
}

#[test]
fn some_addresses_are_never_allowed() {
    let loopback = ["127.0.0.1", "::1", "::ffff:127.0.0.1"];
    let others = ["0.0.0.0", "::", "224.0.0.1", "ff02::1", "255.255.255.255"];
    for (addresses, in_tests) in [(&loopback[..], true), (&others[..], false)] {
        for text in addresses {
            let address = text.parse().unwrap();
            for https in [false, true] {
                assert!(!may_connect(https, address, Reach::Home), "{text}");
                let allowed = may_connect(https, address, Reach::ThisComputerToo);
                assert_eq!(allowed, in_tests, "{text}");
            }
        }
    }
}

#[test]
fn locations_are_joined() {
    for (location, expected) in [
        ("https://b.example/z", "https://b.example/z"),
        ("//b.example/z", "https://b.example/z"),
        ("/z?k#f", "https://a.example/z?k"),
        ("z", "https://a.example/x/z"),
        ("../z", "https://a.example/z"),
        ("../../z/.", "https://a.example/z/"),
        (
            "/z?to=https://b.example/../y",
            "https://a.example/z?to=https://b.example/../y",
        ),
        ("?k", "https://a.example/x/y?k"),
        ("a b", "https://a.example/x/a%20b"),
        ("é%20", "https://a.example/x/%C3%A9%20"),
    ] {
        let joined = join("https://a.example/x/y?q#f", location);
        assert_eq!(joined.as_deref(), Ok(expected), "{location}");
    }
}

/// Settings `city` (default `Rome`) and `server` (default empty), and two sources, `cities` and
/// `home`.
fn manifest() -> Manifest {
    Manifest::parse(
        r#"
        id = "test"
        api = 0
        name = "Test"
        update = "1h"
        [[settings]]
        key = "city"
        type = "text"
        default = "Rome"
        [[settings]]
        key = "server"
        type = "text"
        default = ""
        [[sources]]
        name = "cities"
        url = "https://api.example.com/{{city}}?q={{ city }}"
        format = "json"
        every = "6h"
        [[sources]]
        name = "home"
        url = "http://{{server}}/api"
        format = "text"
        every = "1h"
        "#,
    )
    .unwrap()
}

fn source(name: &str, settings: serde_json::Value) -> Result<FetchRequest, Cause> {
    let settings: Map = serde_json::from_value(settings).unwrap();
    for_source(&manifest(), name, &settings, &Settings::default().locale())
}

#[test]
fn settings_fill_an_address() {
    let chosen = json!({ "city": "São/1", "server": "192.168.1.5:8123" });
    let cities = source("cities", chosen.clone()).unwrap();
    assert_eq!(
        cities.url,
        "https://api.example.com/S%C3%A3o%2F1?q=S%C3%A3o%2F1"
    );
    let home = source("home", chosen).unwrap();
    assert_eq!(home.url, "http://192.168.1.5:8123/api");
    assert_eq!((cities.format, home.format), (Format::Json, Format::Text));
    let sites = ["https://api.example.com", "http://192.168.1.5:8123"];
    let sites = sites.map(|site| Site::of(site).unwrap());
    assert_eq!(
        (&cities.sites[..], &home.sites[..]),
        (&sites[..], &sites[..])
    );

    for wrong in ["a.example/x", "a@b", ""] {
        let cause = source("home", json!({ "server": wrong })).unwrap_err();
        assert_eq!(cause.kind, Kind::Setting);
        let error = cause.text;
        assert!(error.contains("server"), "{error}");
        assert!(wrong.is_empty() || !error.contains(wrong), "{error}");
    }

    // The default, although the other source has no address yet.
    let cities = source("cities", json!({})).unwrap();
    assert_eq!(cities.url, "https://api.example.com/Rome?q=Rome");
    assert_eq!(cities.sites, sites[..1]);

    assert!(source("nothing", json!({})).is_err());
}

/// What it can take from the settings of the panel, beside its own.
#[test]
fn an_address_has_the_language_and_the_units() {
    let manifest = |query: &str| {
        let toml = format!(
            r#"
            id = "test"
            api = 0
            name = "Test"
            update = "1h"
            [[sources]]
            name = "news"
            url = "https://api.example.com/?{query}"
            format = "json"
            every = "6h"
            "#
        );
        Manifest::parse(&toml)
    };
    let news = manifest("hl={{panel.language}}&units={{ panel.units }}").unwrap();
    let mut settings = Settings::default();
    let mut url = |lang: Option<&str>, imperial| {
        settings.lang = lang.map(str::to_owned);
        settings.imperial = imperial;
        let request = for_source(&news, "news", &Map::new(), &settings.locale());
        request.unwrap().url
    };
    assert_eq!(
        url(None, false),
        "https://api.example.com/?hl=en&units=metric"
    );
    let brazil = url(Some("pt-BR"), true);
    assert_eq!(brazil, "https://api.example.com/?hl=pt-BR&units=imperial");

    // Nobody learns where the panel is because a plugin is in the list.
    for key in ["panel.place", "panel.time_zone"] {
        assert!(manifest(&format!("q={{{{{key}}}}}")).is_err(), "{key}");
    }
}

#[test]
fn a_reply_is_fetched() {
    let server = serve(|path, head| match path {
        "/data" => reply("200 OK\r\nContent-Type: application/json", "{\"a\": 1}"),
        _ => reply("200 OK\r\nContent-Type: text/plain", head),
    });
    let data = live().fetch(&request(&format!("{}/data", server.url)));
    assert_eq!(data.as_deref(), Ok(&b"{\"a\": 1}"[..]));

    let head = live().fetch(&request(&format!("{}/head?a=1", server.url)));
    let head = String::from_utf8(head.unwrap()).unwrap();
    assert!(head.starts_with("GET /head?a=1 HTTP/1.1"), "{head}");
    let agent = format!("user-agent: inkberry/{}", env!("CARGO_PKG_VERSION"));
    assert!(head.to_lowercase().contains(&agent), "{head}");
}

#[test]
fn a_redirect_stays_on_allowed_sites() {
    let declared = serve(|_, _| reply("200 OK", "declared"));
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let (to_declared, to_other) = (declared.url.clone(), url_of(&other));
    let first = serve(move |path, _| match path {
        "/same" => redirect("/end"),
        "/declared" => redirect(&to_declared),
        "/other" => redirect(&to_other),
        _ => reply("200 OK", "same"),
    });
    let fetch = |path| {
        let mut request = request(&format!("{}{path}", first.url));
        request.sites.push(Site::of(&declared.url).unwrap());
        live().fetch(&request)
    };
    assert_eq!(fetch("/same").as_deref(), Ok(&b"same"[..]));
    assert_eq!(fetch("/declared").as_deref(), Ok(&b"declared"[..]));
    assert!(fetch("/other").is_err());
    assert!(untouched(&other));
}

#[test]
fn redirects_end() {
    let server = serve(|_, _| redirect("/"));
    assert!(live().fetch(&request(&server.url)).is_err());
    let hops = server.connections.load(Ordering::SeqCst) - 1;
    assert_eq!(hops, 5);
}

#[test]
fn forbidden_addresses_are_not_contacted() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    for site in ["http://127.0.0.1", "http://localhost", "https://127.0.0.1"] {
        let request = request(&format!("{site}:{port}/"));
        let error = Live::new(Reach::Home, LIMIT).fetch(&request).unwrap_err();
        assert!(error.text.contains("home network"), "{error:?}");
    }
    assert!(untouched(&listener));
}

#[test]
fn replies_have_a_largest_size() {
    let server = serve(|path, _| match path {
        "/exact" => reply("200 OK\r\nContent-Length: 1000", &"x".repeat(1000)),
        "/more" => reply("200 OK\r\nContent-Length: 1001", &"x".repeat(1001)),
        _ => reply("200 OK", &"x".repeat(1001)),
    });
    let fetch = |path| live().fetch(&request(&format!("{}{path}", server.url)));
    assert_eq!(fetch("/exact").unwrap().len(), 1000);
    assert!(fetch("/more").is_err());
    assert!(fetch("/without-a-length").is_err());
}

#[test]
fn compressed_replies_are_unpacked() {
    // The letter x, 1000 and 1001 times.
    const EXACT: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 171, 168, 24, 5, 163, 96, 20, 12, 119, 0, 0, 230, 201,
        65, 59, 232, 3, 0, 0,
    ];
    const MORE: &[u8] = &[
        31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 171, 168, 24, 5, 163, 96, 20, 12, 123, 0, 0, 7, 16, 142,
        197, 233, 3, 0, 0,
    ];
    let server = serve(|path, head| {
        assert!(head.to_lowercase().contains("accept-encoding: gzip"));
        let body = match path {
            "/exact" => EXACT,
            "/more" => MORE,
            _ => &EXACT[..20],
        };
        let mut reply = reply("200 OK\r\nContent-Encoding: gzip", "");
        reply.extend(body);
        reply
    });
    let fetch = |path| live().fetch(&request(&format!("{}{path}", server.url)));
    assert_eq!(fetch("/exact").unwrap(), [b'x'; 1000]);
    assert_eq!(fetch("/more").unwrap_err().kind, ErrorKind::TooLarge);
    assert_eq!(fetch("/broken").unwrap_err().kind, ErrorKind::NoAnswer);
}

#[test]
fn replies_have_a_time_limit() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_url = url_of(&silent);
    thread::spawn(move || {
        let (mut stream, _) = silent.accept().unwrap();
        read_head(&stream);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n")
            .unwrap();
        thread::sleep(LIMIT);
    });
    let slow = serve(|path, _| {
        thread::sleep(Duration::from_millis(200));
        match path {
            "/xxxxx" => reply("200 OK", "the end"),
            _ => redirect(&format!("{path}x")),
        }
    });
    for url in [silent_url, format!("{}/", slow.url)] {
        let start = Instant::now();
        let live = Live::new(Reach::ThisComputerToo, Duration::from_millis(500));
        let error = live.fetch(&request(&url)).unwrap_err();
        assert!(error.text.contains("too long"), "{error:?}");
        assert!(start.elapsed() < Duration::from_millis(1500), "{url}");
    }
}

#[test]
fn replies_have_a_type() {
    // The path is the type of the reply.
    let server = serve(|path, _| match &path[1..] {
        "" => reply("200 OK", "content"),
        kind => reply(&format!("200 OK\r\nContent-Type: {kind}"), "content"),
    });
    let types = [
        "",
        "application/json",
        "application/geo+json",
        "Application/JSON;charset=utf-8",
        "text/plain",
        "text/html",
        "text/calendar",
        "application/octet-stream",
        "image/png",
    ];
    for (format, accepted) in [
        (Format::Json, &types[..5]),
        (Format::Text, &types[..7]),
        (
            Format::Calendar,
            &[
                "",
                "text/plain",
                "text/calendar",
                "application/octet-stream",
            ],
        ),
    ] {
        for kind in types {
            let mut request = request(&format!("{}/{kind}", server.url));
            request.format = format;
            let fetched = live().fetch(&request).is_ok();
            assert_eq!(fetched, accepted.contains(&kind), "{format:?}, `{kind}`");
        }
    }
}

#[test]
fn failures_have_a_kind() {
    let server = serve(|path, _| match path {
        "/missing" => reply("404 Not Found", ""),
        "/page" => reply("200 OK\r\nContent-Type: text/html", ""),
        "/elsewhere" => redirect("http://127.0.0.1:1/"),
        _ => reply("200 OK", &"x".repeat(1001)),
    });
    let closed = url_of(&TcpListener::bind("127.0.0.1:0").unwrap());
    for (url, kind) in [
        (format!("{}/missing", server.url), ErrorKind::Status(404)),
        (format!("{}/page", server.url), ErrorKind::OtherType),
        (format!("{}/large", server.url), ErrorKind::TooLarge),
        (format!("{}/elsewhere", server.url), ErrorKind::OtherSite),
        (closed, ErrorKind::NoAnswer),
    ] {
        assert_eq!(live().fetch(&request(&url)).unwrap_err().kind, kind);
    }
}

#[test]
fn failures_do_not_tell_the_address() {
    let missing = serve(|_, _| reply("404 Not Found", ""));
    let elsewhere = serve(|_, _| redirect("http://127.0.0.1:1/secret?key=1"));
    let closed = url_of(&TcpListener::bind("127.0.0.1:0").unwrap());
    let wrong = serve(|_, _| redirect("http://127.0.0.1:x/secret?key=1"));
    for url in [missing.url, elsewhere.url, closed, wrong.url] {
        let request = request(&format!("{url}/secret?key=1"));
        let error = live().fetch(&request).unwrap_err().text;
        assert!(error.contains("127.0.0.1"), "{error}");
        assert!(
            !error.contains("secret") && !error.contains("key"),
            "{error}"
        );
    }
}

/// Starts itself again, because a test cannot change the environment of the others.
#[test]
fn a_proxy_is_never_used() {
    const URL: &str = "INKBERRY_TEST_URL";
    if let Ok(url) = env::var(URL) {
        assert_eq!(live().fetch(&request(&url)).as_deref(), Ok(&b"direct"[..]));
        return;
    }
    let server = serve(|_, _| reply("200 OK", "direct"));
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let again = Command::new(env::current_exe().unwrap())
        .args(["--exact", "a_proxy_is_never_used"])
        .env(URL, &server.url)
        .env("HTTP_PROXY", url_of(&proxy))
        .env("ALL_PROXY", url_of(&proxy))
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .output()
        .unwrap();
    assert!(again.status.success(), "{again:?}");
    assert_eq!(server.connections.load(Ordering::SeqCst), 1);
    assert!(untouched(&proxy));
}
