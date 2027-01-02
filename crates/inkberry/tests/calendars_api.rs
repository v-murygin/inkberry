//! What programs on a computer at home do with the calendars beside connecting one by its link, which
//! is in `board_api`.

#[path = "common/site.rs"]
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use inkberry::fetch::Site;
use inkberry::fetch::caldav::{Found, Listed, Unfound};
use inkberry::fetch::device::Stranger;
use inkberry::fetch::ical::Fault;
use inkberry::problems::{Kind, Topic};
use inkberry::web::site::Saved;
use inkberry_core::app::{Event, Feed};
use inkberry_core::settings::{Holidays, Link, Settings, Source};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};
use tokio::time::{sleep, timeout};

use common::{Answer, CLUB, Call, FAMILY, WORK, World, expect_error, json, trial, with_calendars};

const PASSWORD: &str = "pass-wörd";
const USER: &str = "mila@home.example";
const PRINT: &str = "AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB:AB";

/// The panel does not draw for a change.
fn world() -> World {
    let world = with_calendars();
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: None,
        draws: Some(false),
    });
    *world.trial.lock().unwrap() = Ok(trial(None));
    world
}

fn settings(world: &World) -> Settings {
    world.state.lock().unwrap().setup.settings.clone()
}

fn names(world: &World) -> Vec<String> {
    let calendars = settings(world).calendars.into_iter();
    calendars.map(|its| its.name).collect()
}

fn source(world: &World, name: &str) -> Source {
    settings(world).calendar(name).unwrap().source.clone()
}

/// No answer may have a link, a password or the name that goes with it.
fn clean(answer: Answer) -> Answer {
    let text = answer.text();
    for secret in [PASSWORD, USER, "private-family", "secret-", "u00f6rd"] {
        assert!(!text.contains(secret), "{secret}: {text}");
    }
    answer
}

fn post(world: &World, address: &str, body: &Value) -> Answer {
    clean(world.post(address, &body.to_string()))
}

fn connect(world: &World, body: &Value) -> Answer {
    post(world, "/api/calendars", body)
}

fn account(world: &World, body: &Value) -> Answer {
    post(world, "/api/calendars/account", body)
}

fn change(world: &World, body: &Value) -> Answer {
    post(world, "/api/calendars/change", body)
}

fn done(answer: &Answer) -> Value {
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    json(answer)
}

fn expect_wrong(answer: &Answer, field: &str, reason: &str) -> String {
    let text = expect_error(answer, 422, "wrong");
    let body = json(answer);
    let its = (&body["field"], &body["reason"]);
    assert_eq!(its, (&json!(field), &json!(reason)), "{body}");
    text
}

/// What a sign-in at "cloud.example" finds.
fn at_server(world: &World, names: &[&str]) {
    let found = |name: &&str| Found {
        name: (*name).to_owned(),
        address: Link::new(&format!("https://cloud.example/secret-{name}/")).unwrap(),
    };
    *world.server.lock().unwrap() = Ok(Listed {
        calendars: names.iter().map(found).collect(),
        is_all: true,
    });
}

fn sign_in(world: &World) -> Answer {
    let typed = json!({ "address": "cloud.example", "user": USER, "password": PASSWORD });
    account(world, &json!({ "sign_in": typed }))
}

/// The number of what an answer has found.
fn tried(answer: &Answer) -> String {
    json(answer)["tried"].as_str().unwrap().to_owned()
}

#[test]
fn a_program_lists_the_calendars() {
    let world = world();
    let told = done(&clean(world.get("/api/calendars")));
    let [family, work] = &told["calendars"].as_array().unwrap()[..] else {
        panic!("{told}")
    };
    assert_eq!(
        *family,
        json!({
            "name": "Family", "kind": "link", "source": "Google",
            "opened": "2026-12-29T07:00:00Z", "shown_by": ["calendar", "today"],
            "events": [
                { "day": "Today", "time": "10:00", "title": "Dentist" },
                { "day": "Fri 1", "time": "all day", "title": "New Year" },
            ],
        })
    );
    assert_eq!(work["opened"], json!(null));
    assert_eq!(work["shown_by"], json!(["calendar"]));
    let problem = work["problem"].as_str().unwrap();
    assert!(problem.contains("outlook.live.com says"), "{problem}");
    assert_eq!(world.calls(), []);
}

#[test]
fn a_program_signs_in_and_chooses() {
    let world = world();
    at_server(&world, &["Choir", "Family", "Trips"]);
    let answer = sign_in(&world);
    let calls = world.calls();
    assert!(matches!(&calls[..], [Call::SignIn(_, password)] if password == PASSWORD));
    let said = done(&answer);
    assert_eq!(said["result"], "found");
    let row = |id, name| json!({ "id": id, "name": name, "connected_as": null, "chosen": false });
    let rows = json!([row(0, "Choir"), row(1, "Family"), row(2, "Trips")]);
    assert_eq!((&said["calendars"], &said["gone"]), (&rows, &json!([])));
    assert_eq!(names(&world), ["Family", "Work"], "nothing is saved yet");

    let number = tried(&answer);
    let choose = |body: Value| {
        let mut body = body;
        body["tried"] = json!(number);
        account(&world, &json!({ "choose": body }))
    };
    // A mistake uses nothing up.
    expect_wrong(&choose(json!({})), "calendars", "none");
    expect_wrong(&choose(json!({ "calendars": [] })), "calendars", "none");
    expect_wrong(&choose(json!({ "calendars": [3] })), "calendars", "unknown");
    let nobody = json!({ "calendars": [0], "shown_by": ["weather"] });
    expect_wrong(&choose(nobody), "shown_by", "unknown");
    assert_eq!(names(&world), ["Family", "Work"]);
    let said = done(&choose(
        json!({ "calendars": [0, 1], "shown_by": ["today"] }),
    ));
    let expected =
        json!({ "result": "saved", "connected": ["Choir", "Family 2"], "disconnected": [] });
    assert_eq!(said, expected);
    assert_eq!(names(&world), ["Family", "Work", "Choir", "Family 2"]);
    let today = settings(&world).screens[2].settings["calendar"].clone();
    assert_eq!(today, json!(["Family", "Choir", "Family 2"]));
    assert_eq!(settings(&world).accounts[0].password.reveal(), PASSWORD);
    let twice = choose(json!({ "calendars": [0] }));
    let text = expect_error(&twice, 404, "nothing_found");
    assert!(text.contains("10 minutes"), "{text}");

    let told = done(&clean(world.get("/api/calendars")));
    let choir = &told["calendars"][2];
    let its = (&choir["kind"], &choir["source"]);
    assert_eq!(its, (&json!("account"), &json!("cloud.example")));
}

#[test]
fn a_program_signs_in_again() {
    let world = world();
    at_server(&world, &["Choir", "Trips"]);
    let number = tried(&sign_in(&world));
    let both = json!({ "choose": { "tried": number, "calendars": [0, 1] } });
    done(&account(&world, &both));
    done(&change(
        &world,
        &json!({ "rename": { "name": "Choir", "to": "Singing" } }),
    ));
    world.calls();

    // A new password is enough, and what is connected stays so without being named.
    let again = |more: Value| {
        let mut body = more;
        body["calendar"] = json!("Singing");
        account(&world, &json!({ "sign_in": body }))
    };
    at_server(&world, &["Choir", "School"]);
    let answer = again(json!({ "password": "a new one" }));
    let calls = world.calls();
    let [Call::SignIn(its, password)] = &calls[..] else {
        panic!("{calls:?}")
    };
    assert_eq!((&*its.user, &**password), (USER, "a new one"));
    let said = done(&answer);
    let choir = json!({ "id": 0, "name": "Choir", "connected_as": "Singing", "chosen": true });
    assert_eq!(said["calendars"][0], choir);
    assert_eq!(said["gone"], json!(["Trips"]));
    let same = json!({ "choose": { "tried": tried(&answer) } });
    let said = done(&account(&world, &same));
    let expected =
        json!({ "result": "saved", "connected": ["Singing"], "disconnected": ["Trips"] });
    assert_eq!(said, expected);
    assert_eq!(names(&world), ["Family", "Work", "Singing"]);
    let accounts = settings(&world).accounts;
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].password.reveal(), "a new one");

    // The saved password goes to the old site only.
    world.calls();
    let moved = again(json!({ "address": "https://evil.example" }));
    expect_wrong(&moved, "password", "moved");
    assert_eq!(world.calls(), []);
    done(&again(json!({})));
    assert!(matches!(&world.calls()[..], [Call::SignIn(_, password)] if password == "a new one"));
    for (name, field) in [("Family", "calendar"), ("Nobody", "calendar")] {
        let answer = account(&world, &json!({ "sign_in": { "calendar": name } }));
        expect_wrong(&answer, field, "unknown");
    }
}

#[test]
fn a_program_hears_why_a_sign_in_fails() {
    let world = world();
    for (fault, field, reason) in [
        (Fault::Forbidden, "password", "sign_in"),
        (Fault::Digest, "address", "digest"),
        (Fault::NoAnswer, "address", "server"),
        (Fault::Status(500), "address", "error"),
        (Fault::NotFound, "address", "nothing"),
    ] {
        *world.server.lock().unwrap() = Err(fault.into());
        let text = expect_wrong(&sign_in(&world), field, reason);
        assert!(
            text.contains("cloud.example") || reason == "nothing",
            "{text}"
        );
    }
    world.calls();
    for (typed, field, reason) in [
        (json!({ "address": "two words" }), "address", "no_address"),
        (json!({ "user": "" }), "user", "no_user"),
        (json!({ "password": "" }), "password", "no_password"),
        (json!({ "password": "a\nb" }), "password", "no_secret"),
    ] {
        let mut body = json!({ "address": "cloud.example", "user": USER, "password": PASSWORD });
        for (key, value) in typed.as_object().unwrap() {
            body[key] = value.clone();
        }
        let answer = account(&world, &json!({ "sign_in": body }));
        assert_eq!(answer.status.as_u16(), 422);
        let told = json(&answer);
        assert_eq!(told["field"], field, "{told}");
        assert_eq!(told["reason"], reason, "{told}");
    }
    // Something in the wrong place is not repeated.
    for body in [
        json!({ "sign_in": PASSWORD }),
        json!({ "sign_in": { "password": { PASSWORD: 1 } } }),
        json!({ PASSWORD: 1 }),
        json!({}),
    ] {
        expect_error(&account(&world, &body), 400, "bad_request");
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn a_certificate_is_compared_before_the_password_goes() {
    let world = world();
    *world.server.lock().unwrap() = Err(Unfound {
        fault: Fault::Stranger,
        stranger: Some(Stranger {
            site: Site::of("https://192.168.1.5:5232").unwrap(),
            fingerprint: PRINT.parse().unwrap(),
        }),
    });
    let answer = sign_in(&world);
    let text = expect_error(&answer, 409, "unknown_certificate");
    assert!(
        text.contains("neither your name nor your password"),
        "{text}"
    );
    let certificate = json!({ "site": "192.168.1.5:5232", "fingerprint": PRINT });
    assert_eq!(json(&answer)["certificate"], certificate);
    let number = tried(&answer);
    world.calls();

    // Choosing is no agreement, and neither is another fingerprint.
    let choose = json!({ "choose": { "tried": number, "calendars": [0] } });
    expect_error(&account(&world, &choose), 409, "unknown_certificate");
    let trust = |print: &str| {
        let body = json!({ "trust": { "tried": number, "fingerprint": print } });
        account(&world, &body)
    };
    expect_wrong(&trust(&PRINT.replace('A', "C")), "fingerprint", "other");
    expect_error(&trust("sesame"), 400, "bad_request");
    assert_eq!(world.calls(), []);

    at_server(&world, &["Choir"]);
    let found = trust(PRINT);
    let calls = world.calls();
    let [Call::SignIn(its, password)] = &calls[..] else {
        panic!("{calls:?}")
    };
    assert_eq!(password, PASSWORD);
    assert_eq!(json!(its.trusted["192.168.1.5:5232"]), PRINT);
    assert_eq!(done(&found)["calendars"][0]["chosen"], true, "the only one");
    expect_error(&trust(PRINT), 404, "nothing_found");
    let body = json!({ "choose": { "tried": tried(&found) } });
    assert_eq!(done(&account(&world, &body))["connected"], json!(["Choir"]));
}

/// A sign-in belongs to the computer that has sent it, and counts for 10 minutes.
#[test]
fn a_sign_in_waits_only_for_its_own() {
    let mut world = world();
    at_server(&world, &["Choir"]);
    let (own, number) = (world.token.clone(), tried(&sign_in(&world)));
    let body = json!({ "choose": { "tried": number } });
    world.token = {
        let mut auth = world.auth.lock().unwrap();
        let later = Duration::from_secs(700);
        let code = auth.code(later, true, false);
        let from = "192.0.2.77".parse().unwrap();
        auth.sign_in(&code, from, "Other", None, later, None)
            .unwrap()
    };
    expect_error(&account(&world, &body), 404, "nothing_found");
    world.token = own;
    world.now.lock().unwrap().steady += Duration::from_secs(601);
    expect_error(&account(&world, &body), 404, "nothing_found");
}

/// With a folder of its own. Gives that of the uploaded calendars.
fn with_folder(test: &str) -> (World, PathBuf) {
    let world = world();
    let data = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("calendars-api-{test}"));
    let _ = fs::remove_dir_all(&data); // an error means that there was none
    world.state.lock().unwrap().data.clone_from(&data);
    (world, data.join("calendars"))
}

fn count(folder: &Path) -> usize {
    folder.read_dir().map_or(0, Iterator::count)
}

fn paused() -> Runtime {
    let mut runtime = Builder::new_current_thread();
    runtime.enable_time().start_paused(true).build().unwrap()
}

const FILE: &str = "/api/calendars/file";

#[test]
fn a_program_sends_the_file_of_a_calendar() {
    let (world, files) = with_folder("sent");
    let send = |address: &str| paused().block_on(world.send_calendar(address, "a calendar"));
    let said = done(&send(FILE));
    assert_eq!(
        (&said["result"], &said["name"]),
        (&json!("saved"), &json!("club"))
    );
    assert_eq!(said["events"][0]["title"], "Training");
    let Source::File(first) = source(&world, "club") else {
        panic!("it is a file")
    };
    assert_eq!(
        fs::read_to_string(files.join(&first)).unwrap(),
        "a calendar"
    );
    let said = done(&send(&format!(
        "{FILE}?name=A+%26+B&shown_by=today&shown_by=calendar"
    )));
    assert_eq!(said["name"], "A & B");
    assert_eq!(names(&world), ["Family", "Work", "club", "A & B"]);
    assert_eq!(count(&files), 2);

    // A newer one, which the board puts in the place of the old one.
    let said = done(&send(&format!("{FILE}?replaces=club")));
    assert_eq!(said["name"], "club");
    assert_eq!(names(&world).len(), 4);
    assert!(source(&world, "club") != Source::File(first));
    assert_eq!(count(&files), 3, "the keeper deletes what nobody has");

    // What is not saved leaves nothing behind.
    for (query, status, error) in [
        ("?name=Work", 422, "wrong"),
        ("?shown_by=weather", 422, "wrong"),
        ("?replaces=Nobody", 404, "no_such_calendar"),
        ("?replaces=club&name=Other", 400, "bad_request"),
        ("?colour=red", 400, "bad_request"),
    ] {
        expect_error(&send(&format!("{FILE}{query}")), status, error);
        assert_eq!(count(&files), 3, "{query}");
    }
    for (fault, reason) in [
        (Fault::NotACalendar, "other_file"),
        (Fault::WebPage, "other_file"),
        (Fault::TooLarge, "large_file"),
        (Fault::NoAnswer, "lost_file"),
    ] {
        *world.trial.lock().unwrap() = Err(fault);
        expect_wrong(&send(FILE), "file", reason);
        assert_eq!(count(&files), 3);
    }
    expect_wrong(&world.post(FILE, "no form"), "file", "lost_file");
    let archive = world.send_file_to(FILE, "club.ics", "a calendar");
    expect_wrong(&archive, "file", "no_file");
}

#[test]
fn a_file_stays_when_the_program_goes() {
    let (world, files) = with_folder("gone");
    paused().block_on(async {
        world.is_slow.store(true, Ordering::SeqCst);
        let sending = world.send_calendar(FILE, "a calendar");
        assert!(timeout(Duration::from_secs(1), sending).await.is_err());
        let late = std::mem::take(&mut *world.late.lock().unwrap());
        assert_eq!(late.len(), 1);
        late.into_iter().for_each(|answer| answer());
        sleep(Duration::from_secs(1)).await;
        let Source::File(file) = source(&world, "club") else {
            panic!("it is a file")
        };
        assert!(files.join(file).exists());
    });
}

#[test]
fn a_program_connects_holidays() {
    let world = world();
    let holidays = |days: Value| connect(&world, &json!({ "holidays": days }));
    let answer = holidays(json!({ "country": "DE" }));
    let text = expect_error(&answer, 409, "several");
    assert!(text.contains("null"), "{text}");
    let regions = json!([{ "id": "DE-BY", "label": "Bavaria" }]);
    assert_eq!(json(&answer)["regions"], regions);
    for (days, field, reason) in [
        (json!({}), "country", "unknown"),
        (json!({ "country": "Germany" }), "country", "unknown"),
        (
            json!({ "country": "DE", "region": "DE-XX" }),
            "region",
            "unknown",
        ),
        (
            json!({ "country": "DE", "region": null, "school": true }),
            "region",
            "region",
        ),
        (
            json!({ "country": "JP", "school": true }),
            "school",
            "unknown",
        ),
    ] {
        let answer = holidays(days);
        expect_wrong(&answer, &format!("holidays.{field}"), reason);
        assert_eq!(json(&answer)["regions"].is_array(), field == "region");
    }
    assert_eq!(world.calls(), []);

    let days = |country: &str, region: Option<&str>, school| {
        Source::Holidays(Holidays {
            country: country.to_owned(),
            region: region.map(str::to_owned),
            group: None,
            school,
        })
    };
    world.state.lock().unwrap().setup.settings.lang = Some("de".to_owned());
    let bavaria = json!({ "country": "de", "region": "DE-BY", "school": true });
    let said = done(&holidays(bavaria));
    assert_eq!(said["name"], "Feiertage", "in the language of the panel");
    assert_eq!(source(&world, "Feiertage"), days("DE", Some("DE-BY"), true));
    let body = json!({ "holidays": { "country": "JP" }, "name": "Japan", "shown_by": [] });
    assert_eq!(done(&connect(&world, &body))["name"], "Japan");
    assert_eq!(source(&world, "Japan"), days("JP", None, false));

    let told = done(&clean(world.get("/api/calendars")));
    let its = told["calendars"][2]["holidays"].clone();
    assert_eq!(
        its,
        json!({ "country": "DE", "region": "DE-BY", "school": true })
    );

    // What is not named stays, as long as the country does.
    let anew = |days: Value| {
        let answer = connect(
            &world,
            &json!({ "holidays": days, "replaces": "Feiertage" }),
        );
        assert_eq!(done(&answer)["name"], "Feiertage");
        source(&world, "Feiertage")
    };
    assert_eq!(
        anew(json!({ "school": false })),
        days("DE", Some("DE-BY"), false)
    );
    assert_eq!(anew(json!({ "region": null })), days("DE", None, false));
    assert_eq!(anew(json!({ "school": false })), days("DE", None, false));
    assert_eq!(anew(json!({ "country": "JP" })), days("JP", None, false));
    *world.trial.lock().unwrap() = Err(Fault::NoAnswer);
    let text = expect_error(&holidays(json!({ "country": "JP" })), 409, "failed");
    assert!(text.contains("does not answer"), "{text}");
}

#[test]
fn a_calendar_gets_a_new_link() {
    let world = world();
    let replace = |body: Value| {
        let mut body = body;
        body["replaces"] = json!("Work");
        connect(&world, &body)
    };
    let said = done(&replace(json!({ "link": CLUB })));
    assert_eq!(
        (&said["result"], &said["name"]),
        (&json!("saved"), &json!("Work"))
    );
    assert_eq!(names(&world), ["Family", "Work"]);
    assert_eq!(source(&world, "Work").link().unwrap().url(), CLUB);
    assert!(world.state.lock().unwrap().problems.is_empty(), "it works");
    // Its own link once more is no mistake, that of another is.
    done(&replace(json!({ "link": CLUB })));
    expect_wrong(&replace(json!({ "link": FAMILY })), "link", "connected");
    for more in [json!({ "name": "Other" }), json!({ "shown_by": ["today"] })] {
        let mut body = more;
        body["link"] = json!(WORK);
        expect_error(&replace(body), 400, "bad_request");
    }
    let nobody = json!({ "link": WORK, "replaces": "Nobody" });
    expect_error(&connect(&world, &nobody), 404, "no_such_calendar");
    for body in [
        json!({ "name": "Club" }),
        json!({ "link": WORK, "holidays": { "country": "JP" } }),
    ] {
        expect_error(&connect(&world, &body), 400, "bad_request");
    }
}

#[test]
fn a_program_renames_and_disconnects() {
    let world = world();
    let rename = |name: &str, to: &str| {
        let body = json!({ "rename": { "name": name, "to": to } });
        change(&world, &body)
    };
    let said = done(&rename("Family", " Home "));
    assert_eq!(said, json!({ "result": "saved", "name": "Home" }));
    assert_eq!(names(&world), ["Home", "Work"]);
    let today = || settings(&world).screens[2].settings["calendar"].clone();
    assert_eq!(today(), json!(["Home"]));
    for (to, reason) in [
        ("", "no_name"),
        ("Work", "taken"),
        (&"a".repeat(41), "too_long"),
    ] {
        expect_wrong(&rename("Home", to), "to", reason);
    }
    expect_error(&rename("Family", "Any"), 404, "no_such_calendar");

    let disconnect = |name: &str| change(&world, &json!({ "disconnect": name }));
    let said = done(&disconnect("Work"));
    assert_eq!(said, json!({ "result": "saved", "name": "Work" }));
    assert_eq!(names(&world), ["Home"]);
    expect_error(&disconnect("Work"), 404, "no_such_calendar");
    for body in [json!({}), json!({ "disconnect": "Home", "check": "Home" })] {
        expect_error(&change(&world, &body), 400, "bad_request");
    }
    assert_eq!(names(&world), ["Home"]);
}

#[test]
fn a_program_checks_a_calendar() {
    let world = world();
    let check = |name: &str| change(&world, &json!({ "check": name }));
    *world.trial.lock().unwrap() = Err(Fault::NoAnswer);
    let text = expect_error(&check("Work"), 409, "failed");
    assert!(text.contains("outlook.live.com does not answer"), "{text}");
    assert_eq!(world.calls(), [Call::Try(WORK.to_owned())]);
    let kind = world.state.lock().unwrap().problems[0].cause.kind;
    assert_eq!(kind, Kind::NoAnswer);

    *world.trial.lock().unwrap() = Ok(trial(None));
    expect_error(&check("Work"), 409, "failed");
    assert_eq!(world.calls(), [], "once a minute");
    world.now.lock().unwrap().steady += Duration::from_secs(60);
    let opens = json!({ "result": "opens", "name": "Work" });
    assert_eq!(done(&check("Work")), opens);
    let renew = Call::Send(Event::Renew(Feed::Calendars));
    assert_eq!(world.calls(), [Call::Try(WORK.to_owned()), renew]);
    let problems = world.state.lock().unwrap().problems.clone();
    assert!(
        problems
            .iter()
            .all(|its| its.topic != Topic::Calendar("Work".to_owned()))
    );
    assert_eq!(done(&check("Work")), opens);
    assert_eq!(world.calls(), []);
    expect_error(&check("Nobody"), 404, "no_such_calendar");
}

/// New events can have the panel draw, and nobody says whether they do.
#[test]
fn a_check_that_gets_events_counts_as_a_refresh() {
    let world = world();
    let check = || {
        world.now.lock().unwrap().steady += Duration::from_secs(60);
        change(&world, &json!({ "check": "Family" }))
    };
    *world.trial.lock().unwrap() = Err(Fault::NoAnswer);
    for _ in 0..10 {
        expect_error(&check(), 409, "failed");
    }
    *world.trial.lock().unwrap() = Ok(trial(None));
    // Every third minute one comes back.
    for _ in 0..7 {
        done(&check());
    }
    expect_error(&check(), 429, "too_soon");
}

#[test]
fn a_change_of_calendars_has_its_turn() {
    let world = world();
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: None,
        draws: Some(true),
    });
    at_server(&world, &["Choir"]);
    let number = tried(&sign_in(&world));
    for to in ["A", "B", "C", "D", "E"] {
        let name = names(&world).remove(0);
        let body = json!({ "rename": { "name": name, "to": to } });
        assert_eq!(done(&change(&world, &body))["result"], "drawing");
    }
    let choose = json!({ "choose": { "tried": number } });
    expect_error(&account(&world, &choose), 429, "too_soon");
    assert_eq!(names(&world), ["E", "Work"]);
    // It waits for the next turn.
    world.now.lock().unwrap().steady += Duration::from_secs(180);
    done(&account(&world, &choose));
    assert_eq!(names(&world), ["E", "Work", "Choir"]);
}

#[test]
fn nobody_else_comes_to_the_calendars() {
    let mut world = world();
    let addresses = [
        ("GET", "/api/calendars"),
        ("POST", "/api/calendars"),
        ("POST", "/api/calendars/account"),
        ("POST", "/api/calendars/change"),
        ("POST", FILE),
    ];
    let body = r#"{"disconnect": "Work"}"#;
    for (method, address) in addresses {
        let answer = world.ask(method, address, "", body);
        expect_error(&answer, 401, "no_access");
    }
    world.origin = "https://evil.example".to_owned();
    for (_, address) in &addresses[1..] {
        assert_eq!(world.post(address, body).status, StatusCode::FORBIDDEN);
    }
    assert_eq!(world.calls(), []);
    assert_eq!(names(&world), ["Family", "Work"]);
}
