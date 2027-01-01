#[path = "common/device.rs"]
#[expect(dead_code, reason = "other tests use the rest")]
mod device;
#[path = "common/server.rs"]
mod server;

use std::env;
use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, UdpSocket};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use inkberry::fetch::device::may_trust;
use inkberry::fetch::{
    Download, ErrorKind, Fetch, FetchError, FetchRequest, Live, Reach, Received, Site, Where,
    for_source, join, may_connect, redirected, where_is,
};
use inkberry::problems::{Cause, Kind};
use inkberry_core::manifest::{Format, Manifest};
use inkberry_core::settings::{Screen, Settings};
use serde_json::json;
use server::{read_head, redirect, reply, serve, untouched, url_of};

const LIMIT: Duration = Duration::from_secs(10);

/// Allows the site of `url` alone.
fn request(url: &str) -> FetchRequest {
    FetchRequest {
        url: url.to_owned(),
        sites: vec![Site::of(url).unwrap()],
        at_home: Vec::new(),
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

fn address(text: &str) -> IpAddr {
    text.parse().unwrap()
}

#[test]
fn every_address_is_somewhere() {
    let nowhere = ["0.0.0.0", "::", "224.0.0.1", "ff02::1", "255.255.255.255"];
    let here = ["127.0.0.1", "127.9.9.9", "::1", "::ffff:127.0.0.1"];
    let home = [
        "192.168.1.5",
        "10.0.0.1",
        "172.16.0.1",
        "169.254.1.1",
        "100.64.0.1",
        "100.127.255.254",
        "fd00::1",
        "fe80::1",
        "::ffff:192.168.1.5",
        "::ffff:100.64.0.1",
    ];
    let internet = ["8.8.8.8", "100.128.0.1", "2001:db8::1", "::ffff:8.8.8.8"];
    for (addresses, expected) in [
        (&nowhere[..], Where::Nowhere),
        (&here[..], Where::Here),
        (&home[..], Where::Home),
        (&internet[..], Where::Internet),
    ] {
        for text in addresses {
            assert_eq!(where_is(address(text), None), expected, "{text}");
        }
    }
}

/// `https` as well: a certificate says who answers, and not that a person wants this device asked.
#[test]
fn only_what_a_person_named_is_asked_at_home() {
    use Where::{Here, Home, Internet, Nowhere};
    for (https, at_home, allowed) in [
        (false, false, &[][..]),
        (true, false, &[Internet]),
        (false, true, &[Home]),
        (true, true, &[Internet, Home]),
    ] {
        for place in [Nowhere, Here, Home, Internet] {
            let expected = allowed.contains(&place);
            let may = |reach| may_connect(https, at_home, place, reach);
            assert_eq!(may(Reach::Home), expected, "{https} {at_home} {place:?}");
            assert_eq!(may(Reach::ThisComputerToo), expected || place == Here);
        }
    }
}

/// `192.168.1.1` as another name for it, which no name server has to know.
fn as_a_name(address: Ipv4Addr) -> String {
    u32::from(address).to_string()
}

#[test]
fn a_site_does_not_lead_home() {
    for home in [Ipv4Addr::new(10, 255, 255, 1), Ipv4Addr::new(100, 64, 0, 1)] {
        for site in [
            format!("http://{home}"),
            format!("https://{home}"),
            format!("http://{}", as_a_name(home)),
            format!("https://{}", as_a_name(home)),
        ] {
            let error = Live::new(Reach::Home, LIMIT).fetch(&request(&site));
            let error = error.unwrap_err().text;
            assert!(error.contains("a device in the home network"), "{error}");
        }
    }
}

#[test]
fn the_board_does_not_ask_itself() {
    let own = address("192.168.1.5");
    assert_eq!(where_is(own, Some(own)), Where::Here);
    assert_eq!(
        where_is(address("::ffff:192.168.1.5"), Some(own)),
        Where::Here
    );
    assert_eq!(where_is(address("192.168.1.6"), Some(own)), Where::Home);
    // With IPv6 the devices at home have addresses in the internet, which begin like that of the board.
    let own = address("2001:db8:1:2::5");
    assert_eq!(where_is(own, Some(own)), Where::Here);
    assert_eq!(
        where_is(address("2001:db8:1:2:a::1"), Some(own)),
        Where::Home
    );
    assert_eq!(
        where_is(address("2001:db8:1:3::5"), Some(own)),
        Where::Internet
    );

    // Nothing is sent. Without any network there is no address to try.
    let socket = UdpSocket::bind("0.0.0.0:0").unwrap();
    if socket.connect("192.0.2.1:9").is_err() {
        return;
    }
    let IpAddr::V4(own) = socket.local_addr().unwrap().ip() else {
        panic!("a socket of IPv4")
    };
    for host in [own.to_string(), as_a_name(own)] {
        let mut request = request(&format!("http://{host}:9/"));
        request.at_home = request.sites.clone();
        let error = Live::new(Reach::Home, LIMIT).fetch(&request).unwrap_err();
        assert!(error.text.contains("this computer"), "{error:?}");
    }
}

#[test]
fn no_way_from_https_to_http() {
    let [secure, plain, other, device, panel] = [
        "https://a.example/x",
        "http://a.example/x",
        "https://b.example/x",
        "https://device.example/x",
        "http://192.168.1.5/x",
    ];
    let site = |url| Site::of(url).unwrap();
    let sites = [secure, plain, other, device, panel].map(site);
    let to = |from, to| redirected(from, to, &sites, &[site(device), site(panel)]);
    for (from, location) in [
        (secure, other),
        (secure, secure),
        (plain, secure),
        (device, device),
        (device, secure),
        (panel, device),
    ] {
        assert_eq!(to(from, location).as_deref(), Ok(location), "{from}");
    }
    for (from, location) in [
        (secure, plain),
        (secure, panel),
        (device, panel),
        // A site does not choose what a device is asked, with a certificate as little as without.
        (secure, device),
        (plain, panel),
        (secure, "https://c.example/"),
    ] {
        let error = to(from, location).unwrap_err();
        assert_eq!(error.kind, ErrorKind::OtherSite, "{from} {location}");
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
    let screen = Screen {
        settings: serde_json::from_value(settings).unwrap(),
        ..Screen::default()
    };
    for_source(&manifest(), name, &screen, &Settings::default().locale())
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

    // Only a host that a person types, or one that can be nowhere else, may lead to a device.
    assert_eq!(
        (&cities.at_home[..], &home.at_home[..]),
        (&sites[1..], &sites[1..])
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
    assert_eq!(cities.at_home, []);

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
        let request = for_source(&news, "news", &Screen::default(), &settings.locale());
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
        read_head(&mut BufReader::new(&stream));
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

#[test]
fn a_site_can_ask_for_a_pause() {
    let server = serve(|path, _| match path {
        "/later" => reply("429 Too Many Requests\r\nRetry-After: 90", ""),
        "/some-day" => reply("403 Forbidden\r\nRetry-After: some day", ""),
        _ => reply("503 Service Unavailable", ""),
    });
    for (path, status, pause) in [
        ("/later", 429, Some(Duration::from_secs(90))),
        ("/some-day", 403, None),
        ("/", 503, None),
    ] {
        let url = format!("{}{path}", server.url);
        let fetched = live().fetch(&request(&url)).unwrap_err();
        let downloaded = download(&url, |_| {}).unwrap_err();
        for error in [fetched, downloaded] {
            assert_eq!(error.kind, ErrorKind::Status(status));
            assert_eq!(error.retry_after, pause);
        }
    }
}

/// A site that nobody knows says that there is no internet, if the site exists.
#[test]
fn a_name_that_leads_nowhere_is_told_apart() {
    // Too long for a name, so nobody is asked about it.
    let error = download(&format!("http://{}.example/", "a".repeat(64)), |_| {});
    let error = error.unwrap_err();
    assert_eq!(
        (error.kind, error.is_unreachable),
        (ErrorKind::NoAnswer, true)
    );
    let closed = url_of(&TcpListener::bind("127.0.0.1:0").unwrap());
    let error = download(&closed, |_| {}).unwrap_err();
    assert_eq!(
        (error.kind, error.is_unreachable),
        (ErrorKind::NoAnswer, false)
    );
}

// Downloads

/// What came, and what it is. `change` makes it another one than a plain `GET` of up to 1000 bytes.
fn download(
    url: &str,
    change: impl FnOnce(&mut Download),
) -> Result<(Vec<u8>, Received), FetchError> {
    let sites = [Site::of(url).unwrap()];
    let mut asked = Download {
        url,
        sites: &sites,
        body: None,
        headers: &[],
        follow: true,
        largest: 1000,
        end: Instant::now() + LIMIT,
    };
    change(&mut asked);
    let mut into = Vec::new();
    let received = live().download(&asked, &mut into)?;
    Ok((into, received))
}

#[test]
fn a_download_goes_into_a_file() {
    let whole = "0123456789".repeat(30_000);
    let content = whole.clone();
    let server = serve(move |path, _| match path {
        "/" => redirect("/file"),
        _ => reply("200 OK\r\nContent-Type: image/png", &content),
    });
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("fetch-download");
    let asked = Download {
        url: &server.url,
        sites: &[Site::of(&server.url).unwrap()],
        body: None,
        headers: &[],
        follow: true,
        largest: 300_000,
        end: Instant::now() + LIMIT,
    };
    let received = live().download(&asked, &mut File::create(&path).unwrap());
    let written = fs::read(&path).unwrap();
    fs::remove_file(&path).unwrap();
    let expected = Received {
        bytes: 300_000,
        leads_to: None,
    };
    assert_eq!(received, Ok(expected));
    assert!(written == whole.as_bytes());

    let mut small = [0; 10];
    let error = live().download(&asked, &mut &mut small[..]).unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotSaved);
}

#[test]
fn a_download_ends_where_it_should() {
    let server = serve(|path, _| match path {
        "/exact" => reply("200 OK", &"x".repeat(1000)),
        "/more" => reply("200 OK", &"x".repeat(100_000)),
        // The length in the head is only a claim.
        "/less-than-it-says" => reply("200 OK\r\nContent-Length: 900", &"x".repeat(899)),
        "/much-less" => reply("200 OK\r\nContent-Length: 99999999999", "x"),
        "/half-a-part" => reply("200 OK\r\nTransfer-Encoding: chunked", "5\r\nab"),
        "/no-last-part" => reply("200 OK\r\nTransfer-Encoding: chunked", "2\r\nab\r\n"),
        _ => reply("404 Not Found", "x"),
    });
    let kind = |path| match download(&format!("{}{path}", server.url), |_| {}) {
        Ok((into, received)) => {
            assert_eq!(into.len() as u64, received.bytes);
            Ok(received.bytes)
        }
        Err(error) => Err(error.kind),
    };
    assert_eq!(kind("/exact"), Ok(1000));
    assert_eq!(kind("/more"), Err(ErrorKind::TooLarge));
    for cut in [
        "/less-than-it-says",
        "/much-less",
        "/half-a-part",
        "/no-last-part",
    ] {
        assert_eq!(kind(cut), Err(ErrorKind::BeforeTheEnd), "{cut}");
    }
    assert_eq!(kind("/missing"), Err(ErrorKind::Status(404)));
}

#[test]
fn slow_and_silent_are_two() {
    /// Sends the head and then a byte every 20 ms, or nothing more.
    fn start(is_silent: bool) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = url_of(&listener);
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            read_head(&mut BufReader::new(&stream));
            let mut sent = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 999\r\n\r\nx");
            while sent.is_ok() {
                thread::sleep(Duration::from_millis(20));
                sent = stream.write_all(if is_silent { b"" } else { b"x" });
            }
        });
        url
    }
    let silence = Duration::from_millis(800);
    for (is_silent, end, expected) in [
        (false, silence * 2, ErrorKind::TooSlow),
        (true, LIMIT, ErrorKind::NoAnswer),
    ] {
        let url = start(is_silent);
        let begin = Instant::now();
        let asked = Download {
            url: &url,
            sites: &[Site::of(&url).unwrap()],
            body: None,
            headers: &[],
            follow: true,
            largest: 1000,
            end: begin + end,
        };
        let live = Live::new(Reach::ThisComputerToo, silence);
        let error = live.download(&asked, &mut Vec::new()).unwrap_err();
        assert_eq!(error.kind, expected);
        assert!(begin.elapsed() >= end.min(silence), "{:?}", begin.elapsed());
        assert!(begin.elapsed() < LIMIT / 2, "{:?}", begin.elapsed());
    }
}

#[test]
fn a_packed_file_stays_packed() {
    // Not whole, so that nobody could unpack it.
    const PACKED: &[u8] = &[31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 171, 168];
    let server = serve(|_, head| {
        assert!(head.to_lowercase().contains("accept-encoding: identity"));
        let mut reply = reply("200 OK\r\nContent-Type: application/gzip", "");
        reply.extend(PACKED);
        reply
    });
    let (into, _) = download(&server.url, |_| {}).unwrap();
    assert_eq!(into, PACKED);
}

#[test]
fn a_question_can_have_a_body() {
    let server = serve(|path, head| match path {
        "/old" => redirect("/new"),
        _ => reply("200 OK", head),
    });
    let ask = |path| {
        let url = format!("{}{path}", server.url);
        let (into, _) = download(&url, |asked| {
            asked.body = Some(b"command=ls-refs");
            asked.headers = &[("Git-Protocol", "version=2")];
        })
        .unwrap();
        String::from_utf8(into).unwrap()
    };
    for path in ["/new", "/old"] {
        let head = ask(path);
        assert!(head.starts_with("POST /new HTTP/1.1"), "{head}");
        assert!(
            head.to_lowercase().contains("git-protocol: version=2"),
            "{head}"
        );
        assert!(head.ends_with("\n\ncommand=ls-refs"), "{head}");
    }
}

#[test]
fn a_redirect_can_be_the_answer() {
    let server = serve(|path, _| match path {
        "/latest" => redirect("https://b.example/tag/v1"),
        "/near" => redirect("tag/v1"),
        _ => reply("200 OK", "x"),
    });
    let leads_to = |path| {
        let url = format!("{}{path}", server.url);
        let (_, received) = download(&url, |asked| asked.follow = false).unwrap();
        received.leads_to
    };
    assert_eq!(
        leads_to("/latest").as_deref(),
        Some("https://b.example/tag/v1")
    );
    assert_eq!(leads_to("/near"), Some(format!("{}/tag/v1", server.url)));
    assert_eq!(leads_to("/"), None);

    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let to_other = url_of(&other);
    let server = serve(move |_, _| redirect(&to_other));
    let error = download(&server.url, |_| {}).unwrap_err();
    assert_eq!(error.kind, ErrorKind::OtherSite);
    assert!(untouched(&other));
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

/// Everything but the address that a person has typed for a script.
#[test]
fn without_an_authority_nothing_else_is_asked() {
    let device = device::device("{}");
    let home = FetchRequest {
        at_home: vec![Site::of(&device.url).unwrap()],
        ..request(&device.url)
    };
    for request in [request(&device.url), home] {
        let error = live().fetch(&request).unwrap_err();
        assert_eq!((error.kind, error.stranger), (ErrorKind::NoAnswer, None));
    }
    let download = Download {
        url: &device.url,
        sites: &[Site::of(&device.url).unwrap()],
        body: None,
        headers: &[],
        follow: true,
        largest: 1000,
        end: Instant::now() + LIMIT,
    };
    assert!(live().download(&download, &mut Vec::new()).is_err());
    assert_eq!(*device.heard.lock().unwrap(), [""; 0]);
}

/// A name can have several addresses, and nobody knows which one answers. And whoever answers for the
/// names in a Wi-Fi could lead one of the internet into it, to get the key for that site.
#[test]
fn only_a_device_at_home_is_trusted() {
    use Where::{Here, Home, Internet, Nowhere};
    for (places, is_right) in [
        (&[Home][..], true),
        (&[Home, Home], true),
        (&[Internet], false),
        (&[Home, Internet], false),
        (&[Here], false),
        (&[Nowhere], false),
        (&[], false),
    ] {
        for host in [
            "192.168.1.20",
            "[fd00::20]",
            "[::ffff:192.168.1.20]",
            "pve",
            "PVE.local",
        ] {
            let is_trusted = may_trust(host, places, Reach::Home);
            assert_eq!(is_trusted, is_right, "{host} {places:?}");
        }
        for host in [
            "cloud.example.com",
            "203.0.113.7",
            "[2001:db8::7]",
            "[::ffff:203.0.113.7]",
            "3405803783",
            "pve.local.example.com",
            "192.168.1.20.example.com",
            "",
        ] {
            assert!(!may_trust(host, places, Reach::Home), "{host} {places:?}");
        }
    }
    assert!(may_trust("localhost", &[Here], Reach::ThisComputerToo));
    assert!(!may_trust("pve.lan", &[Internet], Reach::ThisComputerToo));
}
