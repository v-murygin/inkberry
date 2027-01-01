//! Signing in to a server with calendars, and the holidays. The servers are made up.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use inkberry::fetch::caldav::{self, Unfound};
use inkberry::fetch::calendars::{Around, load_all};
use inkberry::fetch::exchange::{Answered, Exchange};
use inkberry::fetch::holidays::{self, Known};
use inkberry::fetch::ical::Fault;
use inkberry::fetch::{ErrorKind, Fetch, FetchError, FetchRequest, Site};
use inkberry_core::i18n::zone;
use inkberry_core::settings::{Account, Calendar, Collection, Holidays, Link, Secret, Source};

/// "mila:pass:wörd" as it goes to the server.
const SIGN_IN: &str = "Basic bWlsYTpwYXNzOnfDtnJk";

type Page = (u16, &'static str, String);

/// Answers by method, address and depth.
struct Server<F> {
    answers: F,
    asked: Mutex<Vec<String>>,
}

impl<F: Fn(&str) -> Page + Send + Sync> Server<F> {
    fn new(answers: F) -> Server<F> {
        let asked = Mutex::default();
        Server { answers, asked }
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl<F: Fn(&str) -> Page + Send + Sync> Fetch for Server<F> {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        self.asked.lock().unwrap().push(request.url.clone());
        match (self.answers)(&request.url) {
            (200, _, body) => Ok(body.into_bytes()),
            (status, ..) => Err(FetchError::new(ErrorKind::Status(status), "it failed")),
        }
    }

    fn exchange(&self, exchange: &Exchange, _: &mut dyn Write) -> Result<Answered, FetchError> {
        let asked = exchange.asked;
        let header = |name: &str| {
            let mut headers = asked.headers.iter();
            headers.find(|(its, _)| its == name).map(|its| &*its.1)
        };
        assert_eq!(header("authorization"), Some(SIGN_IN));
        let site = Site::of(&asked.url).unwrap();
        let mut named = exchange.whom.named.iter();
        let is_named = named.any(|name| name.covers(&site.host, site.port));
        assert!(is_named || exchange.whom.has_typed(&site), "{}", asked.url);
        let what = format!(
            "{} {} {}",
            asked.method,
            asked.url,
            header("depth").unwrap()
        );
        self.asked.lock().unwrap().push(what.clone());
        let (status, ways, body) = (self.answers)(&what);
        Ok(Answered {
            status,
            url: asked.url.clone(),
            headers: vec![("www-authenticate".to_owned(), ways.to_owned())],
            body: Some(body.into_bytes()),
        })
    }
}

fn account(address: &str) -> Account {
    Account {
        id: "1".to_owned(),
        address: Link::new(address).unwrap(),
        user: "mila".to_owned(),
        password: Secret::new("pass:wörd").unwrap(),
        trusted: Default::default(),
    }
}

fn xml(responses: &str) -> Page {
    let start = "<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\">";
    (207, "", format!("{start}{responses}</d:multistatus>"))
}

fn response(address: &str, properties: &str) -> String {
    format!(
        "<d:response><d:href>{address}</d:href><d:propstat><d:prop>{properties}</d:prop>\
         <d:status>HTTP/1.1 200 OK</d:status></d:propstat><d:propstat><d:prop><d:displayname>no</d:displayname>\
         </d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>"
    )
}

const CALENDAR: &str = "<d:resourcetype><d:collection/><c:calendar/></d:resourcetype>";

fn found(server: &dyn Fetch, address: &str) -> Result<Vec<(String, String)>, Unfound> {
    let found = caldav::find(server, &account(address))?
        .calendars
        .into_iter();
    Ok(found
        .map(|its| (its.name, its.address.url().to_owned()))
        .collect())
}

#[test]
fn calendars_are_found_from_the_address_of_a_server() {
    // It does not know its own name.
    let home =
        "<c:calendar-home-set><d:href>http://inside:8080/home/</d:href></c:calendar-home-set>";
    let person = "<d:current-user-principal><d:href>/mila/</d:href></d:current-user-principal>";
    let named = |name: &str, kinds: &str| {
        format!(
            "{CALENDAR}<d:displayname>{name}</d:displayname><c:supported-calendar-component-set>{kinds}</c:supported-calendar-component-set>"
        )
    };
    let server = Server::new(|what| match what {
        "PROPFIND https://cloud.example/dav 0" => (404, "", String::new()),
        "PROPFIND https://cloud.example/.well-known/caldav 0" => xml(&response("/", person)),
        "PROPFIND https://cloud.example/mila/ 0" => xml(&response("/mila/", home)),
        "PROPFIND https://cloud.example/home/ 1" => xml(&[
            response("/home/", "<d:resourcetype><d:collection/></d:resourcetype>"),
            response(
                "/home/a/",
                &named("Choir &amp; more", "<c:comp name=\"VEVENT\"/>"),
            ),
            response("https://evil.example/home/b%20c/", CALENDAR),
            response("/home/tasks/", &named("Tasks", "<c:comp name=\"VTODO\"/>")),
        ]
        .concat()),
        other => panic!("{other}"),
    });
    let expected = [
        ("Choir & more", "https://cloud.example/home/a/"),
        ("b c", "https://cloud.example/home/b%20c/"),
    ];
    let expected = expected.map(|(name, url)| (name.to_owned(), url.to_owned()));
    assert_eq!(
        found(&server, "https://cloud.example/dav").unwrap(),
        expected
    );

    let one = Server::new(|_| xml(&response("/x/", CALENDAR)));
    let expected = [("x".to_owned(), "https://cloud.example/x/".to_owned())];
    assert_eq!(found(&one, "https://cloud.example/x/").unwrap(), expected);
    let is_all = |server: &dyn Fetch, address: &str| {
        let listed = caldav::find(server, &account(address));
        listed.unwrap().is_all
    };
    assert!(is_all(&server, "https://cloud.example/dav"));
    assert!(!is_all(&one, "https://cloud.example/x/"));
}

#[test]
fn only_icloud_leads_to_other_hosts() {
    let home = |host: &str| {
        let home = format!(
            "<c:calendar-home-set><d:href>https://{host}/7/</d:href></c:calendar-home-set>"
        );
        xml(&response("/", &home))
    };
    for (typed, host, asked) in [
        (
            "https://caldav.icloud.com",
            "p42-caldav.icloud.com:443",
            "p42-caldav.icloud.com:443",
        ),
        (
            "https://caldav.icloud.com",
            "icloud.com.evil.example",
            "caldav.icloud.com",
        ),
        (
            "https://icloud.com.evil.example",
            "p42-caldav.icloud.com",
            "icloud.com.evil.example",
        ),
        (
            "https://cloud.example",
            "p42-caldav.icloud.com",
            "cloud.example",
        ),
    ] {
        let server = Server::new(|what: &str| match what.ends_with(" 0") {
            true => home(host),
            false => xml(&response("/7/a/", CALENDAR)),
        });
        found(&server, typed).unwrap();
        let last = server.asked().pop().unwrap();
        assert_eq!(last, format!("PROPFIND https://{asked}/7/ 1"), "{typed}");
    }
}

#[test]
fn a_sign_in_says_why_it_fails() {
    for (status, ways, fault) in [
        (401, "Basic realm=\"x\"", Fault::Forbidden),
        (401, "Digest realm=\"x\"", Fault::Digest),
        (
            401,
            "Digest realm=\"x\", Basic realm=\"x\"",
            Fault::Forbidden,
        ),
        (404, "", Fault::NotFound),
        (501, "", Fault::NotFound),
        (503, "", Fault::Status(503)),
    ] {
        let server = Server::new(|_| (status, ways, "<d:response>".to_owned()));
        let unfound = found(&server, "https://cloud.example").unwrap_err();
        assert_eq!(unfound.fault, fault, "{status} {ways}");
    }
}

fn load(
    server: &dyn Fetch,
    sources: Vec<Source>,
    lang: &str,
) -> (Vec<String>, Vec<(Fault, String)>) {
    let accounts = [account("https://cloud.example")];
    let around = Around {
        fetch: server,
        accounts: &accounts,
        data: Path::new(""),
        lang,
        place: &zone("Europe/Berlin").unwrap(),
        now: "2026-12-29T12:00:00Z".parse().unwrap(),
        kept: &Known::default(),
    };
    let calendars = sources.into_iter().map(|source| Calendar {
        name: "x".to_owned(),
        source,
    });
    let (events, problems) = load_all(&around, &calendars.collect::<Vec<_>>());
    let events = events.map_or(Vec::new(), |its| its.events);
    let events = events.into_iter().map(|its| match its.first == its.last {
        true => format!("{} {}", its.first, its.title),
        false => format!("{} {} {}", its.first, its.last, its.title),
    });
    (
        events.collect(),
        problems.into_iter().map(|its| its.1).collect(),
    )
}

#[test]
fn events_come_from_an_account() {
    let source = |path: &str| {
        Source::Account(Collection {
            id: "1".to_owned(),
            address: Link::new(&format!("https://cloud.example/{path}/")).unwrap(),
        })
    };
    let event = |day: &str, title: &str| {
        let event = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:{day}\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR"
        );
        response(
            "/a/1.ics",
            &format!("<c:calendar-data>{event}</c:calendar-data>"),
        )
    };
    let server = Server::new(|what| match what {
        "REPORT https://cloud.example/a/ 1" => {
            xml(&(event("20261230", "Choir &amp;amp; tea") + &event("20270102", "Trip")))
        }
        "REPORT https://cloud.example/empty/ 1" => xml(""),
        _ => (401, "Basic", "pass:wörd".to_owned()),
    });
    let (events, problems) = load(&server, vec![source("a"), source("empty")], "en");
    assert_eq!(events, ["2026-12-30 Choir &amp; tea", "2027-01-02 Trip"]);
    assert_eq!(problems, []);

    let (_, problems) = load(&server, vec![source("shut")], "en");
    let text = "cloud.example: the sign-in is refused".to_owned();
    assert_eq!(problems, [(Fault::Forbidden, text)]);
    let gone = Source::Account(Collection {
        id: "2".to_owned(),
        address: Link::new("https://cloud.example/a/").unwrap(),
    });
    server.asked();
    assert_eq!(load(&server, vec![gone], "en").1[0].0, Fault::NotFound);
    assert!(server.asked().is_empty());
}

fn day(first: &str, last: &str, kind: &str, region: Option<&str>, name: &str) -> String {
    let regions = region.map(|code| format!("{{\"code\":\"{code}\"}}"));
    format!(
        "{{\"startDate\":\"{first}\",\"endDate\":\"{last}\",\"type\":\"{kind}\",\"nationwide\":{},\
         \"subdivisions\":[{}],\"name\":[{{\"language\":\"DE\",\"text\":\"{name}\"}},\
         {{\"language\":\"EN\",\"text\":\"{name} (en)\"}}]}}",
        region.is_none(),
        regions.unwrap_or_default()
    )
}

#[test]
fn holidays_are_those_of_the_region() {
    let germany = |region: Option<&str>, school| {
        Source::Holidays(Holidays {
            country: "DE".to_owned(),
            region: region.map(str::to_owned),
            group: None,
            school,
        })
    };
    let public = [
        day("2027-01-01", "2027-01-01", "Public", None, "Neujahr"),
        day(
            "2027-01-06",
            "2027-01-06",
            "Public",
            Some("DE-BY"),
            "Dreikönig",
        ),
        day(
            "2027-01-07",
            "2027-01-07",
            "Public",
            Some("DE-BY-AU"),
            "Nur Augsburg",
        ),
        day(
            "2027-01-08",
            "2027-01-08",
            "Optional",
            None,
            "Kein Feiertag",
        ),
        day("2027-03-26", "2027-03-26", "Public", None, "Karfreitag"),
        day("2027-12-25", "2027-12-25", "Public", None, "Weihnachten"),
    ];
    let school = day(
        "2026-12-24",
        "2027-01-08",
        "School",
        Some("DE-BY"),
        "Ferien",
    );
    let server = Server::new(|url| {
        let body = match url.contains("/PublicHolidays?") {
            true => public.join(","),
            false => school.clone(),
        };
        (200, "", format!("[{body}]"))
    });
    let bavaria = vec![germany(Some("DE-BY"), true)];
    let (events, problems) = load(&server, bavaria, "de");
    let expected = [
        "2026-12-24 2027-01-08 Ferien",
        "2027-01-01 Neujahr",
        "2027-01-06 Dreikönig",
        "2027-03-26 Karfreitag",
    ];
    assert_eq!(
        (events, problems),
        (expected.map(str::to_owned).into(), vec![])
    );
    let asked = server.asked();
    assert!(asked[1].ends_with("&subdivisionCode=DE-BY"), "{asked:?}");
    let (events, _) = load(&server, vec![germany(None, false); 2], "ru");
    let expected = ["2027-01-01 Neujahr (en)", "2027-03-26 Karfreitag (en)"];
    assert_eq!(events, [expected[0], expected[0], expected[1], expected[1]]);
    assert_eq!(
        server.asked().len(),
        1,
        "the second has what the first has loaded"
    );
}

/// Both services have the one day, under two names.
#[test]
fn a_holiday_stands_once() {
    let other = r#"[{"date":"2026-12-31","localName":"Last Day","name":"Last Day","global":true,"counties":null,"types":["Public"]}]"#;
    let server = Server::new(|url| {
        let body = match url.contains("openholidaysapi.org") {
            true => format!(
                "[{}]",
                day("2026-12-31", "2026-12-31", "Public", None, "New Year's Eve")
            ),
            false if url.contains("/2026/") => other.to_owned(),
            false => "[]".to_owned(),
        };
        (200, "", body)
    });
    let source = Source::Holidays(Holidays {
        country: "DE".to_owned(),
        region: None,
        group: None,
        school: false,
    });
    let (events, _) = load(&server, vec![source], "en");
    assert_eq!(events, ["2026-12-31 Last Day"]);
}

#[test]
fn other_countries_have_their_holidays_from_elsewhere() {
    let day = |date: &str, counties: &str, kind: &str, name: &str| {
        let global = counties == "null";
        format!(
            "{{\"date\":\"{date}\",\"localName\":\"{name} (own)\",\"name\":\"{name}\",\"global\":{global},\"counties\":{counties},\"types\":[\"{kind}\"]}}"
        )
    };
    let days = [
        day(
            "2027-01-01",
            "[\"GB-ENG\",\"GB-SCT\"]",
            "Public",
            "New Year",
        ),
        day("2027-01-04", "[\"GB-SCT\"]", "Public", "2 January"),
        day("2027-02-01", "null", "Observance", "No holiday"),
        day(
            "2027-03-26",
            "null",
            "Public",
            "Good Friday (Tentative Date)",
        ),
    ];
    // OpenHolidays knows Spain, but not its next year.
    let server =
        Server::new(
            |url| match url.contains("openholidaysapi.org") || url.contains("/2026/") {
                true => (200, "", "[]".to_owned()),
                false => (200, "", format!("[{}]", days.join(","))),
            },
        );
    let source = |country: &str, region: Option<&str>| {
        Source::Holidays(Holidays {
            country: country.to_owned(),
            region: region.map(str::to_owned),
            group: None,
            school: false,
        })
    };
    let (events, _) = load(&server, vec![source("GB", Some("GB-ENG"))], "es");
    assert_eq!(events, ["2027-01-01 New Year", "2027-03-26 Good Friday"]);
    let (events, _) = load(&server, vec![source("GB", Some("GB-SCT"))], "es");
    assert_eq!(events.len(), 3);
    server.asked();
    let (events, _) = load(&server, vec![source("ES", None)], "es");
    assert_eq!(events[0], "2027-01-01 New Year (own)");
    assert_eq!(server.asked().len(), 3);
}

#[test]
fn regions_are_offered_as_people_know_them() {
    let named = |code: &str, name: &str, children: &str| {
        format!(
            "{{\"code\":\"{code}\",\"name\":[{{\"language\":\"EN\",\"text\":\"{name}\"}}],\"children\":[{children}]}}"
        )
    };
    let server = Server::new(|url| {
        let body = match url {
            url if url.ends_with("/Subdivisions?countryIsoCode=DE") => [
                named("DE-MV", "Mecklenburg", ""),
                named("DE-BY", "Bavaria", &named("DE-BY-AU", "Augsburg", "")),
            ]
            .join(","),
            url if url.ends_with("/Groups?countryIsoCode=DE") => {
                named("DE-MV-BBS", "vocational", "")
            }
            url if url.contains("/Groups") => named("NL-NO", "North", ""),
            _ => named("NL-UT", "Utrecht", ""),
        };
        (200, "", format!("[{body}]"))
    });
    let names = |country: &str| {
        let regions = holidays::regions(&server, country, "en").unwrap();
        let regions = regions.into_iter().map(|its| {
            let codes = (its.code.unwrap_or_default(), its.group.unwrap_or_default());
            format!("{} {} {}", its.name, codes.0, codes.1)
        });
        regions.collect::<Vec<_>>()
    };
    let germany = [
        "Bavaria DE-BY ",
        "Bavaria: Augsburg DE-BY-AU ",
        "Mecklenburg: vocational DE-MV DE-MV-BBS",
    ];
    assert_eq!(names("DE"), germany);
    assert_eq!(names("NL"), ["North  NL-NO"]);
    server.asked();
    assert_eq!(names("GB")[0], "England GB-ENG ");
    assert!(names("JP").is_empty());
    assert!(server.asked().is_empty(), "nobody is asked for these");
}
