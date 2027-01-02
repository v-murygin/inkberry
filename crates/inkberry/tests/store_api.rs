//! What programs on a computer at home can look up, install, update and delete: the plugins by other
//! people.

#[path = "common/site.rs"]
mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::StatusCode;
use inkberry::job::confine::CONFINES;
use inkberry::others::{Fault, Follow, From, Look, Newer, News, Seen, Source, Why};
use inkberry::plugins::Refused;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::web::site::Saved;
use inkberry_core::manifest::Manifest;
use inkberry_core::rights::{Key, Rights};
use serde_json::{Value, json};
use tokio::join;
use tokio::runtime::Builder;
use tokio::time::{Instant, sleep};

use common::{
    Answer, Call, Offered, RATES, RATES_PLACE, RATES_TEXTS, World, expect_error, from_file,
    from_link, have, json, plugin, setup,
};

const LINK: &str = "https://github.com/mila-example/inkberry-rates";

/// The pages are Russian, and a program hears English all the same.
fn world() -> World {
    let world = World::new(setup());
    world.is_real.store(true, Ordering::SeqCst);
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    world
}

fn post(world: &World, address: &str, body: &Value) -> Answer {
    world.post(address, &body.to_string())
}

fn done(answer: &Answer) -> Value {
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text());
    json(answer)
}

fn install(world: &World, body: &Value) -> Value {
    done(&post(world, "/api/install", body))
}

fn news(world: &World, change: impl FnOnce(&mut News)) {
    change(Arc::make_mut(&mut world.state.lock().unwrap().news));
}

fn offers(world: &World, offers: Vec<Offered>) {
    *world.offers.lock().unwrap() = Ok(offers);
}

fn offer(manifest: &str, source: Source) -> Offered {
    (Ok(Arc::new(plugin(manifest, RATES_TEXTS))), source)
}

fn catalog(world: &World) -> Value {
    done(&world.get("/api/catalog"))
}

/// The one with this id.
fn of(list: &Value, id: &str) -> Value {
    let mut all = list["plugins"].as_array().unwrap().iter();
    let its = all.find(|its| its["id"] == id);
    its.unwrap_or_else(|| panic!("no {id} in {list}")).clone()
}

fn titles(may: &Value) -> Vec<&str> {
    let may = may.as_array().unwrap().iter();
    may.map(|its| its["title"].as_str().unwrap()).collect()
}

/// A script asks a device of which a person types the address, and needs a key.
const DEVICE: &str = r#"
[[settings]]
key = "device"
label = "Address of the device"
type = "address"

[[settings]]
key = "token"
label = "Token"
type = "secret"

[[sources]]
name = "power"
load = "load.js"
every = "5m"
"#;

#[test]
fn the_catalog_has_what_is_there_and_what_could_be() {
    let world = world();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let may = Rights::of(&Manifest::parse(RATES).unwrap());
    news(&world, |news| {
        news.list.entries = common::listed(2);
        news.list.entries[1].may = may;
        news.list.entries[1].key = Some(Key::Needed);
        let version = "1.3.0".parse().ok();
        news.newer.insert("rates".to_owned(), Newer { version });
    });
    world.calls();
    let list = catalog(&world);
    assert_eq!(world.calls(), [Call::Look(Look::Daily)], "as the page");
    assert_eq!(list["store"], "here");

    let weather = of(&list, "weather");
    assert_eq!(
        (&weather["built_in"], &weather["installed"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(weather["title"], "Weather");
    assert_eq!(weather["category"], "weather");

    let rates = of(&list, "rates");
    let about = "What your money costs in other currencies.";
    assert_eq!(
        (&rates["title"], &rates["about"]),
        (&json!("Rates"), &json!(about))
    );
    assert_eq!(
        (&rates["built_in"], &rates["installed"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(
        (&rates["author"], &rates["version"], &rates["key"]),
        (&json!("Mila Brandt"), &json!("1.2.0"), &json!(null))
    );
    assert_eq!(rates["update"], json!({ "version": "1.3.0" }));
    assert!(titles(&rates["may"]).contains(&"Asks api.frankfurter.dev"));

    let other = of(&list, "plugin-2");
    assert_eq!(other["title"], "Plugin 2");
    assert_eq!(other["about"], "What number 2 shows.");
    assert_eq!(other["author"], "Ana Ferreira");
    assert_eq!(other["version"], "1.0.0");
    assert_eq!(other["category"], "news");
    assert_eq!(
        (&other["built_in"], &other["installed"], &other["key"]),
        (&json!(false), &json!(false), &json!("needed"))
    );
    assert!(titles(&other["may"]).contains(&"Asks api.frankfurter.dev"));
    assert!(other.get("update").is_none(), "{other}");
}

/// One that is installed and stands in the list is one plugin.
#[test]
fn no_plugin_is_there_twice() {
    let world = world();
    news(&world, |news| {
        news.list.entries = common::listed(1);
        news.list.entries[0].id = "rates".to_owned();
        news.withdrawn.insert("rates".to_owned(), Why::Broken);
    });
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let cause = || Cause::new(Kind::Refused, "/data/plugins/broken/plugin.toml: line 3");
    {
        let state = &mut *world.state.lock().unwrap();
        state.refused = vec![Refused {
            id: "broken".to_owned(),
            cause: cause(),
            texts: Vec::new(),
            name: None,
            about: None,
        }];
        state.problems = vec![Problem {
            topic: Topic::Plugin("broken".to_owned()),
            cause: cause(),
            since: None,
            kept: None,
        }];
    }
    let list = catalog(&world);
    let all = list["plugins"].as_array().unwrap();
    assert_eq!(all.iter().filter(|its| its["id"] == "rates").count(), 1);
    let rates = of(&list, "rates");
    assert_eq!(rates["installed"], true);
    assert!(
        rates["withdrawn"]
            .as_str()
            .unwrap()
            .contains("no longer works")
    );
    let broken = of(&list, "broken");
    assert_eq!(broken["installed"], true);
    assert!(broken["problem"].as_str().unwrap().len() > 10, "{broken}");
    let details = broken["details"].as_str().unwrap();
    assert!(
        details.contains("line 3") && !details.contains("/data"),
        "{details}"
    );
}

#[test]
fn a_program_hears_why_there_is_no_list() {
    let world = world();
    assert_eq!(catalog(&world)["store"], "none");
    news(&world, |news| news.is_silent = true);
    assert_eq!(catalog(&world)["store"], "silent");
    news(&world, |news| news.is_asking = true);
    assert_eq!(catalog(&world)["store"], "loading");
    world.calls();
    assert_eq!(done(&world.post("/api/catalog", "{}"))["store"], "loading");
    assert_eq!(world.calls(), [Call::Look(Look::Now)]);
}

#[test]
fn a_plugin_is_read_before_it_is_installed() {
    let world = world();
    let said = install(&world, &json!({ "link": LINK }));
    assert_eq!(world.calls(), [Call::Check(LINK.to_owned())]);
    assert_eq!(said["result"], "read");
    let rates = of(&said, "rates");
    for (key, value) in [
        ("title", json!("Rates")),
        ("about", json!("What your money costs in other currencies.")),
        ("author", json!("Mila Brandt")),
        ("version", json!("1.2.0")),
        ("from", json!(RATES_PLACE)),
        ("sha256", json!("1a")),
        ("looked_through", json!(false)),
        ("installed", json!(false)),
        ("same", json!(false)),
        ("key", json!(null)),
        ("allow", json!([])),
    ] {
        assert_eq!(rates[key], value, "{key}");
    }
    let may = &rates["may"][0];
    assert_eq!(may["title"], "Asks api.frankfurter.dev");
    assert!(
        may["note"].as_str().unwrap().contains("“One unit of”"),
        "{may}"
    );
    let closed = match CONFINES {
        true => "your calendars",
        false => "does not shut plugins in",
    };
    assert!(rates["closed"].as_str().unwrap().contains(closed));
    assert!(rates.get("change").is_none() && rates.get("new").is_none());
    assert!(!rates.to_string().contains('\u{2}'));

    assert!(!world.state.lock().unwrap().sources.contains_key("rates"));
    let said = install(&world, &json!({ "agree": "1a" }));
    assert_eq!(said, json!({ "result": "installed", "id": "rates" }));
    assert_eq!(
        world.calls(),
        [
            Call::DrawOffer(0),
            Call::Install("rates".to_owned(), Seen::Nothing)
        ]
    );
    // Sent twice.
    assert_eq!(install(&world, &json!({ "agree": "1a" })), said);
    assert_eq!(world.calls(), []);
    // And now it can be added to the list.
    let answer = post(&world, "/api/plugins", &json!({ "plugin": "rates" }));
    assert_eq!(json(&answer)["id"], "rates");
}

#[test]
fn only_what_was_read_can_be_agreed_to() {
    let world = world();
    let agree = |sha256: &str| post(&world, "/api/install", &json!({ "agree": sha256 }));
    expect_error(&agree("1a"), 404, "nothing_read");
    expect_error(&world.get("/api/install"), 404, "nothing_read");
    install(&world, &json!({ "link": LINK }));
    expect_error(&agree("1b"), 404, "nothing_read");
    world.now.lock().unwrap().steady += Duration::from_secs(601);
    expect_error(&agree("1a"), 404, "nothing_read");
    let calls = world.calls();
    assert!(!calls.iter().any(|its| matches!(its, Call::Install(..))));

    for body in [
        json!({}),
        json!({ "id": "rates", "link": LINK }),
        json!({ "url": LINK }),
        json!({ "id": 5 }),
    ] {
        let answer = post(&world, "/api/install", &body);
        expect_error(&answer, 400, "bad_request");
    }
}

#[test]
fn a_plugin_comes_from_the_store_by_its_id() {
    let world = world();
    news(&world, |news| news.list.entries = common::listed(2));
    let mut source = from_link("github.com/ana-example/plugin-2", "a2");
    source.listed = true;
    offers(&world, vec![offer(RATES, source)]);
    let said = install(&world, &json!({ "id": "plugin-2" }));
    assert_eq!(world.calls(), [Call::Check("listed plugin-2".to_owned())]);
    assert_eq!(said["plugins"][0]["looked_through"], true);
    let answer = post(&world, "/api/install", &json!({ "id": "nobody" }));
    expect_error(&answer, 404, "no_such_plugin");
    assert_eq!(world.calls(), []);
}

#[test]
fn a_plugin_comes_as_a_file() {
    let world = world();
    offers(&world, vec![offer(RATES, from_file("rates.zip", "1a"))]);
    let send = |name: &str, content: &str| world.send_file_to("/api/install/file", name, content);
    let said = done(&send("rates.zip", "PK"));
    assert_eq!(
        world.calls(),
        [Call::Check("file rates.zip: PK".to_owned())]
    );
    assert_eq!(of(&said, "rates")["from"], "rates.zip");
    let said = install(&world, &json!({ "agree": "1a" }));
    assert_eq!(said["result"], "installed");

    let answer = send("", "");
    expect_error(&answer, 422, "not_installed");
    assert_eq!(json(&answer)["reason"], "no_file");
    let answer = world.post("/api/install/file", "no form");
    expect_error(&answer, 422, "not_installed");
    expect_error(&world.get("/api/install/file"), 404, "no_such_route");
}

/// The person has to hear of a device before the program agrees.
#[test]
fn devices_at_home_are_named() {
    let world = world();
    let device = format!("{RATES}{DEVICE}");
    offers(&world, vec![offer(&device, from_link(RATES_PLACE, "1a"))]);
    let said = install(&world, &json!({ "link": LINK }));
    let rates = of(&said, "rates");
    assert_eq!(rates["key"], "needed");
    let allow = rates["allow"].as_array().unwrap();
    assert_eq!(allow.len(), 1, "{rates}");
    assert!(
        allow[0]
            .as_str()
            .unwrap()
            .contains("“Address of the device”")
    );
    install(&world, &json!({ "agree": "1a" }));
}

#[test]
fn several_plugins_can_be_behind_one_link() {
    let world = world();
    let mistake = Fault::Mistake {
        text: "line 3: no such field\nline 5: too long".to_owned(),
        author: Some("https://example.com/me".to_owned()),
    };
    let other = RATES.replace("\"rates\"\napi", "\"other\"\napi");
    offers(
        &world,
        vec![
            offer(RATES, from_link(RATES_PLACE, "1a")),
            offer(&other, from_link(RATES_PLACE, "1b")),
            (Err(mistake), from_link("github.com/a/b", "1c")),
        ],
    );
    let said = install(&world, &json!({ "link": LINK }));
    let all = said["plugins"].as_array().unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[2]["reason"], "mistake");
    let details = "line 3: no such field\nline 5: too long";
    assert_eq!(all[2]["details"], details);
    assert_eq!(all[2]["author_page"], "https://example.com/me");
    let said = install(&world, &json!({ "agree": "1b" }));
    assert_eq!(said["id"], "other");
    let answer = post(&world, "/api/install", &json!({ "agree": "1c" }));
    expect_error(&answer, 404, "nothing_read");
}

#[test]
fn an_installed_plugin_is_updated() {
    let world = world();
    let update = || post(&world, "/api/install", &json!({ "update": "rates" }));
    expect_error(&update(), 404, "no_such_plugin");
    let answer = post(&world, "/api/install", &json!({ "update": "weather" }));
    expect_error(&answer, 404, "no_such_plugin");
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    world.calls();

    let same = of(&done(&update()), "rates");
    assert_eq!(world.calls(), [Call::Check("newer rates".to_owned())]);
    assert_eq!(
        (&same["installed"], &same["same"]),
        (&json!(true), &json!(true))
    );

    let newer = format!("{}{DEVICE}", RATES.replace("1.2.0", "1.3.0"));
    offers(&world, vec![offer(&newer, from_link(RATES_PLACE, "1b"))]);
    let its = of(&done(&update()), "rates");
    assert_eq!(its["same"], false);
    let change = its["change"].as_str().unwrap();
    assert!(change.contains("You have 1.2.0."), "{change}");
    assert!(!change.contains('\u{2}') && !change.contains('<'));
    let new = titles(&its["new"]);
    assert!(new.contains(&"Asks an address that you enter"), "{new:?}");
    assert!(!new.contains(&"Asks api.frankfurter.dev"), "{new:?}");
    world.calls();
    let said = install(&world, &json!({ "agree": "1b" }));
    assert_eq!(said, json!({ "result": "installed", "id": "rates" }));
    let seen = Seen::Hash("1a".to_owned());
    let calls = world.calls();
    assert_eq!(calls.last(), Some(&Call::Install("rates".to_owned(), seen)));

    // Of these nothing newer can come.
    let mut tagged = from_link(RATES_PLACE, "1a");
    let From::Link { place, .. } = &mut tagged.from else {
        unreachable!("it is a link");
    };
    place.follow = Follow::Tag("v1".to_owned());
    for source in [None, Some(from_file("rates.zip", "1a")), Some(tagged)] {
        let id = "rates".to_owned();
        world.state.lock().unwrap().sources.insert(id, source);
        expect_error(&update(), 409, "no_updates");
    }
}

/// An update can have the panel draw, like every other change.
#[test]
fn updates_count_as_changes_of_the_panel() {
    let world = world();
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "0a")),
    );
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: None,
        draws: Some(true),
    });
    install(&world, &json!({ "link": LINK }));
    for minutes in 11..=15 {
        let body = json!({ "change_every_minutes": minutes });
        done(&post(&world, "/api/schedule", &body));
    }
    let agree = || post(&world, "/api/install", &json!({ "agree": "1a" }));
    expect_error(&agree(), 429, "too_soon");
    let delete = || post(&world, "/api/uninstall", &json!({ "id": "rates" }));
    expect_error(&delete(), 429, "too_soon");
    // What fails does not count.
    world.now.lock().unwrap().steady += Duration::from_secs(180);
    *world.installed.lock().unwrap() = Err(Fault::CardFull);
    for _ in 0..3 {
        expect_error(&agree(), 422, "not_installed");
        expect_error(&delete(), 422, "not_installed");
    }
    *world.installed.lock().unwrap() = Ok(());
    done(&agree());
    expect_error(&delete(), 429, "too_soon");
}

#[test]
fn a_program_hears_why_it_does_not_go_on() {
    let world = world();
    let host = || "github.com".to_owned();
    for (fault, reason, part) in [
        (
            Fault::NoPage { host: host() },
            "address",
            "github.com has no such page.",
        ),
        (Fault::NoNetwork, "network", "No internet"),
        (Fault::Withdrawn(Why::Harmful), "withdrawn", "does harm"),
        (Fault::Withdrawn(Why::Other), "withdrawn", "advise against"),
        (Fault::CardFull, "card", "memory card"),
    ] {
        *world.offers.lock().unwrap() = Err(fault);
        let answer = post(&world, "/api/install", &json!({ "link": LINK }));
        let text = expect_error(&answer, 422, "not_installed");
        assert!(text.contains(part), "{text}");
        assert!(!text.contains('\u{2}'), "{text}");
        assert_eq!(json(&answer)["reason"], reason);
        // Asked once more, it is the same.
        assert_eq!(json(&world.get("/api/install")), json(&answer));
    }
    world.calls();
    let answer = post(&world, "/api/install", &json!({ "link": "hello" }));
    expect_error(&answer, 422, "not_installed");
    assert_eq!(json(&answer)["reason"], "empty");
    assert_eq!(world.calls(), []);

    // It cannot be drawn, or the board does not take it.
    offers(&world, vec![offer(RATES, from_link(RATES_PLACE, "1a"))]);
    install(&world, &json!({ "link": LINK }));
    *world.offer_drawn.lock().unwrap() = Err(Fault::NotDrawn("line 2".to_owned()));
    let agree = || post(&world, "/api/install", &json!({ "agree": "1a" }));
    expect_error(&agree(), 422, "not_installed");
    assert_eq!(json(&agree())["reason"], "drawn");
    let calls = world.calls();
    assert!(!calls.iter().any(|its| matches!(its, Call::Install(..))));
}

fn paused() -> tokio::runtime::Runtime {
    Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap()
}

#[test]
fn what_takes_long_is_asked_for_again() {
    let world = world();
    world.is_slow.store(true, Ordering::SeqCst);
    let body = json!({ "link": LINK }).to_string();
    paused().block_on(async {
        let start = Instant::now();
        let answer = world.send("POST", "/api/install", &body).await;
        assert_eq!(answer.status, StatusCode::ACCEPTED);
        assert_eq!(json(&answer), json!({ "result": "pending" }));
        assert_eq!(start.elapsed().as_secs(), 30);

        // Another one has to wait, the same one does not begin again.
        let other = json!({ "link": "https://github.com/a/b" }).to_string();
        let answer = world.send("POST", "/api/install", &other).await;
        expect_error(&answer, 409, "busy");
        assert!(json(&answer)["retry_after"].as_u64().is_some());
        assert_eq!(world.calls(), [Call::Check(LINK.to_owned())]);

        let (answer, ()) = join!(world.send("GET", "/api/install", ""), async {
            sleep(Duration::from_secs(5)).await;
            let late = std::mem::take(&mut *world.late.lock().unwrap());
            late.into_iter().for_each(|answer| answer());
        });
        assert_eq!(of(&json(&answer), "rates")["sha256"], "1a");
    });
}

#[test]
fn a_program_deletes_a_plugin() {
    let world = world();
    let delete = |id: &str| post(&world, "/api/uninstall", &json!({ "id": id }));
    have(
        &world,
        plugin(RATES, RATES_TEXTS),
        Some(from_link(RATES_PLACE, "1a")),
    );
    let said = done(&delete("rates"));
    assert_eq!(said, json!({ "result": "uninstalled", "id": "rates" }));
    assert_eq!(world.calls(), [Call::Uninstall("rates".to_owned())]);
    let list = catalog(&world);
    let all = list["plugins"].as_array().unwrap();
    assert!(all.iter().all(|its| its["id"] != "rates"));
    world.calls();
    for id in ["rates", "weather", "../x"] {
        expect_error(&delete(id), 404, "no_such_plugin");
    }
    assert_eq!(world.calls(), []);
}
