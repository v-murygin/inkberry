//! Connecting calendars, and the page of each, below the plugins that show events.

#[path = "common/site.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::fetch::Site;
use inkberry::fetch::caldav::{Found, Listed, Unfound};
use inkberry::fetch::device::Stranger;
use inkberry::fetch::ical::{Fault, Trial};
use inkberry::problems::Kind;
use inkberry::web::advice::{address, source};
use inkberry_core::app::{Event, Feed};
use inkberry_core::change::Refusal;
use inkberry_core::manifest::Manifest;
use inkberry_core::settings::{Calendar, Fingerprint, Holidays, Link, Settings, Source};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};
use tokio::time::{sleep, timeout};

use common::{
    ADDRESSES, Answer, CLUB, Call, FAMILY, WORK, World, lose_panel, screen, trial, with_calendars,
};

/// Everything that a page may show of these links is the name of the site.
const SECRETS: [&str; 3] = ["private-family", "secret-work", "secret-club"];
const ADD: &str = "/plugins/calendar/calendars/add";
const PROVIDERS: [&str; 5] = ["google", "apple", "icloud", "outlook", "other"];
/// A plugin that nobody has written.
const FERRIES: &str = r#"
id = "ferries"
api = 0
name = "Ferries"
update = "1h"
uses = ["calendars"]

[[settings]]
key = "trips"
label = "Trips"
type = "calendar"
default = []
"#;

fn settings(world: &World) -> Settings {
    world.state.lock().unwrap().setup.settings.clone()
}

/// What this plugin is set to show.
fn chosen(world: &World, plugin: &str) -> Value {
    let settings = settings(world);
    let mut screens = settings.screens.into_iter();
    let screen = screens.find(|its| its.id == plugin).unwrap();
    screen.settings["calendar"].clone()
}

fn names(world: &World) -> Vec<String> {
    let calendars = settings(world).calendars.into_iter();
    calendars.map(|calendar| calendar.name).collect()
}

fn encoded(fields: &[(&str, &str)]) -> String {
    let mut text = form_urlencoded::Serializer::new(String::new());
    text.extend_pairs(fields).finish()
}

fn post(world: &World, address: &str, fields: &[(&str, &str)]) -> Answer {
    world.post(address, &encoded(fields))
}

fn paste(world: &World, link: &str) -> Answer {
    post(
        world,
        "/calendars/try",
        &[("from", "calendar"), ("link", link)],
    )
}

fn plain(html: &str) -> String {
    let codes = [
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&#x2f;", "/"),
        ("&amp;", "&"),
    ];
    let codes = codes.into_iter();
    codes.fold(html.to_owned(), |text, (code, letter)| {
        text.replace(code, letter)
    })
}

fn page(world: &World, address: &str) -> String {
    let answer = world.get(address);
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    plain(&answer.text())
}

/// The words of a page, without its tags and what they hide.
fn words(html: &str) -> String {
    let parts = html
        .split('<')
        .map(|part| part.split_once('>').map_or("", |(_, words)| words));
    parts
        .collect::<Vec<_>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first value of a hidden field.
fn hidden(html: &str, name: &str) -> String {
    let field = format!("name=\"{name}\" value=\"");
    let (_, rest) = html
        .split_once(&field)
        .unwrap_or_else(|| panic!("no {name}"));
    rest.split_once('"').unwrap().0.to_owned()
}

fn number(answer: &Answer) -> String {
    assert_eq!(answer.status, StatusCode::OK);
    hidden(&answer.text(), "tried")
}

/// The boxes of a page with this name, and whether they are ticked.
fn boxes(html: &str, name: &str) -> Vec<(String, bool)> {
    let tag = format!("<input type=\"checkbox\" name=\"{name}\" value=\"");
    let boxes = html.split(&*tag).skip(1);
    let boxes = boxes.map(|rest| {
        let (value, rest) = rest.split_once('"').unwrap();
        (
            value.to_owned(),
            rest.split('>').next().unwrap().contains("checked"),
        )
    });
    boxes.collect()
}

#[test]
fn a_calendar_is_added() {
    let world = with_calendars();
    *world.trial.lock().unwrap() = Ok(trial(Some("Club")));
    let found = paste(&world, "webcal://club.example/feeds/secret-club.ics");
    assert_eq!(
        world.calls(),
        [Call::Try(CLUB.to_owned())],
        "nothing is saved"
    );
    let text = plain(&found.text());
    let said = words(&text);
    let events = "The next events Today 17:00 Training Wed 30 11:00 Match Tue 5 17:00 Busy \
                  Sat 9 all day Fair Mon 1 Mar 08:00 Trip";
    assert!(said.contains(events), "{said}");
    assert!(
        !said.contains("Sixth") && text.contains("value=\"Club\""),
        "{said}"
    );
    let ticked = [("calendar", true), ("today", true)];
    assert_eq!(
        boxes(&text, "in"),
        ticked.map(|(id, is)| (id.to_owned(), is))
    );

    let number = number(&found);
    let fields = [
        ("from", "calendar"),
        ("tried", &*number),
        ("name", " Rowing "),
        ("in", "calendar"),
        ("in", "today"),
    ];
    let answer = post(&world, "/calendars/add", &fields);
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), "/plugins/calendar/calendars?saved");
    let calls = world.calls();
    assert!(matches!(&calls[..], [Call::Change(_)]), "{calls:?}");
    let added = settings(&world).calendars.pop().unwrap();
    assert_eq!(
        (&*added.name, added.source.link().unwrap().url()),
        ("Rowing", CLUB)
    );
    let list = world.get("/plugins/calendar/calendars?saved=draws");
    assert_eq!(
        list.header(LOCATION),
        "/plugins/calendar?saved=draws#calendars"
    );
    let plugin = words(&page(&world, "/plugins/calendar?saved=draws"));
    assert!(plugin.contains("Rowing club.example Change"), "{plugin}");

    let nothing = Trial {
        events: Vec::new(),
        ..trial(None)
    };
    *world.trial.lock().unwrap() = Ok(nothing);
    let empty = paste(&world, "https://town.example/holidays.ics");
    let said = words(&plain(&empty.text()));
    assert!(
        said.contains("It has no events in the next 100 days."),
        "{said}"
    );
    let fields = [
        ("from", "calendar"),
        ("tried", &*self::number(&empty)),
        ("name", "Town"),
    ];
    post(&world, "/calendars/add", &fields);
    assert_eq!(names(&world), ["Family", "Work", "Rowing", "Town"]);

    world.calls();
    for from in ["", "nobody", "weather", "../x"] {
        for address in [
            "/calendars/try",
            "/calendars/add",
            "/calendars/new-link",
            "/calendars/again",
        ] {
            let answer = post(&world, address, &[("from", from), ("link", CLUB)]);
            assert_eq!(answer.header(LOCATION), "/plugins", "{address} {from}");
        }
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn a_new_calendar_is_shown_where_one_wants() {
    for (ticked, calendar, today) in [
        (
            &["calendar", "today"][..],
            json!([]),
            json!(["Family", "Club"]),
        ),
        (&["calendar"], json!([]), json!(["Family"])),
        (
            &["today"],
            json!(["Family", "Work"]),
            json!(["Family", "Club"]),
        ),
        (&[], json!(["Family", "Work"]), json!(["Family"])),
    ] {
        let world = with_calendars();
        *world.trial.lock().unwrap() = Ok(trial(None));
        let number = number(&paste(&world, CLUB));
        let mut fields = vec![("from", "today"), ("tried", &*number), ("name", "Club")];
        fields.extend(ticked.iter().map(|&id| ("in", id)));
        post(&world, "/calendars/add", &fields);
        let after = (chosen(&world, "calendar"), chosen(&world, "today"));
        assert_eq!(after, (calendar, today), "{ticked:?}");
    }

    // One plugin with events, or the first calendar: there is nothing to choose.
    let one = with_calendars();
    one.state.lock().unwrap().setup.settings.screens.pop();
    let first = with_calendars();
    first.state.lock().unwrap().setup.settings.calendars.clear();
    for (world, ids) in [(one, &["calendar"][..]), (first, &["calendar", "today"])] {
        *world.trial.lock().unwrap() = Ok(trial(None));
        let text = paste(&world, CLUB).text();
        assert_eq!(boxes(&text, "in"), []);
        for id in ids {
            let field = format!("<input type=\"hidden\" name=\"in\" value=\"{id}\">");
            assert!(text.contains(&field), "{id}");
        }
    }
}

/// What people paste, and the address in it.
const PASTED: [(&str, Option<&str>); 32] = [
    ("https://a.example/x.ics", Some("https://a.example/x.ics")),
    (
        "  https://a.example/x.ics\n",
        Some("https://a.example/x.ics"),
    ),
    ("http://a.example/x.ics", Some("http://a.example/x.ics")),
    ("HTTP://A.example/X.ics", Some("http://A.example/X.ics")),
    ("webcal://a.example/x.ics", Some("https://a.example/x.ics")),
    ("webcals://a.example/x.ics", Some("https://a.example/x.ics")),
    ("WebCal://a.example/x", Some("https://a.example/x")),
    ("a.example/x.ics", Some("https://a.example/x.ics")),
    ("a.example", Some("https://a.example")),
    ("a.example:8443/x", Some("https://a.example:8443/x")),
    (
        "https://a.example:8443/x?y=1#z",
        Some("https://a.example:8443/x?y=1#z"),
    ),
    (
        "Here it is: https://a.example/x.ics. Bye!",
        Some("https://a.example/x.ics"),
    ),
    (
        "(see https://a.example/x.ics)",
        Some("https://a.example/x.ics"),
    ),
    ("<https://a.example/x.ics>", Some("https://a.example/x.ics")),
    (
        "«webcal://a.example/x.ics»",
        Some("https://a.example/x.ics"),
    ),
    ("“a.example/x.ics”", Some("https://a.example/x.ics")),
    (
        "https://школа.example/план.ics",
        Some("https://школа.example/план.ics"),
    ),
    (
        "https://a.example/x https://b.example/y",
        Some("https://a.example/x"),
    ),
    (
        "https://me:word@a.example/x",
        Some("https://me:word@a.example/x"),
    ),
    ("https://10.0.0.7/x.ics", Some("https://10.0.0.7/x.ics")),
    (
        "https://a.example/?to=me@b.example",
        Some("https://a.example/?to=me@b.example"),
    ),
    (
        "a.example/me@b.example.ics",
        Some("https://a.example/me@b.example.ics"),
    ),
    ("", None),
    ("   ", None),
    ("the school calendar", None),
    ("calendar", None),
    ("me@a.example", None),
    ("mailto:me@a.example", None),
    ("ftp://a.example/x.ics", None),
    ("https://", None),
    ("at 10.30", None),
    ("29.12.2026", None),
];

#[test]
fn any_link_will_do() {
    let world = with_calendars();
    *world.trial.lock().unwrap() = Ok(trial(None));
    for (pasted, expected) in PASTED {
        assert_eq!(address(pasted).as_deref(), expected, "{pasted}");
    }
    for (pasted, expected) in [
        // Pasted on the page of another provider, which does not matter.
        (format!("{FAMILY}?more=1"), format!("{FAMILY}?more=1")),
        (
            "Our link: webcal://club.example/feeds/secret-club.ics, bye".to_owned(),
            CLUB.to_owned(),
        ),
        (
            "club.example/feeds/secret-club.ics".to_owned(),
            CLUB.to_owned(),
        ),
    ] {
        world.calls();
        assert_eq!(paste(&world, &pasted).status, StatusCode::OK, "{pasted}");
        assert_eq!(world.calls(), [Call::Try(expected)]);
    }
}

#[cfg(feature = "scripts")]
#[test]
fn the_script_finds_the_same_address() {
    use rquickjs::{CatchResultExt, Context, Runtime};

    let pages = concat!(env!("CARGO_MANIFEST_DIR"), "/pages/js/link.js");
    let script = std::fs::read_to_string(pages).unwrap();
    let texts: Vec<_> = PASTED.iter().map(|(text, _)| text).collect();
    let texts = serde_json::to_string(&texts).unwrap();
    let source = format!(
        "const $$ = () => [];\n{script}\nJSON.stringify({texts}.map(text => address(text)))"
    );
    let context = Context::full(&Runtime::new().unwrap()).unwrap();
    let found: String = context.with(|ctx| {
        let found = ctx.eval(source).catch(&ctx);
        found.unwrap_or_else(|error| panic!("{error}"))
    });
    let found: Vec<Option<String>> = serde_json::from_str(&found).unwrap();
    for ((text, expected), found) in PASTED.into_iter().zip(found) {
        assert_eq!(found.as_deref(), expected, "{text}");
    }
}

#[test]
fn every_provider_has_its_steps() {
    let mut world = with_calendars();
    let sites = [
        ("google", "https://calendar.google.com/"),
        ("icloud", "https://www.icloud.com/"),
        ("outlook", "https://outlook.live.com/"),
    ];
    for lang in common::langs() {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        world.accepts = lang.to_owned();
        for provider in PROVIDERS {
            let page = page(&world, &format!("{ADD}/{provider}"));
            let (_, steps) = page.split_once("<ol class=\"steps\">").unwrap();
            let steps: Vec<_> = steps
                .split("</ol>")
                .next()
                .unwrap()
                .split("<li>")
                .skip(1)
                .collect();
            assert!(steps.len() >= 2, "{provider}");
            for step in steps {
                let (text, drawing) = step.split_once("<svg class=\"draw\"").unwrap();
                assert!(words(text).len() > 20, "{provider}: {text}");
                assert!(drawing.contains("aria-hidden=\"true\""));
            }
            let away: Vec<_> = page
                .split("<a ")
                .filter(|link| link.contains("target="))
                .collect();
            let site = sites.iter().find(|(its, _)| *its == provider);
            assert_eq!(away.len(), usize::from(site.is_some()), "{provider}");
            for (link, (_, site)) in away.iter().zip(site) {
                assert!(link.contains(&format!("href=\"{site}")), "{link}");
                assert!(link.contains("target=\"_blank\" rel=\"noopener noreferrer\""));
            }
            // The same field as everywhere.
            assert!(page.contains("action=\"/calendars/try\""), "{provider}");
            assert!(
                page.contains("name=\"from\" value=\"calendar\""),
                "{provider}"
            );
        }
    }
    world.state.lock().unwrap().setup.settings.lang = None;
    world.accepts = "en".to_owned();
    let google = page(&world, &format!("{ADD}/google"));
    for part in [
        "<b>inkberry.local:8080</b>",
        "<b>192.0.2.10:8080</b>",
        "action=\"/code\"",
        "button A",
    ] {
        assert!(google.contains(part), "{part}");
    }
    lose_panel(&world, Kind::NotFound);
    assert!(!page(&world, &format!("{ADD}/google")).contains("/code"));
    world.state.lock().unwrap().problems.clear();
    world.state.lock().unwrap().setup.panel.buttons.clear();
    assert!(!page(&world, &format!("{ADD}/google")).contains("on the frame"));
    assert_eq!(
        world.get(&format!("{ADD}/yahoo")).status,
        StatusCode::NOT_FOUND
    );
}

#[test]
fn mistakes_are_explained() {
    let world = with_calendars();
    for (link, expected) in [
        (
            "https://calendar.google.com/calendar/u/0/r/settings",
            "the secret address",
        ),
        (
            "https://calendar.google.com/calendar/embed?src=x",
            "the secret address",
        ),
        (
            "https://calendar.google.com/calendar/u/0?cid=x",
            "the secret address",
        ),
        ("https://calendar.app.google/x", "the secret address"),
        (
            "https://outlook.live.com/owa/calendar/x/calendar.html",
            "the one called “ICS”",
        ),
        (
            "https://www.icloud.com/calendar",
            "Switch “Public Calendar” on",
        ),
        (
            "https://me:word@club.example/x.ics",
            "let the panel sign in",
        ),
        (
            "ftp://club.example/x.ics",
            "It begins with https or webcal.",
        ),
        ("the school calendar", "Copy the whole link"),
        ("", "Copy the whole link"),
        (FAMILY, "It is called “Family”."),
        (
            &format!(" {} ", FAMILY.replace("https", "webcal")),
            "It is called “Family”.",
        ),
    ] {
        let answer = paste(&world, link);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{link}");
        let said = words(&plain(&answer.text()));
        assert!(said.contains(expected), "{link}: {said}");
        assert_eq!(world.calls(), [], "{link}");
    }
    let public = "https://calendar.google.com/calendar/ical/x/public/basic.ics";
    let outlook = "https://outlook.live.com/owa/x";
    for (link, fault, expected) in [
        (CLUB, Fault::WebPage, "got an ordinary web page"),
        (CLUB, Fault::NotACalendar, "got something else"),
        (CLUB, Fault::NotFound, "there is no such calendar"),
        (CLUB, Fault::Forbidden, "This link needs a sign-in"),
        (CLUB, Fault::TooLarge, "This calendar is too large"),
        (CLUB, Fault::NoAnswer, "club.example does not answer"),
        (CLUB, Fault::Status(503), "club.example has a problem"),
        (CLUB, Fault::Status(503), "Its answer: 503"),
        (
            "http://club.example/x",
            Fault::NoAnswer,
            "Paste it with https",
        ),
        (public, Fault::NotFound, "Take the secret address"),
        (outlook, Fault::WebPage, "the one called “ICS”"),
    ] {
        *world.trial.lock().unwrap() = Err(fault);
        let answer = paste(&world, link);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{link}");
        let text = plain(&answer.text());
        assert!(
            words(&text).contains(expected),
            "{fault:?}: {}",
            words(&text)
        );
        assert!(text.contains("aria-invalid=\"true\"") && text.contains("Where to find the link"));
        assert_eq!(world.calls(), [Call::Try(link.to_owned())]);
    }
    let open = plain(&paste(&world, FAMILY).text());
    assert!(open.contains("href=\"/plugins/calendar/calendar?name=Family\""));

    for (link, expected) in [
        (FAMILY, "Google"),
        (WORK, "Outlook"),
        ("webcal://p01-caldav.icloud.com/published/2/x", "iCloud"),
        ("https://user@Club.example:8443/x", "Club.example"),
        ("https://notgoogle.com/x", "notgoogle.com"),
        ("https://google.com.example/x", "google.com.example"),
    ] {
        assert_eq!(source(&Link::new(link).unwrap()), expected);
    }
}

#[test]
fn names_are_free_and_short() {
    let world = with_calendars();
    let long = "ж".repeat(60);
    for (own, link, expected) in [
        (
            None,
            "https://calendar.google.com/calendar/ical/y/private-x/basic.ics",
            "Google".to_owned(),
        ),
        (None, CLUB, "club.example".to_owned()),
        (Some("Family"), CLUB, "Family 2".to_owned()),
        (Some(&*long), CLUB, format!("{}…", "ж".repeat(39))),
    ] {
        *world.trial.lock().unwrap() = Ok(trial(own));
        let text = paste(&world, link).text();
        assert!(
            text.contains(&format!("type=\"text\" value=\"{expected}\"")),
            "{expected}"
        );
    }

    let number = number(&paste(&world, CLUB));
    let add = |name: &str| {
        let fields = [
            ("from", "calendar"),
            ("tried", &*number),
            ("name", name),
            ("in", "today"),
        ];
        post(&world, "/calendars/add", &fields)
    };
    for (name, expected) in [
        ("", "Give the calendar a name."),
        ("Work", "There is a calendar with this name already."),
        (&long[..82], "This is too long. The most is 40 characters."),
    ] {
        let answer = add(name);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{name}");
        let text = plain(&answer.text());
        assert!(
            text.contains(expected) && text.contains("id=\"wrong\""),
            "{name}"
        );
        assert!(
            text.contains(&format!("type=\"text\" value=\"{name}\"")),
            "{name}"
        );
        let ticked = [("calendar", false), ("today", true)];
        assert_eq!(
            boxes(&text, "in"),
            ticked.map(|(id, is)| (id.to_owned(), is))
        );
    }
    *world.saved.lock().unwrap() = Err(Refusal::NotSaved("full".to_owned()));
    let answer = add("Club");
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        answer
            .text()
            .contains("<button class=\"do main\" form=\"edit\">")
    );
    let saved = inkberry::web::site::Saved {
        screen: None,
        draws: None,
    };
    *world.saved.lock().unwrap() = Ok(saved);
    assert_eq!(names(&world).len(), 2);
    assert_eq!(
        add("Club").status,
        StatusCode::SEE_OTHER,
        "the trial still counts"
    );

    for count in 4..=20 {
        let link = Link::new(&format!("https://club.example/{count}")).unwrap();
        let name = count.to_string();
        let calendars = &mut world.state.lock().unwrap().setup.settings.calendars;
        calendars.push(Calendar {
            name,
            source: Source::Link(link),
        });
    }
    let number = self::number(&paste(&world, "https://club.example/21"));
    let fields = [("from", "calendar"), ("tried", &*number), ("name", "21")];
    let one_more = post(&world, "/calendars/add", &fields);
    assert_eq!(one_more.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        one_more
            .text()
            .contains("The list holds at most 20 calendars.")
    );
}

#[test]
fn a_link_is_shown_to_nobody() {
    let world = with_calendars();
    let mut pages = Vec::new();
    for fault in [Fault::WebPage, Fault::NoAnswer] {
        *world.trial.lock().unwrap() = Err(fault);
        pages.push(paste(&world, CLUB));
        let fields = [("from", "calendar"), ("replace", "Work"), ("link", CLUB)];
        pages.push(post(&world, "/calendars/try", &fields));
        pages.push(post(
            &world,
            "/calendars/again",
            &[("from", "today"), ("name", "Work")],
        ));
    }
    *world.trial.lock().unwrap() = Ok(trial(None));
    pages.push(paste(&world, FAMILY));
    let found = paste(&world, CLUB);
    let number = number(&found);
    pages.push(found);
    let wrong = [("from", "calendar"), ("tried", &*number), ("name", "Work")];
    pages.push(post(&world, "/calendars/add", &wrong));
    let right = [("from", "calendar"), ("tried", &*number), ("name", "Club")];
    pages.push(post(&world, "/calendars/add", &right));
    let rename = "change=calendar-name&from=calendar&name=Club&to=Work&seen=1&link=secret-club";
    pages.push(world.post("/change", rename));
    let own = ["calendar", "today"].into_iter().flat_map(|from| {
        let names = ["Family", "Work", "Club"];
        let names = names.map(|name| format!("/plugins/{from}/calendar?name={name}"));
        let steps = PROVIDERS.map(|its| format!("/plugins/{from}/calendars/add/{its}"));
        let rest = [
            format!("/plugins/{from}"),
            format!("/plugins/{from}/calendars/add"),
        ];
        [&names[..], &steps, &rest].concat()
    });
    let all = ADDRESSES.iter().map(|its| its.to_string()).chain(own);
    let others = ["/status", "/plugins/add/calendar"].map(str::to_owned);
    pages.extend(all.chain(others).map(|address| world.get(&address)));
    assert!(pages.len() > 40);
    for page in pages {
        let text = page.text() + page.header(LOCATION);
        for secret in SECRETS {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
    for tried in world.calls() {
        let is_hidden = |text: &str| SECRETS.iter().all(|secret| !text.contains(secret));
        assert!(matches!(tried, Call::Try(_)) || is_hidden(&format!("{tried:?}")));
    }
}

#[test]
fn a_trial_belongs_to_its_phone() {
    let world = with_calendars();
    *world.trial.lock().unwrap() = Ok(trial(None));
    let other = {
        let mut auth = world.auth.lock().unwrap();
        let code = auth.code(Duration::ZERO, true, false);
        let today = "2026-12-29".parse().ok();
        let from = [127, 0, 0, 1].into();
        auth.sign_in(&code, from, "Android", None, Duration::ZERO, today)
            .unwrap()
    };
    let add = |token: &str, number: &str| {
        world.calls();
        let form = encoded(&[("from", "calendar"), ("tried", number), ("name", "Club")]);
        let answer = world.ask(
            "POST",
            "/calendars/add",
            &format!("inkberry={token}"),
            &form,
        );
        (answer.status, plain(&answer.text()))
    };
    let is_refused = |token: &str, number: &str| {
        let (status, text) = add(token, number);
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(text.contains("Begin once more") && text.contains("/calendars/try"));
        assert_eq!(world.calls(), []);
    };
    let first = number(&paste(&world, CLUB));
    let second = number(&paste(&world, CLUB));
    assert!(first != second && first.len() == 32);
    is_refused(&other, &first);
    is_refused(&world.token, "0");
    is_refused(&world.token, "");
    assert_eq!(add(&world.token, &first).0, StatusCode::SEE_OTHER);
    is_refused(&world.token, &first);
    world.now.lock().unwrap().steady += Duration::from_secs(600);
    is_refused(&world.token, &second);

    // At most ten wait.
    let numbers: Vec<_> = (0..11)
        .map(|count| number(&paste(&world, &format!("https://town.example/{count}"))))
        .collect();
    is_refused(&world.token, &numbers[0]);
    let last = encoded(&[
        ("from", "calendar"),
        ("tried", &*numbers[1]),
        ("name", "Town"),
    ]);
    assert_eq!(
        world.post("/calendars/add", &last).status,
        StatusCode::SEE_OTHER
    );

    // One that was tried as a new link is no new calendar.
    let fields = [
        ("from", "calendar"),
        ("replace", "Work"),
        ("link", "https://town.example/x"),
    ];
    is_refused(
        &world.token,
        &number(&post(&world, "/calendars/try", &fields)),
    );
}

#[test]
fn a_new_link_keeps_the_name() {
    let world = with_calendars();
    *world.trial.lock().unwrap() = Ok(trial(Some("Club")));
    let page = page(&world, "/plugins/today/calendar?name=Work");
    assert!(page.contains("name=\"replace\" value=\"Work\""));
    let try_it = |link: &str| {
        let fields = [("from", "today"), ("replace", "Work"), ("link", link)];
        post(&world, "/calendars/try", &fields)
    };
    let found = try_it(CLUB);
    let said = words(&plain(&found.text()));
    assert!(
        said.contains("“Work” opens again") && said.contains("Training"),
        "{said}"
    );
    let late = try_it("https://town.example/x");
    let save = |number: &str| {
        let fields = [("from", "today"), ("tried", number), ("replace", "Work")];
        post(&world, "/calendars/new-link", &fields)
    };
    let answer = save(&number(&found));
    assert_eq!(
        answer.header(LOCATION),
        "/plugins/today/calendar?name=Work&saved"
    );
    let after = settings(&world);
    assert_eq!(
        after.calendar("Work").unwrap().source.link().unwrap().url(),
        CLUB
    );
    assert_eq!(names(&world), ["Family", "Work"]);
    assert_eq!(
        (chosen(&world, "calendar"), chosen(&world, "today")),
        (json!([]), json!(["Family"]))
    );
    assert!(
        world.state.lock().unwrap().problems.is_empty(),
        "the mark is gone"
    );

    // Somebody else was faster.
    let number = number(&late);
    let asked = save(&number);
    assert_eq!(asked.status, StatusCode::CONFLICT);
    let said = words(&plain(&asked.text()));
    assert!(said.contains("Someone else has changed this"), "{said}");
    assert!(
        said.contains("club.example") && said.contains("town.example"),
        "{said}"
    );
    assert_eq!(
        settings(&world)
            .calendar("Work")
            .unwrap()
            .source
            .link()
            .unwrap()
            .url(),
        CLUB
    );
    assert_eq!(
        save(&number).status,
        StatusCode::SEE_OTHER,
        "now it is known"
    );

    // The own link may be tried again, another calendar's may not.
    assert_eq!(try_it("https://town.example/x").status, StatusCode::OK);
    let taken = plain(&try_it(FAMILY).text());
    assert!(taken.contains("It is called “Family”.") && taken.contains("Name on the panel"));
    let gone = [("from", "today"), ("replace", "Nobody"), ("link", CLUB)];
    assert_eq!(
        post(&world, "/calendars/try", &gone).status,
        StatusCode::NOT_FOUND
    );
}

/// The form that gives a calendar a new name, as its page has it.
fn rename(world: &World, name: &str, to: &str) -> Answer {
    let address = format!("/plugins/calendar/calendar?{}", encoded(&[("name", name)]));
    let page = page(world, &address);
    let (_, form) = page.split_once("id=\"edit\"").unwrap();
    let fields = ["change", "seen", "name", "from"].map(|field| (field, hidden(form, field)));
    let mut fields: Vec<_> = fields
        .iter()
        .map(|(name, value)| (*name, &**value))
        .collect();
    fields.push(("to", to));
    post(world, "/change", &fields)
}

#[test]
fn a_new_name_is_used_everywhere() {
    let world = with_calendars();
    world.state.lock().unwrap().setup.settings.screens[2] =
        screen("today", json!(["Family", "Work"]));
    let answer = rename(&world, "Work", " Office ");
    assert_eq!(
        answer.header(LOCATION),
        "/plugins/calendar/calendar?name=Office&saved"
    );
    assert_eq!(names(&world), ["Family", "Office"]);
    assert_eq!(chosen(&world, "today"), json!(["Family", "Office"]));
    for (to, expected) in [
        ("", "Give the calendar a name."),
        ("Family", "There is a calendar with this name already."),
    ] {
        let answer = rename(&world, "Office", to);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{to}");
        let text = plain(&answer.text());
        assert!(
            text.contains(expected) && text.contains("id=\"wrong\""),
            "{text}"
        );
        assert!(
            text.contains("name=\"replace\" value=\"Office\""),
            "it is its page"
        );
    }
    let mut now = "Office".to_owned();
    for name in ["a/b?c", "add", "..", "a & b", "Büro №1"] {
        let answer = rename(&world, &now, name);
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{name}");
        let page = page(&world, answer.header(LOCATION));
        assert!(page.contains(&format!("<h1>{name}</h1>")), "{name}: {page}");
        now = name.to_owned();
    }

    // Somebody else has given it another name.
    let old = "change=calendar-name&from=calendar&name=Work&to=Office&seen=1";
    let gone = world.post("/change", old);
    assert_eq!(gone.status, StatusCode::CONFLICT);
    assert!(
        gone.text()
            .contains("Someone else has disconnected or renamed this calendar")
    );
}

#[test]
fn a_calendar_is_removed() {
    let world = with_calendars();
    world.state.lock().unwrap().problems.clear();
    let page = self::page(&world, "/plugins/today/calendar?name=Family");
    let (_, dialog) = page.split_once("role=\"alertdialog\"").unwrap();
    let said = words(dialog);
    assert!(said.contains("Disconnect “Family”?"), "{said}");
    assert!(
        said.contains("these plugins: “Calendar”, “Today”."),
        "{said}"
    );
    let work = self::page(&world, "/plugins/today/calendar?name=Work");
    assert!(words(&work).contains("these plugins: “Calendar”."));

    let form = ["change", "seen", "name", "from"].map(|field| (field, hidden(dialog, field)));
    let fields = form.each_ref().map(|(name, value)| (*name, &**value));
    let answer = post(&world, "/change", &fields);
    assert_eq!(answer.header(LOCATION), "/plugins/today/calendars?saved");
    assert_eq!(names(&world), ["Work"]);
    assert_eq!(
        (chosen(&world, "calendar"), chosen(&world, "today")),
        (json!([]), json!(["Family"]))
    );
    let none = "None. The calendar it showed was disconnected.";
    let today = self::page(&world, "/plugins/today");
    assert!(words(&today).contains(none));
    assert_eq!(
        boxes(&today, "settings.calendar"),
        [("Work".to_owned(), false)]
    );
    assert!(!words(&self::page(&world, "/plugins/calendar")).contains(none));
    assert_eq!(
        post(&world, "/change", &fields).status,
        StatusCode::SEE_OTHER,
        "twice"
    );

    // Saving another field keeps it so, and a box ends it.
    let save = |boxes: &str| {
        let name = hidden(&today, "settings.calendar");
        world.post(
            "/change",
            &format!("change=screen&id=today&plugin=today&seen=0&settings.calendar={name}{boxes}"),
        );
        let calls = world.calls();
        match calls.last() {
            Some(Call::Change(edit)) => format!("{:?}", edit.change),
            other => panic!("{other:?}"),
        }
    };
    assert!(save("").contains("[String(\"Family\")]"));
    assert!(
        save("&settings.calendar=Work").contains("\"calendar\": Array []"),
        "it is all there are"
    );
}

#[test]
fn events_and_messages_have_the_clock_of_12_hours() {
    let world = with_calendars();
    world.state.lock().unwrap().setup.settings.twelve_hours = true;
    let said = |html: &str| words(&plain(html)).replace('\u{202f}', " ");
    *world.trial.lock().unwrap() = Ok(trial(Some("Club")));
    let found = said(&paste(&world, "https://club.example/feeds/secret-club.ics").text());
    let events = "Today 5 PM Training Wed 30 11 AM Match Tue 5 5 PM Busy Sat 9 all day Fair";
    assert!(found.contains(events), "{found}");
    for (address, part) in [
        ("/plugins/today", "Next: today at 10 AM, Dentist"),
        (
            "/plugins/calendar/calendar?name=Work",
            "Since 28 December, 9:40 PM.",
        ),
    ] {
        let said = said(&page(&world, address));
        assert!(said.contains(part), "{part}: {said}");
    }
    let again = [("from", "calendar"), ("name", "Work")];
    let well = said(&post(&world, "/calendars/again", &again).text());
    assert!(well.contains("Last checked at 8:15 AM."), "{well}");
}

#[test]
fn a_calendar_is_checked_now() {
    let world = with_calendars();
    let check = |name| {
        post(
            &world,
            "/calendars/again",
            &[("from", "calendar"), ("name", name)],
        )
    };
    let first = page(&world, "/plugins/calendar/calendar?name=Work");
    let said = words(&first);
    for part in [
        "The calendar “Work” does not open",
        "Since 28 December, 21:40.",
        "outlook.live.com says that there is nothing at this address any more. This happens when",
        "It tries again within 1 hour.",
        "Paste a new link",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(first.contains("action=\"/calendars/again\""));

    *world.trial.lock().unwrap() = Err(Fault::NoAnswer);
    let still = check("Work");
    assert_eq!(still.status, StatusCode::OK);
    let said = words(&plain(&still.text()));
    assert!(said.contains("It still does not open"), "{said}");
    assert!(
        said.contains("does not answer. This will probably pass by itself"),
        "{said}"
    );
    assert_eq!(world.calls(), [Call::Try(WORK.to_owned())]);
    assert_eq!(
        world.state.lock().unwrap().problems[0].cause.kind,
        Kind::NoAnswer
    );

    *world.trial.lock().unwrap() = Ok(trial(None));
    world.now.lock().unwrap().steady += Duration::from_secs(59);
    assert!(words(&check("Work").text()).contains("It still does not open"));
    assert_eq!(world.calls(), [], "once a minute");
    world.now.lock().unwrap().steady += Duration::from_secs(1);
    let well = words(&plain(&check("Work").text()));
    assert!(well.contains("“Work” opens again"), "{well}");
    let lead = "Working. Source: Outlook. Last checked at 08:15.";
    assert!(well.contains(lead), "{well}");
    let renew = Call::Send(Event::Renew(Feed::Calendars));
    assert_eq!(world.calls(), [Call::Try(WORK.to_owned()), renew]);
    for address in ["/plugins", "/plugins/calendar", "/plugins/today"] {
        assert!(
            !page(&world, address).contains("class=\"bang\""),
            "{address}"
        );
    }

    // Nobody but the page hears of a trouble that the loop does not know.
    *world.trial.lock().unwrap() = Err(Fault::NotFound);
    assert!(words(&check("Family").text()).contains("does not open"));
    assert!(world.state.lock().unwrap().problems.is_empty());
    assert_eq!(check("Nobody").status, StatusCode::NOT_FOUND);
}

#[test]
fn a_calendar_marks_its_plugins() {
    let world = with_calendars();
    let state =
        |change: &dyn Fn(&mut Settings)| change(&mut world.state.lock().unwrap().setup.settings);
    let marked = |id: &str| {
        let page = page(&world, &format!("/plugins/{id}"));
        let way = format!("href=\"/plugins/{id}/calendar?name=Work\"");
        (page.contains("class=\"bang\""), page.contains(&way))
    };
    assert_eq!(marked("calendar"), (true, true));
    assert_eq!(
        marked("today"),
        (false, true),
        "its box leads there all the same"
    );
    state(&|settings| settings.screens[2] = screen("today", json!([])));
    assert_eq!(marked("today"), (true, true));
    let list = page(&world, "/plugins");
    for id in ["calendar", "today"] {
        assert!(
            list.contains(&format!("href=\"/plugins/{id}/calendar?name=Work\"")),
            "{id}"
        );
    }
}

#[test]
fn the_same_pages_for_any_plugin() {
    let world = with_calendars();
    {
        let mut state = world.state.lock().unwrap();
        let mut plugin = (*state.plugins["card"]).clone();
        plugin.manifest = Arc::new(Manifest::parse(FERRIES).unwrap());
        let manifest = plugin.manifest.clone();
        state.setup.plugins.insert("ferries".to_owned(), manifest);
        Arc::make_mut(&mut state.plugins).insert("ferries".to_owned(), Arc::new(plugin));
        state
            .setup
            .settings
            .screens
            .push(screen("ferries", json!([])));
    }
    *world.trial.lock().unwrap() = Ok(trial(None));
    let own = page(&world, "/plugins/ferries");
    assert_eq!(boxes(&own, "settings.trips").len(), 2);
    assert!(words(&own).contains("share this list: “Calendar”, “Today”, “Ferries”."));
    let mut addresses = vec!["calendars/add".to_owned(), "calendar?name=Work".to_owned()];
    addresses.extend(PROVIDERS.map(|its| format!("calendars/add/{its}")));
    for address in addresses {
        let page = page(&world, &format!("/plugins/ferries/{address}"));
        assert!(
            page.contains("name=\"from\" value=\"ferries\""),
            "{address}"
        );
        for other in ["calendar", "today"] {
            assert!(!page.contains(&format!("/plugins/{other}")), "{address}");
        }
        let ways = page.matches("href=\"/plugins/ferries").count();
        assert!(ways >= 1, "{address}");
    }
    let list = world.get("/plugins/ferries/calendars");
    assert_eq!(list.header(LOCATION), "/plugins/ferries#calendars");
    let fields = [("from", "ferries"), ("link", CLUB)];
    let number = number(&post(&world, "/calendars/try", &fields));
    let fields = [
        ("from", "ferries"),
        ("tried", &*number),
        ("name", "Club"),
        ("in", "ferries"),
    ];
    let answer = post(&world, "/calendars/add", &fields);
    assert_eq!(answer.header(LOCATION), "/plugins/ferries/calendars?saved");

    for address in [
        "calendars",
        "calendars/add",
        "calendar?name=Work",
        "calendars/add/google",
    ] {
        for id in ["weather", "nobody"] {
            let answer = world.get(&format!("/plugins/{id}/{address}"));
            assert_eq!(answer.header(LOCATION), "/plugins", "{id}/{address}");
        }
    }
    let gone = world.get("/plugins/ferries/calendar?name=Nobody");
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    assert_eq!(
        world.get("/plugins/add/calendar").status,
        StatusCode::OK,
        "it adds the plugin"
    );
}

#[test]
fn only_the_owner_changes_calendars() {
    let mut world = with_calendars();
    *world.trial.lock().unwrap() = Ok(trial(None));
    let number = number(&paste(&world, CLUB));
    world.calls();
    let before = settings(&world);
    let form = encoded(&[
        ("from", "calendar"),
        ("link", CLUB),
        ("tried", &number),
        ("name", "Work"),
    ]);
    for address in [
        "/calendars/try",
        "/calendars/add",
        "/calendars/new-link",
        "/calendars/again",
    ] {
        let stranger = world.ask("POST", address, "", &form);
        assert_eq!(stranger.status, StatusCode::UNAUTHORIZED, "{address}");
        for method in ["GET", "HEAD"] {
            let answer = world.ask(method, &format!("{address}?{form}"), &cookie(&world), &form);
            assert!(!answer.status.is_success(), "{method} {address}");
        }
    }
    world.origin = "https://evil.example".to_owned();
    for address in [
        "/calendars/try",
        "/calendars/add",
        "/calendars/new-link",
        "/calendars/again",
    ] {
        assert_eq!(
            world.post(address, &form).status,
            StatusCode::FORBIDDEN,
            "{address}"
        );
    }
    assert_eq!(world.calls(), []);
    assert_eq!(settings(&world), before);
}

fn cookie(world: &World) -> String {
    format!("inkberry={}", world.token)
}

#[test]
fn a_day_stands_once() {
    let world = with_calendars();
    let mut found = trial(None);
    found.events[2].first = found.events[1].first;
    *world.trial.lock().unwrap() = Ok(found);
    let page = paste(&world, CLUB).text();
    assert!(page.contains("<th scope=\"row\">Wed 30</th>"), "{page}");
    let again = "<th scope=\"row\"><span class=\"unseen\">Wed 30</span></th>";
    assert_eq!(page.matches(again).count(), 1);
}

#[test]
fn a_plugin_chooses_its_calendars() {
    let world = with_calendars();
    let own = page(&world, "/plugins/today");
    let ticked = [("Family", true), ("Work", false)];
    assert_eq!(
        boxes(&own, "settings.calendar"),
        ticked.map(|(name, is)| (name.to_owned(), is))
    );
    assert!(own.contains("<input type=\"hidden\" name=\"settings.calendar\" value=\"\">"));
    let said = words(&own);
    for part in [
        "Which calendars to show",
        "Family Google. Next: today at 10:00, Dentist Change",
        "Work Has not opened since yesterday Repair",
        "Connect a calendar",
        "All plugins with events share this list: “Calendar”, “Today”.",
    ] {
        assert!(said.contains(part), "{part}: {said}");
    }
    let all = page(&world, "/plugins/calendar");
    assert!(
        boxes(&all, "settings.calendar").iter().all(|(_, is)| *is),
        "none means all"
    );

    let choose = |boxes: &str| {
        let page = page(&world, "/plugins/today");
        let (_, form) = page.split_once("id=\"edit\"").unwrap();
        let seen = hidden(form, "seen");
        let form = format!("change=screen&id=today&plugin=today&seen={seen}{boxes}");
        assert_eq!(world.post("/change", &form).status, StatusCode::SEE_OTHER);
        chosen(&world, "today")
    };
    let field = |name: &str| format!("&settings.calendar={name}");
    assert_eq!(choose(""), json!(["Family"]), "a form without the setting");
    assert_eq!(choose(&(field("") + &field("Work"))), json!(["Work"]));
    assert_eq!(
        choose(&(field("") + &field("Family") + &field("Work"))),
        json!([])
    );
    assert_eq!(choose(&(field("") + &field("Work"))), json!(["Work"]));
    assert_eq!(choose(&field("")), json!([]));

    // While it is being added, nothing leads away from what was typed.
    let new = page(&world, "/plugins/add/today");
    assert_eq!(boxes(&new, "settings.calendar").len(), 2);
    assert!(!new.contains("/calendars/add") && !new.contains("calendar?name="));
    world.state.lock().unwrap().setup.settings.calendars.clear();
    let empty = page(&world, "/plugins/today");
    assert!(words(&empty).contains("None yet."));
    assert!(empty.contains(&format!(
        "<a class=\"do main\" href=\"{}\"",
        ADD.replacen("calendar/", "today/", 1)
    )));
}

const PASSWORD: &str = "pass-wörd";

fn sign_in(world: &World, more: &[(&str, &str)]) -> Answer {
    let fields = [("from", "calendar"), ("user", "mila")];
    post(world, "/calendars/sign-in", &[&fields, more].concat())
}

/// What a sign-in at "cloud.example" finds.
fn at_server(names: &[&str]) -> Listed {
    let found = |name: &&str| Found {
        name: (*name).to_owned(),
        address: Link::new(&format!("https://cloud.example/{name}/")).unwrap(),
    };
    Listed {
        calendars: names.iter().map(found).collect(),
        is_all: true,
    }
}

/// No answer may have the password, whatever comes of it.
fn without_password(answer: &Answer) -> String {
    let text = plain(&answer.text());
    assert!(
        !text.contains(PASSWORD) && !text.contains("w%C3%B6rd"),
        "{text}"
    );
    text
}

#[test]
fn a_password_is_typed_once_and_shown_to_nobody() {
    let world = with_calendars();
    let typed = [("address", "cloud.example"), ("secret.password", PASSWORD)];
    for (fault, expected) in [
        (Fault::Forbidden, "The name or the password is not right"),
        (Fault::Digest, "The panel cannot sign in there"),
        (Fault::NoAnswer, "cloud.example does not answer"),
        (Fault::Status(500), "Its answer: 500"),
        (Fault::NotFound, "No calendars were found"),
    ] {
        *world.server.lock().unwrap() = Err(fault.into());
        let answer = sign_in(&world, &typed);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        let text = without_password(&answer);
        assert!(words(&text).contains(expected), "{text}");
        assert!(text.contains("value=\"cloud.example\"") && text.contains("value=\"mila\""));
    }
    for (field, value, expected) in [
        ("address", "two words", "This is not a full address."),
        ("user", "", "Enter your name at this service."),
        ("secret.password", "", "Enter the password."),
    ] {
        world.calls();
        let mut fields = vec![("user", "mila"), typed[0], typed[1]];
        fields.iter_mut().find(|its| its.0 == field).unwrap().1 = value;
        fields.push(("from", "calendar"));
        let answer = post(&world, "/calendars/sign-in", &fields);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        let text = without_password(&answer);
        assert!(words(&text).contains(expected), "{field}: {text}");
        assert_eq!(world.calls(), [], "{field}");
    }

    *world.server.lock().unwrap() = Ok(at_server(&["Choir", "Family", "Trips"]));
    let answer = sign_in(&world, &typed);
    let calls = world.calls();
    assert!(matches!(&calls[..], [Call::SignIn(_, password)] if password == PASSWORD));
    let text = without_password(&answer);
    let is_on = |on: [bool; 3]| [0, 1, 2].map(|at| (at.to_string(), on[at])).to_vec();
    assert_eq!(boxes(&text, "calendar"), is_on([false; 3]));
    let number = number(&answer);
    let choose = |number: &str, ticked: &[&str]| {
        let mut fields = vec![("from", "calendar"), ("tried", number), ("in", "calendar")];
        fields.extend(ticked.iter().map(|&place| ("calendar", place)));
        post(&world, "/calendars/choose", &fields)
    };
    let none = choose(&number, &[]);
    assert!(words(&without_password(&none)).contains("Tick at least one calendar."));
    let saved = choose(&number, &["0", "1"]);
    assert_eq!(saved.header(LOCATION), "/plugins/calendar/calendars?saved");
    let names = |world: &World| {
        let calendars = settings(world).calendars.into_iter();
        calendars.map(|its| its.name).collect::<Vec<_>>()
    };
    assert_eq!(names(&world), ["Family", "Work", "Choir", "Family 2"]);
    let account = settings(&world).accounts.remove(0);
    assert_eq!(account.password.reveal(), PASSWORD);
    let twice = choose(&number, &["0"]);
    assert!(words(&without_password(&twice)).contains("Begin once more"));

    let own = page(&world, "/plugins/calendar/calendar?name=Choir");
    let again = format!("{ADD}/sign-in?account={}", account.id);
    assert!(own.contains(&format!("href=\"{again}\"")), "{own}");
    let form = world.get(&again);
    let text = without_password(&form);
    assert!(
        words(&text).contains("Saved. No page shows it again."),
        "{text}"
    );
    assert!(text.contains("value=\"https://cloud.example\""), "{text}");

    // The saved password goes to the old site only.
    world.calls();
    let known = ("account", &*account.id);
    let moved = [
        known,
        ("address", "https://evil.example"),
        ("secret.password", ""),
    ];
    let moved = sign_in(&world, &moved);
    assert!(words(&without_password(&moved)).contains("So enter the password for it"));
    assert_eq!(world.calls(), []);
    *world.server.lock().unwrap() = Ok(at_server(&["Choir", "Trips"]));
    let same = [
        known,
        ("address", "https://cloud.example/"),
        ("secret.password", ""),
    ];
    let answer = sign_in(&world, &same);
    assert!(matches!(&world.calls()[..], [Call::SignIn(_, password)] if password == PASSWORD));
    let text = without_password(&answer);
    assert_eq!(boxes(&text, "calendar"), is_on([true, false, false])[..2]);
    assert!(
        words(&text).contains("No longer there: “Family 2”."),
        "{text}"
    );
    choose(&self::number(&answer), &["1"]);
    assert_eq!(names(&world), ["Family", "Work", "Trips"]);
    for address in ADDRESSES {
        without_password(&world.get(address));
    }
    assert!(!format!("{:?}", settings(&world)).contains(PASSWORD));
}

/// Each has an address of its own, and the server does not say what else there is.
#[test]
fn single_calendars_of_an_account_stay() {
    let world = with_calendars();
    let connect = |name: &str, account: Option<&str>| {
        let address = format!("https://cloud.example/{name}/");
        *world.server.lock().unwrap() = Ok(Listed {
            is_all: false,
            ..at_server(&[name])
        });
        let mut fields = vec![("address", &*address), ("secret.password", PASSWORD)];
        fields.extend(account.map(|id| ("account", id)));
        let found = sign_in(&world, &fields);
        let text = without_password(&found);
        assert!(!words(&text).contains("No longer there"), "{text}");
        let number = number(&found);
        let boxes = boxes(&text, "calendar");
        assert!(boxes.iter().all(|(_, is_on)| *is_on), "{boxes:?}");
        let mut fields = vec![("from", "calendar"), ("tried", &*number)];
        fields.extend(boxes.iter().map(|(place, _)| ("calendar", &**place)));
        post(&world, "/calendars/choose", &fields).next();
    };
    connect("Choir", None);
    connect("Trips", None);
    let id = settings(&world).accounts[0].id.clone();
    connect("School", Some(&id));
    let settings = settings(&world);
    assert_eq!(settings.accounts.len(), 1);
    let mut own: Vec<_> = settings
        .calendars
        .iter()
        .filter_map(|its| match &its.source {
            Source::Account(at) => Some((&*its.name, at.address.url())),
            _ => None,
        })
        .collect();
    own.sort_unstable();
    assert_eq!(
        own,
        [
            ("Choir", "https://cloud.example/Choir/"),
            ("School", "https://cloud.example/School/"),
            ("Trips", "https://cloud.example/Trips/"),
        ]
    );
}

/// With a folder of its own. Gives that of the uploaded calendars.
fn with_folder(test: &str) -> (World, PathBuf) {
    let world = with_calendars();
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("calendars-{test}"));
    let _ = fs::remove_dir_all(&data); // an error means that there was none
    world.state.lock().unwrap().data.clone_from(&data);
    *world.trial.lock().unwrap() = Ok(trial(None));
    (world, data.join("calendars"))
}

fn paused() -> Runtime {
    let mut runtime = Builder::new_current_thread();
    runtime.enable_time().start_paused(true).build().unwrap()
}

const UPLOAD: &str = "/calendars/file/calendar";

#[test]
fn a_file_stays_when_the_phone_goes() {
    let (world, files) = with_folder("gone");
    paused().block_on(async {
        let found = world.send_calendar(UPLOAD, "a calendar").await;
        let number = number(&found);
        let fields = [("from", "calendar"), ("tried", &*number), ("name", "Club")];
        world.is_slow.store(true, Ordering::SeqCst);
        let form = encoded(&fields);
        let saving = world.send("POST", "/calendars/add", &form);
        let gone = timeout(Duration::from_secs(1), saving).await;
        assert!(gone.is_err());
        let late = std::mem::take(&mut *world.late.lock().unwrap());
        assert_eq!(late.len(), 1);
        late.into_iter().for_each(|answer| answer());
        sleep(Duration::from_secs(1)).await;
        let saved = settings(&world).calendars.pop().unwrap();
        let Source::File(file) = saved.source else {
            panic!("{saved:?}")
        };
        assert!(files.join(file).exists());
    });
}

/// Like a password, which goes the same way.
#[test]
fn a_file_goes_without_a_visit() {
    let (world, files) = with_folder("unused");
    let count = || fs::read_dir(&files).unwrap().count();
    paused().block_on(async {
        number(&world.send_calendar(UPLOAD, "a calendar").await);
        for (seconds, left) in [(590, 1), (20, 0)] {
            let passed = Duration::from_secs(seconds);
            world.now.lock().unwrap().steady += passed;
            sleep(passed).await;
            assert_eq!(count(), left, "after {seconds}");
        }
    });
}

#[test]
fn a_server_at_home_is_compared_before_it_gets_a_password() {
    let world = with_calendars();
    let site = Site::of("https://192.168.1.5:5232").unwrap();
    let fingerprint: Fingerprint = ["AB"; 32].join(":").parse().unwrap();
    *world.server.lock().unwrap() = Err(Unfound {
        fault: Fault::Stranger,
        stranger: Some(Stranger { site, fingerprint }),
    });
    let typed = [
        ("address", "https://192.168.1.5:5232"),
        ("secret.password", PASSWORD),
    ];
    let answer = sign_in(&world, &typed);
    let text = without_password(&answer);
    assert!(text.contains(&fingerprint.to_string()), "{text}");
    assert!(words(&text).contains("neither your name nor your password"));
    world.calls();
    *world.server.lock().unwrap() = Ok(at_server(&["Choir"]));
    let agreed = [("from", "calendar"), ("tried", &*number(&answer))];
    let answer = post(&world, "/calendars/trust", &agreed);
    let calls = world.calls();
    let [Call::SignIn(account, _)] = &calls[..] else {
        panic!("{calls:?}")
    };
    let trusted = account.trusted.values().collect::<Vec<_>>();
    assert_eq!(trusted, [&fingerprint]);
    assert_eq!(boxes(&without_password(&answer), "calendar").len(), 1);
    let twice = post(&world, "/calendars/trust", &agreed);
    assert_eq!(twice.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(world.calls(), []);
}

#[test]
fn holidays_are_chosen_by_country_and_region() {
    let world = with_calendars();
    *world.trial.lock().unwrap() = Ok(trial(None));
    let first = page(&world, &format!("{ADD}/holidays"));
    assert!(
        first.contains(">Germany</option>") && first.contains("ODbL"),
        "{first}"
    );
    let ask = |fields: &[(&str, &str)]| {
        let fields = [&[("from", "calendar")], fields].concat();
        post(&world, "/calendars/holidays", &fields)
    };
    let second = plain(&ask(&[("country", "DE")]).text());
    assert!(second.contains(">Bavaria</option>") && second.contains("name=\"school\""));
    assert_eq!(world.calls(), []);
    let school = [("country", "DE"), ("chosen", ""), ("school", "on")];
    let refused = ask(&[&school[..], &[("region", "")]].concat());
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(words(&refused.text()).contains("Choose a region"));
    let found = ask(&[&school[..], &[("region", "DE-BY ")]].concat());
    let fields = [
        ("from", "calendar"),
        ("tried", &*number(&found)),
        ("name", "Holidays"),
    ];
    post(&world, "/calendars/add", &fields);
    let saved = settings(&world).calendars.pop().unwrap();
    let expected = Holidays {
        country: "DE".to_owned(),
        region: Some("DE-BY".to_owned()),
        group: None,
        school: true,
    };
    assert_eq!(saved.source, Source::Holidays(expected));
    let own = page(&world, "/plugins/calendar/calendar?name=Holidays");
    assert!(own.contains("ODbL") && own.contains("/holidays?replace=Holidays"));
    let anew = format!("{ADD}/holidays?replace=Holidays");
    assert!(page(&world, &anew).contains("<option value=\"DE\" selected>"));
    let again = ask(&[("country", "DE"), ("replace", "Holidays")]).text();
    assert!(plain(&again).contains("<option value=\"DE-BY \" selected>"));
    assert_eq!(boxes(&again, "school"), [("on".to_owned(), true)]);
    // Without regions and school holidays there is nothing more to choose.
    number(&ask(&[("country", "JP")]));
}
