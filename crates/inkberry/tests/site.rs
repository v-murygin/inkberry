//! What all pages for phones share: their routes, forms, texts and files.

#[path = "common/site.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, LOCATION, SET_COOKIE,
};
use inkberry::fetch::Site;
use inkberry::fetch::caldav::{self, Unfound};
use inkberry::fetch::device::Stranger;
use inkberry::fetch::ical::Fault;
use inkberry::fetch::places::Found;
use inkberry::others::catalog;
use inkberry::others::{Fault as NoPlugin, Follow, From, List, Look, Newer, News, Why};
use inkberry::plugins::Refused;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::run::Subject;
use inkberry::web::pages::Visit;
use inkberry::web::pages::form::{Form, degrees, place, read, read_entry, role};
use inkberry::web::pages::words::sheet;
use inkberry::web::site::Saved;
use inkberry::web::{Limits, serve};
use inkberry_core::app::{Command, Event, Feed, Page};
use inkberry_core::change::{Change, Edit, Refusal};
use inkberry_core::data::Place;
use inkberry_core::image::Palette;
use inkberry_core::input::{Entry, LineButton, Seen, SentLine};
use inkberry_core::settings::{Hours, Link, Margins, Role, Settings, Turn, Weekday};
use inkberry_core::version::Version;
use jiff::civil::{date, time};
use minijinja::context;
use serde_json::{Map, Value, json};

use common::{
    ADDRESSES, Answer, Call, RATES, RATES_PLACE, RATES_TEXTS, World, from_file, from_link, have,
    listed, lose_panel, page, picture, plugin, setup, trial, with_calendars, with_inputs,
    with_system, words,
};

const PAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/pages");

fn berlin() -> Found {
    Found {
        place: Place {
            name: "Köln & \"Berlin\"".to_owned(),
            latitude: 52.52,
            longitude: 13.41,
            time_zone: "Europe/Berlin".to_owned(),
        },
        region: Some("DE".to_owned()),
        detail: "Germany".to_owned(),
    }
}

fn encoded(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

fn map(value: Value) -> Map<String, Value> {
    serde_json::from_value(value).unwrap()
}

#[test]
fn every_form_becomes_its_change() {
    let roles = |pairs: &[(&str, Role)]| -> BTreeMap<String, Role> {
        let pairs = pairs.iter().cloned();
        pairs.map(|(name, role)| (name.to_owned(), role)).collect()
    };
    let schedule = |order: &[&str], when: &[(&str, Option<&Hours>)], minutes| Change::Schedule {
        order: order.iter().map(|&id| id.to_owned()).collect(),
        when: when
            .iter()
            .map(|&(id, when)| (id.to_owned(), when.cloned()))
            .collect(),
        change_every_minutes: minutes,
        by_hand_minutes: 0,
    };
    let list = |order: &[&str]| schedule(order, &[], 15);
    let order = "change=schedule&turns=1&change_every_minutes=15&by_hand_minutes=0\
        &order=weather&order=one&order=two&order=three";
    let usual = ["weather", "one", "two", "three"];
    let hung = |rotation, fast, light, margins| Change::Panel {
        rotation,
        fast,
        light,
        margins,
    };
    let panel = |rotation, fast, light| hung(rotation, fast, light, None);
    let found = encoded(&place(&berlin()));
    let place = format!("change=place&place={found}");
    let weather = |when| Change::Screen {
        id: Some("weather".to_owned()),
        plugin: "weather".to_owned(),
        name: None,
        view: None,
        out: Some(false),
        when: Some(when),
        theme: None,
        place: None,
        imperial: None,
        settings: Map::new(),
        secrets: BTreeMap::new(),
    };
    let town = |form: &str, place| {
        let Change::Screen { plugin, .. } = weather(None) else {
            unreachable!()
        };
        let change = Change::Screen {
            id: Some("weather".to_owned()),
            plugin,
            name: None,
            view: None,
            out: None,
            when: None,
            theme: None,
            place: Some(place),
            imperial: None,
            settings: Map::new(),
            secrets: BTreeMap::new(),
        };
        (
            format!("change=screen&id=weather&plugin=weather&{form}"),
            change,
        )
    };
    let found = format!("town={found}");
    let [at_home, elsewhere, nowhere, not_chosen] = [
        town("place=panel", None),
        town(&format!("place=own&{found}"), Some(berlin().place)),
        town("place=own", None),
        town(&format!("place=panel&{found}"), None),
    ];
    let screen = "change=screen&id=weather&plugin=weather";
    let hours = Hours {
        days: vec![Weekday::Mon, Weekday::Sun],
        from: time(22, 0, 0, 0),
        to: time(6, 30, 0, 0),
    };
    let noon = Hours {
        days: [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ]
        .to_vec(),
        from: time(12, 0, 0, 0),
        to: time(14, 0, 0, 0),
    };
    let gone = |when: &str| {
        let change = Change::Screen {
            id: None,
            plugin: "weather".to_owned(),
            name: None,
            view: None,
            out: Some(true),
            when: None,
            theme: None,
            place: None,
            imperial: None,
            settings: Map::new(),
            secrets: BTreeMap::new(),
        };
        (
            format!("change=screen&plugin=weather&when=off{when}"),
            change,
        )
    };
    let (gone, gone_with_hours) = (gone(""), gone("&day=mon&from=22:00&to=06:30"));
    let rest = |day| Change::Rest {
        id: "two".to_owned(),
        day,
    };
    let out = |out| Change::Out {
        id: "two".to_owned(),
        out,
    };
    let forms = [
        (
            "change=language&lang=ru&units=imperial&clock=12",
            Change::Language {
                lang: "ru".to_owned(),
                imperial: Some(true),
                twelve_hours: Some(true),
            },
        ),
        (
            "change=language&setup=&lang=en",
            Change::Language {
                lang: "en".to_owned(),
                imperial: None,
                twelve_hours: None,
            },
        ),
        (
            "change=zone&time_zone=Europe%2FBerlin",
            Change::Zone("Europe/Berlin".to_owned()),
        ),
        (
            &place,
            Change::Place {
                place: berlin().place,
                region: Some("DE".to_owned()),
            },
        ),
        (
            "change=panel&rotation=90&fast=&fast=on&light=",
            panel(Turn::Right, Some(true), Some(false)),
        ),
        (
            "change=panel&rotation=0&fast=&light=&light=on",
            panel(Turn::None, Some(false), Some(true)),
        ),
        (
            "change=panel&rotation=0&margin.top=3&margin.right=12&margin.bottom=&margin.left=+0+",
            hung(
                Turn::None,
                None,
                None,
                Some(Margins {
                    top: 3,
                    right: 12,
                    bottom: 0,
                    left: 0,
                }),
            ),
        ),
        // The setup asks only for this.
        (
            "change=panel&setup=&rotation=270",
            panel(Turn::Left, None, None),
        ),
        (
            "change=buttons&buttons.B=offer&buttons.C=refresh&buttons.D=screen.one&labels=on",
            Change::Buttons {
                roles: roles(&[("C", Role::Refresh), ("D", Role::Screen("one".to_owned()))]),
                labels: true,
            },
        ),
        (
            "change=buttons&buttons.B=action.2&buttons.C=nothing",
            Change::Buttons {
                roles: roles(&[("B", Role::Action(2)), ("C", Role::Nothing)]),
                labels: false,
            },
        ),
        (order, list(&["weather", "one", "two", "three"])),
        (
            &format!("{order}&up=two"),
            list(&["weather", "two", "one", "three"]),
        ),
        (
            &format!("{order}&down=two"),
            list(&["weather", "one", "three", "two"]),
        ),
        (
            &format!("{order}&up=weather"),
            list(&["weather", "one", "two", "three"]),
        ),
        (
            &format!("{order}&down=three"),
            list(&["weather", "one", "two", "three"]),
        ),
        (
            &format!(
                "{order}&when.weather=always&from.weather=1&to.weather=2&when.one=chosen\
                 &day.one=mon&day.one=sun&from.one=22&to.one=6.30&when.two=off&day.two=mon\
                 &from.two=1&to.two=2"
            ),
            schedule(&usual, &[("weather", None), ("one", Some(&hours))], 15),
        ),
        (
            &order.replace("turns=1", "turns=0"),
            schedule(&usual, &[], 0),
        ),
        (
            &format!("{order}&when.two=always&from.two=x&give=two"),
            schedule(
                &["two", "weather", "one", "three"],
                &[("two", Some(&noon))],
                15,
            ),
        ),
        (
            &format!("{order}&instead=two"),
            list(&["two", "weather", "one", "three"]),
        ),
        // The one above it has hours by now.
        (
            &format!(
                "{order}&when.weather=chosen&day.weather=mon&day.weather=sun\
                 &from.weather=22&to.weather=630&when.one=always&instead=two"
            ),
            schedule(
                &["weather", "two", "one", "three"],
                &[("weather", Some(&hours)), ("one", None)],
                15,
            ),
        ),
        (&gone.0, gone.1),
        (&gone_with_hours.0, gone_with_hours.1),
        (&at_home.0, at_home.1),
        (&elsewhere.0, elsewhere.1),
        (&nowhere.0, nowhere.1),
        (&not_chosen.0, not_chosen.1),
        ("change=now&rest=two", rest(Some(date(2026, 12, 29)))),
        ("change=now&wake=two", rest(None)),
        ("change=now&out=two", out(true)),
        ("change=now&back=two", out(false)),
        (
            &format!("{screen}&when=always&day=mon&from=22:00&to=06:30"),
            weather(None),
        ),
        (
            &format!("{screen}&when=chosen&day=mon&day=sun&from=22:00&to=06:30"),
            weather(Some(hours.clone())),
        ),
        (
            &format!("{screen}&when=chosen&from=22:00&to=06:30"),
            weather(Some(Hours {
                days: Vec::new(),
                ..hours
            })),
        ),
        (
            "change=screen&plugin=card&theme=board&name=Mine&view=hours&when=always\
             &settings.text=A+%26+B&settings.color=blue&settings.foreign=1",
            Change::Screen {
                id: None,
                plugin: "card".to_owned(),
                name: Some("Mine".to_owned()),
                view: Some("hours".to_owned()),
                out: Some(false),
                when: Some(None),
                theme: Some("board".to_owned()),
                place: None,
                imperial: None,
                settings: map(json!({ "text": "A & B", "color": "blue" })),
                secrets: BTreeMap::new(),
            },
        ),
        (
            "change=remove&id=one",
            Change::Remove {
                id: "one".to_owned(),
            },
        ),
        ("change=start&setup=", Change::Start),
    ];
    let world = World::new(setup());
    for (form, change) in forms {
        let answer = world.post("/change", &format!("{form}&seen=18446744073709551615"));
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{form}");
        let seen = u64::MAX;
        assert_eq!(
            world.calls(),
            [Call::Change(Edit { change, seen })],
            "{form}"
        );
    }

    for form in [
        "",
        "change=nothing",
        "change=language",
        "change=place&place=Berlin",
        "change=panel&rotation=45",
        "change=buttons&buttons.B=jump",
        "change=schedule&order=one&change_every_minutes=1&by_hand_minutes=1",
        "change=schedule&order=one&turns=1&change_every_minutes=often&by_hand_minutes=1",
        "change=schedule&order=one&turns=1&change_every_minutes=0&by_hand_minutes=1",
        "change=schedule&order=one&turns=0&by_hand_minutes=1&when.one=chosen&from.one=9&to.one=",
        "change=screen&plugin=card&when=sometimes",
        "change=screen&plugin=card&place=own&town=Berlin",
        "change=now",
        "change=screen&plugin=card&when=chosen&day=mon&from=25&to=10:00",
        "change=screen&plugin=card&when=chosen",
    ] {
        let answer = world.post("/change", form);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{form}");
        assert_eq!(world.calls(), [], "{form}");
    }
}

/// The order of the starter's list, in which all four are always on.
const ORDER: &str = "&order=weather&order=one&order=two&order=three";

#[test]
fn a_form_gives_hours_that_count() {
    let state = World::new(setup()).state.lock().unwrap().clone();
    let make = |form: &str| -> Result<Settings, Refusal> {
        let change = read(&Form::parse(form.as_bytes()), &state, None)?.change;
        let seen = change.seen(&state.setup.settings);
        Edit { change, seen }.apply(&state.setup, &["en"], &["calendar"])
    };
    let when = |settings: &Settings, id: &str| {
        let mut screens = settings.screens.iter();
        screens.find(|its| its.id == id).unwrap().when.clone()
    };
    let schedule = format!("change=schedule&turns=0&by_hand_minutes=10{ORDER}");

    let noon = Hours {
        days: Vec::new(),
        from: time(12, 0, 0, 0),
        to: time(14, 0, 0, 0),
    };
    let week = "&day.two=mon&day.two=tue&day.two=wed&day.two=thu&day.two=fri&day.two=sat\
        &day.two=sun";
    let typed = format!("{schedule}&when.two=chosen{week}&from.two=12&to.two=14");
    for form in [typed, format!("{schedule}&when.two=always&give=two")] {
        let settings = make(&form).unwrap();
        assert_eq!(when(&settings, "two"), Some(noon.clone()), "{form}");
        assert_eq!(ids(&settings), ["two", "weather", "one", "three"], "{form}");
    }
    let refusal = make(&format!("{schedule}&when.two=chosen&from.two=12&to.two=14"));
    let (field, reason) = ("days.two".to_owned(), "no_day");
    assert_eq!(refusal, Err(Refusal::Wrong { field, reason }));

    let new = "change=screen&plugin=card&settings.text=Hi&settings.color=red";
    let settings = make(&format!("{new}&when=chosen&day=mon&from=12&to=14")).unwrap();
    assert_eq!(ids(&settings)[..2], ["card", "weather"]);
}

fn ids(settings: &Settings) -> Vec<&str> {
    let screens = settings.screens.iter();
    screens.map(|screen| screen.id.as_str()).collect()
}

#[test]
fn a_dialog_leaves_the_open_forms_right() {
    let world = World::new(setup());
    let today = Some(date(2026, 12, 29));
    let state = || world.state.lock().unwrap().clone();
    let save = |form: &str, seen: Option<u64>| -> Result<(), Refusal> {
        let state = state();
        let mut edit = read(&Form::parse(form.as_bytes()), &state, today)?;
        edit.seen = seen.unwrap_or(edit.change.seen(&state.setup.settings));
        let settings = edit.apply(&state.setup, &["en"], &["calendar"])?;
        world.state.lock().unwrap().setup.settings = settings;
        Ok(())
    };
    let seen = |form: &str| {
        let state = state();
        let edit = read(&Form::parse(form.as_bytes()), &state, today).unwrap();
        edit.change.seen(&state.setup.settings)
    };
    save(
        "change=screen&id=one&plugin=card&when=chosen&day=mon&from=6&to=9&settings.text=1\
         &settings.color=red",
        None,
    )
    .unwrap();
    // It has moved above the one that is always on.
    let schedule = "change=schedule&turns=0&by_hand_minutes=30&order=one&order=weather\
        &order=two&order=three";
    let own = "change=screen&id=two&plugin=card&name=Mine&settings.text=2&settings.color=red";
    let (seen_schedule, seen_own) = (seen(schedule), seen(own));
    assert_eq!(ids(&state().setup.settings)[0], "one");

    save("change=now&rest=two", None).unwrap();
    save("change=now&out=one", None).unwrap();
    save(own, Some(seen_own)).unwrap();
    // The page still has its hours, or already says that it is not in the schedule.
    for when in [
        "&when.one=chosen&day.one=mon&from.one=6&to.one=9",
        "&when.one=off",
    ] {
        save(&format!("{schedule}{when}"), Some(seen_schedule)).unwrap();
        let settings = state().setup.settings;
        let [first, _, two, _] = &settings.screens[..] else {
            panic!("{settings:?}")
        };
        assert!(first.out && first.when.is_some(), "{first:?}");
        assert_eq!((two.rests_on, two.name.as_deref()), (today, Some("Mine")));
    }
    assert_eq!(state().setup.settings.by_hand_minutes, 30);

    // On its own page, hours also put it back.
    save("change=screen&id=one&plugin=card&when=always", None).unwrap();
    let settings = state().setup.settings;
    assert!(!settings.screens[0].out && settings.screens[0].when.is_none());
}

#[test]
fn what_the_panel_cannot_is_not_a_change() {
    let mut mono = setup();
    mono.panel.palette = Palette::Mono;
    (mono.panel.fast, mono.panel.light) = (None, false);
    mono.panel.most_margin = 0;
    let world = World::new(mono);
    let margins = "margin.top=1&margin.right=1&margin.bottom=1&margin.left=1";
    let form = format!("change=panel&rotation=180&fast=on&light=on&{margins}");
    world.post("/change", &form);
    let panel = Change::Panel {
        rotation: Turn::Half,
        fast: None,
        light: None,
        margins: None,
    };
    world.post(
        "/change",
        "change=screen&id=one&plugin=card&when=always&settings.text=Hi&settings.color=blue",
    );
    let screen = Change::Screen {
        id: Some("one".to_owned()),
        plugin: "card".to_owned(),
        name: None,
        view: None,
        out: Some(false),
        when: Some(None),
        theme: None,
        place: None,
        imperial: None,
        settings: map(json!({ "text": "Hi" })),
        secrets: BTreeMap::new(),
    };
    let calls = [panel, screen].map(|change| Call::Change(Edit { change, seen: 0 }));
    assert_eq!(world.calls(), calls);
}

#[test]
fn a_missing_box_is_off() {
    let mut setup = setup();
    let card = Arc::make_mut(setup.plugins.get_mut("card").unwrap());
    card.settings = serde_json::from_value(json!([
        { "key": "big", "type": "bool", "default": true },
        { "key": "small", "type": "bool", "default": false }
    ]))
    .unwrap();
    let world = World::new(setup);
    let form = "change=screen&plugin=card&when=always&settings.small=on";
    world.post("/change", form);
    let calls = world.calls();
    let [Call::Change(edit)] = &calls[..] else {
        panic!("{calls:?}")
    };
    let Change::Screen { settings, .. } = &edit.change else {
        panic!("{edit:?}")
    };
    assert_eq!(*settings, map(json!({ "big": false, "small": true })));
}

#[test]
fn calendars_come_several_times() {
    let mut setup = setup();
    let card = Arc::make_mut(setup.plugins.get_mut("card").unwrap());
    card.settings =
        serde_json::from_value(json!([{ "key": "of", "type": "calendar", "default": [] }]))
            .unwrap();
    let world = World::new(setup);
    let state = world.state.lock().unwrap().clone();
    for (fields, chosen) in [
        ("&settings.of=&settings.of=Work", json!({ "of": ["Work"] })),
        (
            "&settings.of=&settings.of=Work&settings.of=Family",
            json!({ "of": ["Work", "Family"] }),
        ),
        ("&settings.of=", json!({ "of": [] })),
        ("", json!({})), // the form does not show it
    ] {
        let form = format!("change=screen&plugin=card&when=always{fields}");
        let edit = read(&Form::parse(form.as_bytes()), &state, None).unwrap();
        let Change::Screen { settings, .. } = edit.change else {
            unreachable!()
        };
        assert_eq!(settings, map(chosen), "{fields}");
    }
}

#[test]
fn what_a_page_writes_can_be_read() {
    let world = World::new(setup());
    let state = world.state.lock().unwrap().clone();
    for value in [
        None,
        Some(Role::Refresh),
        Some(Role::Nothing),
        Some(Role::Action(3)),
        Some(Role::Screen("a.b".to_owned())),
    ] {
        let form = format!("change=buttons&buttons.B={}", role(value.as_ref()));
        let Change::Buttons { roles, .. } = read(&Form::parse(form.as_bytes()), &state, None)
            .unwrap()
            .change
        else {
            unreachable!()
        };
        assert_eq!(roles.get("B"), value.as_ref());
    }
    for turn in [Turn::None, Turn::Right, Turn::Half, Turn::Left] {
        let form = format!("change=panel&rotation={}", degrees(turn));
        let edit = read(&Form::parse(form.as_bytes()), &state, None).unwrap();
        assert!(matches!(edit.change, Change::Panel { rotation, .. } if rotation == turn));
    }
}

#[test]
fn a_saved_form_leads_on() {
    let world = World::new(setup());
    let screen = "change=screen&plugin=card&when=always";
    let schedule = "change=schedule&order=one&turns=0&by_hand_minutes=10";
    let place = encoded(&place(&berlin()));
    for (form, next) in [
        ("change=language&lang=ru", "/settings/language?saved"),
        (
            &*format!("change=place&place={place}"),
            "/settings/place?saved",
        ),
        ("change=panel&rotation=0", "/settings/panel?saved"),
        ("change=buttons", "/settings/buttons?saved"),
        (schedule, "/schedule?saved"),
        ("change=now&rest=one", "/schedule?saved"),
        (&format!("{screen}&id=one"), "/plugins/one?saved"),
        (screen, "/plugins/new%2Fone/added?saved"),
        ("change=remove&id=one", "/plugins?deleted&saved"),
        // Nobody is led away from here.
        (
            &format!("{screen}&id=%2F%2Fexample.com%0A"),
            "/plugins/%2F%2Fexample.com%0A?saved",
        ),
        ("change=language&setup=&lang=ru", "/setup"),
        ("change=zone&setup=&time_zone=UTC", "/setup"),
        (&format!("change=place&setup=&place={place}"), "/setup"),
        ("change=panel&setup=&rotation=0", "/setup/ready"),
        ("change=start&setup=", "/setup/done"),
    ] {
        for (draws, end) in [(Some(true), "=draws"), (Some(false), "=still"), (None, "")] {
            *world.saved.lock().unwrap() = Ok(Saved {
                screen: form.eq(screen).then(|| "new/one".to_owned()),
                draws,
            });
            let answer = world.post("/change", form);
            assert_eq!(answer.status, StatusCode::SEE_OTHER, "{form}");
            let next = match next.ends_with("saved") {
                true => format!("{next}{end}"),
                false => next.to_owned(),
            };
            assert_eq!(answer.header(LOCATION), next);
        }
    }
    for (saved, sentence) in [
        ("saved=draws", "The panel is drawing, about 19 seconds."),
        ("saved=still", "Nothing on the panel changes now."),
        (
            "saved",
            "If the picture on the panel changes, it takes about 19 seconds.",
        ),
    ] {
        let page = world.get(&format!("/nowhere?{saved}")).text();
        assert!(page.contains(&format!("Saved. {sentence}")), "{page}");
    }

    // A form that is refused comes again on its own page.
    let world = World::new(setup());
    *world.saved.lock().unwrap() = Err(Refusal::Wrong {
        field: "name".to_owned(),
        reason: "too_long",
    });
    for (form, part) in [
        (screen, "<h2>Add another: “Card”</h2>"),
        (&*format!("{screen}&id=one"), "<h2>Card 2</h2>"),
        (
            "change=remove&id=one",
            "<p class=\"up\"><a href=\"/plugins/one\">",
        ),
        ("change=now&out=one", "<h2>Schedule</h2>"),
    ] {
        let again = world.post("/change", form).text().replace("&#x2f;", "/");
        assert!(again.contains(part), "{part}: {again}");
        assert!(again.contains("The most is 40 characters."));
    }
}

#[test]
fn times_as_people_type_them() {
    let world = World::new(setup());
    let state = world.state.lock().unwrap().clone();
    let hours = |from: &str| {
        let form = format!(
            "change=schedule&order=one&turns=0&by_hand_minutes=0&when.one=chosen&day.one=mon\
             &from.one={}&to.one=23:59",
            encoded(from)
        );
        let edit = read(&Form::parse(form.as_bytes()), &state, None);
        edit.map(|edit| match edit.change {
            Change::Schedule { mut when, .. } => when.remove("one").unwrap().unwrap().from,
            other => panic!("{other:?}"),
        })
    };
    for (typed, meant) in [
        ("6", time(6, 0, 0, 0)),
        ("06", time(6, 0, 0, 0)),
        ("630", time(6, 30, 0, 0)),
        ("0630", time(6, 30, 0, 0)),
        ("6:30", time(6, 30, 0, 0)),
        ("06:30", time(6, 30, 0, 0)),
        ("6.30", time(6, 30, 0, 0)),
        ("6,30", time(6, 30, 0, 0)),
        ("6 30", time(6, 30, 0, 0)),
        ("  6:30 ", time(6, 30, 0, 0)),
        ("0", time(0, 0, 0, 0)),
        ("23:59", time(23, 59, 0, 0)),
        ("24:00", time(0, 0, 0, 0)),
    ] {
        assert_eq!(hours(typed), Ok(meant), "{typed}");
    }
    for typed in [
        "25", "6:75", "2460", "24:01", "half six", "", ":", "6:3", "6:300", "+6", "-6:30",
        "6:30:00", "\u{0665}", "é0",
    ] {
        let wrong = Refusal::Wrong {
            field: "from.one".to_owned(),
            reason: "no_time",
        };
        assert_eq!(hours(typed), Err(wrong), "{typed}");
    }

    let form = "change=screen&id=one&plugin=card&when=chosen&day=mon&from=half+six&to=07:00";
    let page = world.post("/change", form).text();
    assert!(
        page.contains("There is no such time. Write it like this: 06:30."),
        "{page}"
    );
    assert!(page.contains("name=\"from\" value=\"half six\""));
    for (lang, says) in [
        ("en", "Write it like this: 6:30\u{202f}AM."),
        ("es", "Escríbela así: 6:30\u{202f}a.\u{202f}m.<"),
        ("zh-Hans", "像这样写：上午6:30。"),
    ] {
        let mut state = world.state.lock().unwrap();
        state.setup.settings.lang = Some(lang.to_owned());
        state.setup.settings.twelve_hours = true;
        drop(state);
        let page = world.post("/change", form).text();
        assert!(page.contains(says), "{page}");
    }
}

/// Those that people read, that stand in a field, or that a script says.
#[test]
fn with_12_hours_no_page_has_a_time_of_24() {
    let is_digit = |text: &str| text.starts_with(|letter: char| letter.is_ascii_digit());
    let (mut found, mut hours) = (0, BTreeSet::new());
    for world in [with_problems(), with_calendars(), with_inputs("clock")] {
        let mut state = world.state.lock().unwrap();
        state.setup.settings.twelve_hours = true;
        state.by_hand = Some(Some(Duration::from_secs(600)));
        state.setup.settings.screens[0].when = Some(Hours {
            days: Vec::new(),
            from: time(22, 0, 0, 0),
            to: time(9, 30, 0, 0),
        });
        drop(state);
        *world.places.lock().unwrap() = Ok(vec![berlin()]);
        *world.trial.lock().unwrap() = Ok(trial(None));
        let mut pages: Vec<_> = ADDRESSES
            .iter()
            .chain(&["/settings/place?q=Berlin", "/plugins/today"])
            .chain(&["/plugins/today/calendar?name=Work", "/plugins/note"])
            .map(|address| (*address, world.get(address)))
            .collect();
        pages.push((
            "tried",
            world.post("/calendars/try", "from=today&link=club.example"),
        ));
        *world.saved.lock().unwrap() = Err(Refusal::Changed);
        let form = "change=schedule&seen=7&turns=0&by_hand_minutes=10&order=weather&order=one\
                    &when.weather=chosen&from.weather=6+AM&to.weather=9+PM&day.weather=mon";
        pages.push(("refused", world.post("/change", form)));
        for (address, answer) in pages {
            let page = page(&answer);
            let fields = page.split("class=\"clock\"").skip(1);
            let fields = fields.map(|rest| values(rest, "value")[0]);
            let fields = fields.collect::<Vec<_>>().join("\n");
            let text = format!("{}\n{fields}\n", read_or_said(&page));
            for (place, _) in text.match_indices(':') {
                let (before, after) = (&text[..place], &text[place + 1..]);
                let ends = before.ends_with(|letter: char| letter.is_ascii_digit());
                // Not the port of an address.
                let is_time = ends && is_digit(after) && is_digit(&after[1..]);
                if is_time && !is_digit(&after[2..]) {
                    let rest = &after[2..];
                    let is_twelve = ["\u{202f}AM", "\u{202f}PM"]
                        .iter()
                        .any(|its| rest.starts_with(its));
                    let begin = before.rfind('\n').map_or(0, |begin| begin + 1);
                    assert!(is_twelve, "{address}: {}", &text[begin..place + 3]);
                    found += 1;
                    hours.insert(address);
                }
            }
        }
    }
    assert!(found > 40, "{found}");
    for address in [
        "/",
        "/schedule",
        "/settings",
        "/settings/place?q=Berlin",
        "refused",
    ] {
        assert!(hours.contains(address), "{address} in {hours:?}");
    }
}

#[test]
fn today_is_that_of_the_board() {
    let world = World::new(setup());
    let rest = |time: &str| {
        world.now.lock().unwrap().wall = Some(time.parse().unwrap());
        world.get("/"); // the phone is there on a new day, which is kept
        world.calls();
        world.post("/change", "change=now&rest=one");
        match &world.calls()[..] {
            [Call::Change(edit)] => match edit.change {
                Change::Rest { day, .. } => day.unwrap(),
                _ => panic!("{edit:?}"),
            },
            calls => panic!("{calls:?}"),
        }
    };
    world.state.lock().unwrap().setup.settings.time_zone = Some("Europe/Berlin".to_owned());
    assert_eq!(rest("2026-12-29T22:59:00Z"), date(2026, 12, 29));
    assert_eq!(rest("2026-12-29T23:01:00Z"), date(2026, 12, 30));

    world.now.lock().unwrap().wall = None;
    let answer = world.post("/change", "change=now&rest=one");
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(answer.text().contains("does not know the time yet"));
    assert_eq!(world.calls(), []);
}

#[test]
fn a_script_may_ask_for_json() {
    let mut world = World::new(setup());
    let form = "change=now&out=one";
    assert_eq!(world.post("/change", form).status, StatusCode::SEE_OTHER);
    world.kind = "application/json".to_owned();
    for (draws, json) in [
        (Some(true), r#"{"draws":true}"#),
        (Some(false), r#"{"draws":false}"#),
        (None, r#"{"draws":null}"#),
    ] {
        *world.saved.lock().unwrap() = Ok(Saved {
            screen: None,
            draws,
        });
        let answer = world.post("/change", form);
        assert_eq!((answer.status, &*answer.text()), (StatusCode::OK, json));
        assert_eq!(answer.header(CONTENT_TYPE), "application/json");
    }
    let unknown = Refusal::Wrong {
        field: "out".to_owned(),
        reason: "unknown",
    };
    world.state.lock().unwrap().setup.settings.lang = Some("ru".to_owned());
    for (refusal, form, status, sentence) in [
        (Refusal::Changed, form, 409, "Кто-то другой уже это изменил"),
        (
            Refusal::Changed,
            "change=now&out=gone",
            409,
            "Кто-то другой удалил этот плагин",
        ),
        (
            unknown,
            form,
            422,
            "Здесь так нельзя. Выберите что-нибудь другое.",
        ),
        (
            Refusal::NotSaved("secret".to_owned()),
            form,
            500,
            "Карта памяти в маленьком компьютере заполнена или износилась. \
             Панель работает с прежними настройками.",
        ),
    ] {
        *world.saved.lock().unwrap() = Err(refusal);
        let answer = world.post("/change", form);
        assert_eq!(
            (answer.status.as_u16(), &*answer.text()),
            (status, sentence)
        );
    }
}

/// The fields of a list, as a page writes them: two open lines and one that is done.
const TASKS: &str = "input.line=11&input.seen.11=7/0/0&input.text.11=Milk&input.line=12\
    &input.seen.12=8/0/1&input.text.12=Call+Ann&input.line=13&input.seen.13=9/1/2\
    &input.done=12&input.done=13&input.new=Bread&input.new=";

fn sent(id: u64, text: Option<&str>, done: bool, (mark, was_done): (u32, bool)) -> SentLine {
    let place = id as usize - 11;
    SentLine {
        id,
        text: text.map(str::to_owned),
        done,
        seen: Seen {
            mark,
            done: was_done,
            place,
        },
    }
}

/// What `TASKS` says.
fn tasks(button: Option<LineButton>) -> Entry {
    Entry::List {
        lines: vec![
            sent(11, Some("Milk"), false, (7, false)),
            sent(12, Some("Call Ann"), true, (8, false)),
            sent(13, None, true, (9, true)),
        ],
        new: vec!["Bread".to_owned(), String::new()],
        button,
    }
}

/// The same form on a page that is open since this moment.
fn fresh(world: &World, form: &str) -> String {
    let state = world.state.lock().unwrap();
    let edit = read(&Form::parse(form.as_bytes()), &state, None).unwrap();
    let seen = edit.change.seen(&state.setup.settings);
    form.replacen("&seen=7", &format!("&seen={seen}"), 1)
}

fn message(text: &str) -> Entry {
    Entry::Text {
        text: text.to_owned(),
        seen: None,
    }
}

#[test]
fn a_form_becomes_an_entry() {
    let world = with_inputs("entry");
    let read = |plugin: &str, form: &str| {
        let state = world.state.lock().unwrap();
        read_entry(
            &Form::parse(form.as_bytes()),
            &state.setup.plugins[plugin].clone(),
        )
    };
    let written = "2026-12-29T07:10:00.123Z";
    let seen = written.parse().ok();
    let text = "Soup\r\nis <here>".to_owned();
    for (plugin, form, entry) in [
        ("note", "change=screen&settings.at_once=on".to_owned(), None),
        (
            "note",
            format!("input.text={}&input.seen={written}", encoded(&text)),
            Some(Entry::Text { text, seen }),
        ),
        (
            "note",
            "input.text=Hi&input.seen=".to_owned(),
            Some(message("Hi")),
        ),
        ("note", "input.text=".to_owned(), Some(message(""))),
        (
            "note",
            format!("input.text=Hi&input.seen={written}&input.erase=1"),
            Some(Entry::Clear {
                seen: seen.unwrap(),
            }),
        ),
        ("tasks", TASKS.to_owned(), Some(tasks(None))),
        (
            "tasks",
            format!("{TASKS}&input.up=12"),
            Some(tasks(Some(LineButton::Up(12)))),
        ),
        (
            "tasks",
            format!("{TASKS}&input.down=11"),
            Some(tasks(Some(LineButton::Down(11)))),
        ),
        (
            "tasks",
            format!("{TASKS}&input.delete=13"),
            Some(tasks(Some(LineButton::Delete(13)))),
        ),
        (
            "tasks",
            "input.new=Milk".to_owned(),
            Some(Entry::List {
                lines: Vec::new(),
                new: vec!["Milk".to_owned()],
                button: None,
            }),
        ),
    ] {
        assert_eq!(read(plugin, &form), Ok(entry), "{form}");
    }
    for (plugin, form, field) in [
        ("note", "input.seen=", "input.text"),
        ("note", "input.text=Hi&input.seen=yesterday", "input.seen"),
        ("note", "input.text=Hi&input.erase=1", "input.seen"),
        ("note", "input.new=Milk", "input.text"),
        ("tasks", "input.line=11&input.text.11=Milk", "input.seen.11"),
        ("tasks", "input.line=11&input.seen.11=7/0", "input.seen.11"),
        (
            "tasks",
            "input.line=11&input.seen.11=7/2/0",
            "input.seen.11",
        ),
        (
            "tasks",
            "input.line=11&input.seen.11=7/0/0/0",
            "input.seen.11",
        ),
        ("tasks", "input.line=one", "input.line"),
        ("tasks", "input.done=-1", "input.done"),
        ("tasks", "input.up=", "input.up"),
        ("card", "input.text=Hi", "input"),
    ] {
        let wrong = Refusal::Wrong {
            field: field.to_owned(),
            reason: "unknown",
        };
        assert_eq!(read(plugin, form), Err(wrong), "{form}");
    }
}

#[test]
fn the_largest_form_fits() {
    let world = with_inputs("largest");
    let form = "change=screen&seen=7&id=tasks&plugin=tasks&when=chosen&from=06:30&to=09:00&name=";
    let mut form = fresh(&world, form) + &encoded(&"я".repeat(40));
    for day in ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] {
        form += &format!("&day={day}");
    }
    let text = encoded(&"я".repeat(80));
    for number in 0..70_u64 {
        let (id, is_done) = (1_767_000_000_000 + number, number >= 50);
        let done = u8::from(is_done);
        form += &format!("&input.line={id}&input.seen.{id}=4294967295/{done}/{number}");
        form += &match is_done {
            true => format!("&input.done={id}"),
            false => format!("&input.text.{id}={text}"),
        };
    }
    assert!(form.len() < 48 * 1024, "{}", form.len());
    let answer = world.post("/change", &form);
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    let calls = world.calls();
    let Some(Call::Enter(_, Entry::List { lines, .. })) = calls.last() else {
        panic!("{calls:?}")
    };
    assert_eq!(lines.len(), 70);
    assert_eq!(lines[49].text.as_ref().unwrap().chars().count(), 80);
}

#[test]
fn settings_and_entry_go_together() {
    let mut world = with_inputs("together");
    world.is_real.store(true, Ordering::SeqCst);
    let enter = |id: &str, text: &str| Call::Enter(id.to_owned(), message(text));
    let old = "change=screen&seen=7&id=note&plugin=note&input.seen=";

    // The settings are as before, whatever the form has seen.
    let same = format!("{old}&settings.at_once=on&input.text=Hello");
    world.state.lock().unwrap().setup.settings.screens[4].settings =
        map(json!({ "at_once": true }));
    let answer = world.post("/change", &same);
    assert_eq!(answer.header(LOCATION), "/plugins/note?saved=draws");
    assert_eq!(world.calls(), [enter("note", "Hello")]);
    *world.entered.lock().unwrap() = Ok(false);
    let answer = world.post("/change", &same);
    assert_eq!(answer.header(LOCATION), "/plugins/note?saved=still");
    world.calls();

    // Others come first. One of the two makes the panel draw.
    let other = fresh(&world, &same).replace("&settings.at_once=on", "");
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: None,
        draws: Some(true),
    });
    let answer = world.post("/change", &other);
    assert_eq!(answer.header(LOCATION), "/plugins/note?saved=draws");
    let calls = world.calls();
    assert!(matches!(calls[0], Call::Change(_)), "{calls:?}");
    assert_eq!(calls[1..], [enter("note", "Hello")]);

    // Nobody hears of an entry if its settings are refused.
    let late = world.post("/change", &same); // the form is older than that change
    assert_eq!(late.status, StatusCode::CONFLICT);
    let wrong = format!("{same}&when=chosen&from=9&to=10");
    let answer = world.post("/change", &wrong);
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let wrong = format!("{other}&when=chosen&from=soon&to=10");
    let answer = world.post("/change", &wrong);
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(world.calls(), []);

    // A new plugin has its id before its message comes.
    let new = "change=screen&seen=7&plugin=note&settings.at_once=on&input.text=First";
    let new = fresh(&world, new);
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: Some("note-2".to_owned()),
        draws: Some(false),
    });
    let answer = world.post("/change", &new);
    assert_eq!(answer.header(LOCATION), "/plugins/note-2/added?saved=still");
    let calls = world.calls();
    assert!(matches!(calls[0], Call::Change(_)), "{calls:?}");
    assert_eq!(calls[1..], [enter("note-2", "First")]);
    world.kind = "application/json".to_owned();
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: Some("note-3".to_owned()),
        draws: Some(false),
    });
    let answer = world.post("/change", &new);
    assert_eq!(answer.text(), r#"{"draws":false,"screen":"note-3"}"#);
    world.calls();

    // The loop refuses the first message, but the plugin is there.
    world.kind = "text/html".to_owned();
    *world.saved.lock().unwrap() = Ok(Saved {
        screen: Some("note-4".to_owned()),
        draws: Some(false),
    });
    *world.entered.lock().unwrap() = Err(Refusal::Changed);
    let answer = world.post("/change", &new);
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let page = answer.text();
    let id = "<input type=\"hidden\" name=\"id\" value=\"note-4\">";
    assert!(page.contains(id), "{page}");
    let calls = world.calls();
    assert_eq!(calls[1..], [enter("note-4", "First")]);
}

/// The page of a refused form writes it anew.
#[test]
fn a_refused_message_can_be_sent_again() {
    let world = with_inputs("again");
    let mut state = world.state.lock().unwrap();
    let old = "2026-12-29T07:10:00.123Z";
    let form = format!("change=screen&seen=7&id=note&plugin=note&input.text=Mine&input.seen={old}");
    for sent in [Some("2026-12-29T08:20:00Z"), None] {
        let message = sent.map(|sent| json!({ "message": { "text": "Theirs", "sent": sent } }));
        let its = map(message.unwrap_or_else(|| json!({})));
        state.states.insert("note".to_owned(), its);
        let mut form = Form::parse(form.as_bytes());
        form.renew(&state, None);
        let entry = Entry::Text {
            text: "Mine".to_owned(),
            seen: sent.map(|sent| sent.parse().unwrap()),
        };
        let manifest = &state.setup.plugins["note"];
        assert_eq!(read_entry(&form, manifest), Ok(Some(entry)));
    }
}

#[test]
fn a_message_needs_a_clock() {
    let world = with_inputs("clock");
    world.now.lock().unwrap().wall = None;
    let answer = world.post(
        "/change",
        "change=screen&seen=7&id=note&plugin=note&input.text=Hi&settings.at_once=on",
    );
    assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(world.calls(), []);
}

#[test]
fn a_tick_is_saved_at_once() {
    let world = with_inputs("tick");
    let tick = |line, done| Call::Enter("tasks".to_owned(), Entry::Tick { line, done });
    for (form, call, draws) in [
        ("screen=tasks&line=11&done=on", tick(11, true), true),
        ("screen=tasks&line=12", tick(12, false), false),
    ] {
        *world.entered.lock().unwrap() = Ok(draws);
        let answer = world.post("/enter", form);
        assert_eq!(answer.status, StatusCode::OK, "{form}");
        assert_eq!(answer.header(CONTENT_TYPE), "application/json");
        assert_eq!(answer.text(), format!("{{\"draws\":{draws}}}"));
        assert_eq!(world.calls(), [call]);
    }
    for form in ["", "screen=tasks", "screen=tasks&line=first", "line=11"] {
        let answer = world.post("/enter", form);
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{form}");
        assert_eq!(world.calls(), []);
    }
    for (refusal, status, sentence) in [
        (Refusal::Changed, 409, "This task is no longer on the list."),
        (Refusal::Gone, 404, "Someone else has deleted this plugin"),
        (
            Refusal::NoClock,
            503,
            "The panel does not know the time yet, so it cannot take this. Try again in a minute.",
        ),
        (
            Refusal::NotSaved("secret".to_owned()),
            500,
            "The memory card in the small computer is full or worn out. \
             The panel keeps working with the old settings.",
        ),
        (
            Refusal::Wrong {
                field: "input".to_owned(),
                reason: "unknown",
            },
            422,
            "This is not possible here. Choose something else.",
        ),
    ] {
        *world.entered.lock().unwrap() = Err(refusal);
        let answer = world.post("/enter", "screen=tasks&line=13&done=on");
        assert_eq!(
            (answer.status.as_u16(), &*answer.text()),
            (status, sentence)
        );
    }
}

#[test]
fn an_entry_is_answered_after_saving() {
    let world = with_inputs("saving");
    world.is_slow.store(true, Ordering::SeqCst);
    let form = "screen=tasks&line=11&done=on";
    for (is_saved, status) in [
        (true, StatusCode::OK),
        (false, StatusCode::INTERNAL_SERVER_ERROR),
    ] {
        thread::scope(|scope| {
            let asked = scope.spawn(|| world.post("/enter", form).status);
            let start = Instant::now();
            while world.late.lock().unwrap().is_empty() {
                assert!(start.elapsed() < Duration::from_secs(5));
                thread::sleep(Duration::from_millis(10));
            }
            thread::sleep(Duration::from_millis(100));
            assert!(!asked.is_finished());
            let answer = world.late.lock().unwrap().pop().unwrap();
            if is_saved {
                answer();
            } else {
                drop(answer); // the keeper has ended
            }
            assert_eq!(asked.join().unwrap(), status);
        });
    }
}

#[test]
fn a_preview_sends_nothing() {
    let world = with_inputs("preview");
    let screen = |id: &str| format!("change=screen&seen=7&id={id}&plugin={id}");
    let forms = [
        (
            format!("{}&input.seen=&input.text=Hello", screen("note")),
            message("Hello"),
            "note",
        ),
        (format!("{}&{TASKS}", screen("tasks")), tasks(None), "tasks"),
        (
            "change=screen&plugin=note&input.text=New".to_owned(),
            message("New"),
            "note-2",
        ),
    ];
    for (form, entry, id) in forms {
        for is_address in [false, true] {
            let answer = match is_address {
                true => world.get(&format!("/preview?{form}")),
                false => world.post("/preview", &form),
            };
            assert_eq!(answer.status, StatusCode::OK, "{form}");
            let calls = world.calls();
            let with = Call::With {
                photo: None,
                entry: Some(entry.clone()),
            };
            assert_eq!(calls[0], with);
            let Call::Draw { of, .. } = &calls[1] else {
                panic!("{calls:?}")
            };
            assert_eq!(*of, Subject::Screen(id.to_owned()));
            assert_eq!(calls.len(), 2);
        }
    }
    let wrong = format!("{}&input.line=one", screen("tasks"));
    let answer = world.post("/preview", &wrong);
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(world.calls(), []);
}

/// The pages that search for a place come with the plugins, but the way there and back is here.
#[test]
fn a_search_keeps_the_form() {
    let world = World::new(setup());
    let form = "change=screen&seen=7&id=weather&plugin=weather&when=chosen&day=mon&day=sat\
        &from=half+six&to=&theme=board&name=%3CMine%3E&view=hours&place=own&settings.a=\
        &settings.a=1&unknown=2";
    for address in ["/plugins/weather/place", "/plugins/add/weather/place"] {
        world.post(address, &format!("{form}&q=+K%C3%B6ln+"));
        let found = Call::Find("Köln".to_owned(), "en".to_owned());
        assert_eq!(world.calls(), [found], "and nothing is saved");
        world.post(address, form);
        assert_eq!(world.calls(), []);
    }
    let typed = Form::parse(format!("{form}&q=Berlin").as_bytes()).carried();
    let hidden: Vec<_> = typed
        .iter()
        .map(|(name, value)| format!("{}={}", encoded(name), encoded(value)))
        .collect();
    let back = Form::parse(hidden.join("&").as_bytes());
    assert_eq!(back.carried(), Form::parse(form.as_bytes()).carried());
}

#[test]
fn the_folders_are_read_again() {
    let world = World::new(setup());
    let answer = world.post("/plugins/again", "");
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), "/plugins?again");
    assert_eq!(world.calls(), [Call::Again]);
    let other = world.post("/schedule", "");
    assert_eq!(other.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[test]
fn a_form_presses_a_button() {
    let world = World::new(setup());
    {
        let status = &mut world.live.lock().unwrap().status;
        status.screens = vec![("one".to_owned(), "Card".to_owned())];
        status.blinks = 17;
    }
    let press = [true, false].map(|down| Call::Send(Event::Button { place: 1, down }));
    let command = |command| vec![Call::Send(Event::Command(command))];
    for (form, calls, next) in [
        ("button=B", press.to_vec(), "/?pressed=B&blinks=17"),
        ("show=one", command(Command::Show("one".to_owned())), "/"),
        ("do=next", command(Command::Next), "/"),
        ("do=refresh", command(Command::Refresh), "/"),
        ("do=list", command(Command::List), "/"),
        ("button=E", Vec::new(), "/"),
        ("button=", Vec::new(), "/"),
        ("show=gone", Vec::new(), "/"),
        ("do=home", Vec::new(), "/"),
    ] {
        let answer = world.post("/input", form);
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{form}");
        assert_eq!(answer.header(LOCATION), next, "{form}");
        assert_eq!(world.calls(), calls, "{form}");
    }
    let json = world.post("/input", r#"{ "command": "next" }"#);
    assert_eq!(json.status, StatusCode::NO_CONTENT);
    assert_eq!(world.calls(), command(Command::Next));
    for wrong in ["", "other=1", "{", r#"{ "do": "next" }"#] {
        let answer = world.post("/input", wrong);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{wrong}");
    }
    assert_eq!(world.calls(), []);
}

#[test]
fn problems_are_checked_again() {
    let world = World::new(setup());
    let problem = |topic| Problem {
        topic,
        cause: Cause::new(Kind::Plain, "no answer"),
        since: None,
        kept: None,
    };
    let rates = Feed::Source {
        screen: "one".to_owned(),
        name: "rates".to_owned(),
    };
    let calendar = |name: &str| Topic::Calendar(name.to_owned());
    let topics = [
        Topic::Panel,
        Topic::Data(rates.clone()),
        calendar("Work"),
        calendar("Family"),
        Topic::Saving,
    ];
    world.state.lock().unwrap().problems = topics.map(problem).into();
    let check = |second| {
        world.now.lock().unwrap().steady = Duration::from_secs(second);
        let answer = world.post("/problems/again", "");
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert_eq!(answer.header(LOCATION), "/settings/problems");
        world.calls()
    };
    let renew = |feed| Call::Send(Event::Renew(feed));
    // Weather has no problem and is left alone.
    let all = [renew(Feed::Calendars), renew(rates), Call::SaveAgain];
    assert_eq!(check(1000), all);
    assert_eq!(check(1030), []);
    assert_eq!(check(1059), []);
    assert_eq!(check(1060), all);
    world.state.lock().unwrap().problems.clear();
    assert_eq!(check(2000), []);
}

#[test]
fn only_about_asks_for_the_newest_version() {
    let world = World::new(setup());
    for address in ["/", "/settings", "/settings/language", "/status"] {
        world.get(address);
        assert!(!world.calls().contains(&Call::Newest), "{address}");
    }
    world.get("/settings/about");
    assert_eq!(world.calls(), [Call::Newest]);
    // During an update nobody needs it.
    let (_, word) = with_system(&world);
    fs::write(&word, "update").unwrap();
    world.get("/settings/about");
    assert_eq!(world.calls(), []);
    fs::write(&word, "back").unwrap();
    world.get("/settings/about");
    assert_eq!(world.calls(), [Call::Newest]);
    // The page does not wait long for an answer.
    world.knows_newest.store(false, Ordering::SeqCst);
    let start = Instant::now();
    world.get("/settings/about");
    let waited = start.elapsed().as_secs_f64();
    assert!((2.9..6.0).contains(&waited), "{waited}");
}

#[test]
fn every_plugin_has_a_colour() {
    let own = ["today", "weather", "calendar", "tasks", "photos", "note"];
    let colors = ["white", "blue", "red", "green", "slate", "yellow"];
    assert_eq!(own.map(sheet), colors);
    let others = ["a", "b", "c", "d", "e", "f"].map(sheet);
    assert_eq!(BTreeSet::from(others), BTreeSet::from(colors));
    assert_eq!(sheet("moon"), sheet("noom"));
}

/// The value of the hidden field `seen` in the form that comes again.
fn seen(page: &str) -> u64 {
    let (_, page) = page.split_once("id=\"edit\"").unwrap();
    let (_, rest) = page.split_once("name=\"seen\" value=\"").unwrap();
    rest.split_once('"').unwrap().0.parse().unwrap()
}

#[test]
fn a_refused_change_keeps_the_entries() {
    let world = World::new(setup());
    let refuse = |refusal| *world.saved.lock().unwrap() = Err(refusal);

    // Two people have changed the times of one screen.
    let theirs = Hours {
        days: vec![
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
        ],
        from: time(6, 30, 0, 0),
        to: time(9, 0, 0, 0),
    };
    world.state.lock().unwrap().setup.settings.screens[1].when = Some(theirs);
    refuse(Refusal::Changed);
    let form = "change=screen&seen=7&id=one&plugin=card&when=chosen&day=mon&day=sat\
        &from=22:00&to=02:00&settings.text=One&settings.color=red";
    let answer = world.post("/change", form);
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let page = answer.text();
    assert!(page.contains("<dd>06:30–09:00, on weekdays</dd>"), "{page}");
    assert!(page.contains("<dd>22:00–02:00, Mon, Sat</dd>"));
    assert!(
        !page.contains("<dd>Red</dd>"),
        "what is the same is not named: {page}"
    );
    let tag = |start: &str| {
        let (_, rest) = page.split_once(start).unwrap();
        rest.split_once('>').unwrap().0
    };
    for (day, is_chosen) in [("mon", true), ("tue", false), ("sat", true)] {
        let day = tag(&format!(
            "<input type=\"checkbox\" name=\"day\" value=\"{day}\""
        ));
        assert_eq!(day.contains(" checked"), is_chosen, "{day}");
    }
    for (name, value) in [("from", "22:00"), ("to", "02:00"), ("settings.text", "One")] {
        let field = tag(&format!(" name=\"{name}\""));
        assert!(field.contains(&format!(" value=\"{value}\"")), "{field}");
    }
    let state = world.state.lock().unwrap().clone();
    let edit = read(&Form::parse(form.as_bytes()), &state, None).unwrap();
    assert_eq!(seen(&page), edit.change.seen(&state.setup.settings));

    // The list has got a screen and lost one meanwhile.
    let form = "change=schedule&seen=7&turns=1&change_every_minutes=30&by_hand_minutes=0\
        &order=gone&order=three&order=two&order=weather&down=three";
    let page = world.post("/change", form).text();
    let order: Vec<_> = page
        .split("name=\"order\" value=\"")
        .skip(1)
        .map(|rest| rest.split_once('"').unwrap().0)
        .collect();
    assert_eq!(order, ["two", "three", "weather", "one"]);
    assert!(!page.contains("<input type=\"hidden\" name=\"down\""));
    assert!(
        page.contains("<dd>Card 3, Card 4, Weather, Card 2</dd>")
            && page.contains("<dd>30 minutes</dd>")
    );

    // It is no longer there.
    let page = world.post("/change", "change=remove&seen=7&id=four").text();
    assert!(
        page.contains("Someone else has deleted this plugin"),
        "{page}"
    );
    assert!(!page.contains("form=\"edit\""));

    refuse(Refusal::Wrong {
        field: "days".to_owned(),
        reason: "no_day",
    });
    let form = "change=screen&seen=7&id=one&plugin=card&when=chosen&from=22:00&to=02:00";
    let answer = world.post("/change", form);
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let page = answer.text();
    assert!(page.contains("One entry needs to be corrected."));
    assert!(page.contains("role=\"alert\" id=\"wrong\">Choose at least one day.</p>"));
    assert!(page.contains("href=\"#wrong\"") && page.matches("id=\"wrong\"").count() == 1);
    assert!(page.contains("name=\"from\" value=\"22:00\""));

    refuse(Refusal::NotSaved("the disk is full".to_owned()));
    let answer = world.post("/change", "change=language&seen=7&lang=ru");
    assert_eq!(answer.status, StatusCode::INTERNAL_SERVER_ERROR);
    let page = answer.text();
    assert!(page.contains("The memory card") && page.contains("href=\"/settings/problems\""));
    assert!(page.contains("name=\"lang\" value=\"ru\" checked"));
    assert_eq!(world.calls().len(), 5);
}

/// All that a page of a plugin shows can be what two people have changed.
#[test]
fn two_versions_differ_in_what_was_changed() {
    let world = World::new(setup());
    {
        let mut state = world.state.lock().unwrap();
        let of = json!([{ "key": "of", "type": "calendar", "default": [] }]);
        let card = Arc::make_mut(&mut state.plugins).get_mut("card");
        let card = &mut Arc::make_mut(card.unwrap()).manifest;
        Arc::make_mut(card).settings = serde_json::from_value(of).unwrap();
        let manifest = card.clone();
        state.setup.plugins.insert("card".to_owned(), manifest);
    }
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    let change = |form: &str| world.post("/change", &format!("change=screen&seen=7&{form}"));

    let page = change("id=weather&plugin=weather&when=always&view=hours").text();
    for text in ["What to show first", "The next days", "Today by the hour"] {
        assert!(page.contains(text), "no {text} in {page}");
    }
    world.state.lock().unwrap().setup.settings.margins.top = 3;
    let form = "margin.top=&margin.right=&margin.bottom=5&margin.left=10";
    let form = format!("change=panel&seen=7&rotation=0&{form}");
    let page = world.post("/change", &form).text();
    for text in ["Space for a mat", "Top 3 mm", "Bottom 5 mm, Left 10 mm"] {
        assert!(page.contains(text), "no {text} in {page}");
    }
    let page = change("id=one&plugin=card&when=always&settings.of=Work").text();
    assert!(
        page.contains("<dd>All</dd>") && page.contains("<dd>Work</dd>"),
        "{page}"
    );
}

/// Marks what a browser would run or show as something else.
const EVIL: &str = "\"'><script>alert(1)</script>";

#[test]
fn texts_are_escaped() {
    let world = World::new(setup());
    let evil = encoded(EVIL);
    world.state.lock().unwrap().setup.settings.screens[1].id = EVIL.to_owned();
    let screen = world.state.lock().unwrap().setup.settings.screens[1].clone();
    let forms = [
        format!("change={evil}&seen={evil}&{evil}={evil}"),
        format!("change=language&lang={evil}&units={evil}"),
        format!("change=zone&time_zone={evil}"),
        format!(
            "change=place&place={}",
            encoded(
                &json!([{
            "name": EVIL, "latitude": 1, "longitude": 1, "time_zone": "Europe/Berlin"
        }, null])
                .to_string()
            )
        ),
        format!("change=buttons&buttons.{evil}=nothing&buttons.B=screen.{evil}"),
        format!("change=schedule&order={evil}&turns={evil}&by_hand_minutes={evil}"),
        format!("change=schedule&order={evil}&turns=0&by_hand_minutes=1&when.{evil}=chosen"),
        format!("change=now&out={evil}"),
        format!(
            "change=screen&id={evil}&plugin={}&when=always&settings.text={evil}",
            screen.plugin
        ),
        format!("change=screen&plugin={evil}&theme={evil}&when=always"),
        format!("change=remove&id={evil}"),
    ];
    let wrong = |field: &str| Refusal::Wrong {
        field: field.to_owned(),
        reason: "unknown",
    };
    for refusal in [
        Refusal::Changed,
        wrong("theme"),
        wrong(EVIL),
        Refusal::NotSaved(EVIL.to_owned()),
    ] {
        *world.saved.lock().unwrap() = Err(refusal);
        for form in &forms {
            let answer = world.post("/change", form);
            let page = answer.text();
            assert!(answer.status.is_client_error() || answer.status.is_server_error());
            assert!(page.contains("</html>"), "{form}: {page}");
            assert!(
                !page.contains("<script>") && !page.contains("\"'>"),
                "{form}: {page}"
            );
        }
    }
    let page = world.get(&format!("/{evil}?q={evil}")).text();
    assert!(!page.contains("<script>"), "{page}");

    // The JSON of a page, a popover, the box of a problem and a found place.
    let world = with_problems();
    {
        let mut state = world.state.lock().unwrap();
        state.setup.settings.screens[1].name = Some("</script><script>".to_owned());
        state.refused[0].name = Some(EVIL.to_owned());
        for problem in &mut state.problems {
            problem.cause.text = EVIL.to_owned();
        }
    }
    let mut visit = world.visit("settings/place");
    visit.query = Form::parse(format!("q={evil}").as_bytes());
    let mut place = berlin();
    place.place.name = EVIL.to_owned();
    place.detail = EVIL.to_owned();
    visit.found = Some(Ok(vec![place.clone()]));
    let found = made_up(&visit);
    visit.found = Some(Ok(Vec::new()));
    let nothing = made_up(&visit);
    visit.located = Some(Ok(vec![place.clone(), place]));
    for page in [found, nothing, made_up(&visit)] {
        assert!(
            !page.contains("<script>") && !page.contains("\"'>"),
            "{page}"
        );
        assert_eq!(
            page.matches("</script>").count(),
            page.matches("<script ").count()
        );
        let data = the_data(&page).unwrap();
        assert_eq!(data["list"][1]["name"], "</script><script>");
    }
}

/// However long the texts in the folder of a plugin are, no page grows with them.
#[test]
fn long_texts_of_a_plugin_are_cut() {
    let long = "W".repeat(5000);
    let world = World::new(setup());
    {
        let mut state = world.state.lock().unwrap();
        let state = &mut *state;
        let action = json!([
            { "id": "go", "label": "t:label", "repeat": false },
            { "id": "on", "label": &long, "repeat": false },
        ]);
        let plugin = Arc::make_mut(&mut state.plugins).get_mut("card");
        let plugin = Arc::make_mut(plugin.unwrap());
        let manifest = Arc::make_mut(&mut plugin.manifest);
        manifest.actions = serde_json::from_value(action).unwrap();
        for setting in &mut manifest.settings {
            setting.label = Some("t:label".to_owned());
        }
        let texts = json!({
            "name": &long, "label": &long, "color": { "red": &long, "blue": &long }
        });
        plugin.texts = vec![("en".to_owned(), texts.to_string())];
        let manifest = plugin.manifest.clone();
        state.setup.plugins.insert("card".to_owned(), manifest);
        let settings = &mut state.setup.settings.screens[1].settings;
        settings.insert("color".to_owned(), json!("no color"));
        state.problems = vec![Problem {
            topic: Topic::Screen("one".to_owned()),
            cause: Cause::new(Kind::Setting, "in English"),
            since: None,
            kept: None,
        }];
    }
    for (name, page) in all_pages(&world) {
        assert!(!page.contains(&"W".repeat(200)), "{name}");
    }
}

/// What a page gives its scripts.
fn the_data(page: &str) -> Option<Value> {
    let (_, data) = page.split_once("<script type=\"application/json\" id=\"data\">")?;
    let (data, _) = data.split_once("</script>").unwrap();
    Some(serde_json::from_str(data).unwrap())
}

/// One plugin has two problems, two share one, and the panel and a folder have theirs.
fn with_problems() -> World {
    let world = World::new(setup());
    let problem = |topic, kind| Problem {
        topic,
        cause: Cause::new(kind, "in English"),
        since: Some("2026-12-29T06:00:00Z".parse().unwrap()),
        kept: None,
    };
    let rates = Feed::Source {
        screen: "one".to_owned(),
        name: "rates".to_owned(),
    };
    let mut state = world.state.lock().unwrap();
    state.problems = vec![
        problem(Topic::Screen("one".to_owned()), Kind::Mistake),
        problem(Topic::Screen("two".to_owned()), Kind::TookTooLong),
        problem(Topic::Screen("weather".to_owned()), Kind::Setting),
        problem(Topic::Plugin("one".to_owned()), Kind::Refused),
        problem(Topic::PhoneClock, Kind::Plain),
        problem(Topic::Data(rates), Kind::NoAnswer),
    ];
    let source = json!([{ "name": "rates", "url": "https://example.com/", "every": "1h", "format": "json" }]);
    let card = Arc::make_mut(state.setup.plugins.get_mut("card").unwrap());
    card.sources = serde_json::from_value(source).unwrap();
    // Its folder has the name of a plugin in the list.
    state.refused = vec![Refused {
        id: "one".to_owned(),
        cause: Cause::new(Kind::Refused, "in English"),
        name: Some("Copied".to_owned()),
        about: None,
        texts: Vec::new(),
    }];
    drop(state);
    world
}

fn files(folder: &str) -> Vec<PathBuf> {
    let files = fs::read_dir(Path::new(PAGES).join(folder)).unwrap();
    files.map(|file| file.unwrap().path()).collect()
}

/// What the pages link to: address and content.
fn linked() -> Vec<(String, Vec<u8>)> {
    let folder = |name: &str| {
        let files = files(name).into_iter();
        let files = files.filter(|file| file.extension().is_some_and(|end| end != "txt"));
        let address = |file: &Path| {
            let file = file.strip_prefix(PAGES).unwrap();
            format!("/{}", file.to_str().unwrap())
        };
        files
            .map(|file| (address(&file), fs::read(&file).unwrap()))
            .collect::<Vec<_>>()
    };
    let live = fs::read(Path::new(PAGES).join("live.js")).unwrap();
    let mut all = vec![("/live.js".to_owned(), live)];
    all.extend(["css", "js", "fonts", "img"].into_iter().flat_map(folder));
    all
}

/// The values of an attribute.
fn values<'a>(page: &'a str, attribute: &str) -> Vec<&'a str> {
    let begin = format!(" {attribute}=\"");
    let values = page.split(&*begin).skip(1);
    values.map(|rest| rest.split_once('"').unwrap().0).collect()
}

/// A page that has all parts that several pages use.
const MADE_UP: &str = include_str!("data/made-up.html");

fn made_up(visit: &Visit) -> String {
    let screens = &visit.state.setup.settings.screens;
    let day = date(2026, 12, 29);
    let values = context! {
        words => visit.day(day, "day.today"),
        when => screens.iter().map(|its| visit.when(its)).collect::<Vec<_>>(),
        ids => screens.iter().map(|its| its.id.clone()).collect::<Vec<_>>(),
        sheets => visit.sheets(day, Some("one")),
        strip => visit.strip(day, 495),
        fields => visit.fields(screens.get(1)),
        problems => visit.problems(),
        data => visit.data(&[], json!({})),
    };
    visit.fill(MADE_UP, values).unwrap()
}

/// Every page that there is, by its address: as it is asked for, after a search, after "Find my
/// place", with a form that was refused, and what a stranger sees. The last one is made up here.
fn all_pages(world: &World) -> Vec<(String, String)> {
    let mut pages = Vec::new();
    for &address in ADDRESSES {
        let mut ask = |name: String, answer: Answer| {
            let is_html = answer.header(CONTENT_TYPE).starts_with("text/html");
            let is_there = answer.status == StatusCode::OK;
            assert!(is_html && is_there, "{name}: {}", answer.status);
            pages.push((name, answer.text()));
        };
        ask(address.to_owned(), world.get(address));
        if address.ends_with("place") {
            let address = format!("{address}?q=Berlin");
            ask(address.clone(), world.get(&address));
            ask(
                format!("{address} located"),
                world.post(&address, "locate=on"),
            );
        }
    }
    let mut ask = |name: &str, answer: Answer| pages.push((name.to_owned(), answer.text()));
    ask("missing", world.get("/nowhere"));
    ask("stranger", world.ask("GET", "/", "", ""));
    ask("code", world.ask("GET", "/c/48392071", "", ""));
    let saved = world.saved.lock().unwrap().clone();
    let wrong = |field: &str, reason| Refusal::Wrong {
        field: field.to_owned(),
        reason,
    };
    for refusal in [
        Refusal::Changed,
        Refusal::NotSaved(String::new()),
        wrong("from", "no_time"),
        wrong("from.one", "no_time"),
        wrong("days.one", "no_day"),
        wrong("lang", "unknown"),
    ] {
        *world.saved.lock().unwrap() = Err(refusal.clone());
        for form in [
            "change=language&seen=7&lang=ru&units=metric",
            "change=panel&seen=7&rotation=90&fast=on",
            "change=buttons&seen=7&buttons.B=refresh",
            "change=place&seen=7&place=",
            "change=schedule&seen=7&turns=0&by_hand_minutes=10&order=weather&order=one&when.one=chosen\
             &from.one=6:00&to.one=9:00&day.one=mon",
            "change=screen&seen=7&id=one&plugin=card&when=chosen&from=6:00&to=9:00&day=mon",
            "change=screen&seen=7&plugin=card&when=always",
        ] {
            ask(&format!("{refusal:?} {form}"), world.post("/change", form));
        }
    }
    *world.saved.lock().unwrap() = saved;
    world.calls();
    ask_made_up(world, &mut pages);
    ask_calendars(&mut pages);
    ask_others(&mut pages);
    ask_system(&mut pages);
    pages
}

/// Settings on a board that can be switched off, and what stands there while it goes off.
fn ask_system(pages: &mut Vec<(String, String)>) {
    let world = World::new(setup());
    for (form, word) in [
        ("do=off", "off"),
        ("do=restart", "restart"),
        ("do=off", "early"),
        ("do=off", "failed-off"),
        ("do=update&version=9.8.7", "update"),
        ("do=update&version=9.8.7", "back"),
    ] {
        let (wishes, its_word) = with_system(&world);
        let mut ask = |step| {
            let is_update = form.starts_with("do=update");
            let answer = world.get(if is_update {
                "/settings/about"
            } else {
                "/settings"
            });
            assert_eq!(answer.status, StatusCode::OK, "{form} {step}");
            pages.push((format!("{form} {step}"), answer.text()));
        };
        ask("before");
        world.post("/system", form);
        ask("asked");
        fs::write(its_word, word).unwrap();
        fs::remove_dir_all(wishes).unwrap();
        ask(word);
    }
}

/// The pages for plugins by other people.
fn ask_others(pages: &mut Vec<(String, String)>) {
    let world = with_inputs("others");
    let mut ask = |name: &str, answer: Answer| {
        assert!(
            answer.text().contains("</main>"),
            "{name}: {}",
            answer.status
        );
        pages.push((name.to_owned(), answer.text()));
    };
    let check = |offers| {
        *world.offers.lock().unwrap() = offers;
        world
            .post("/install/link", "link=https://github.com/a/b")
            .next()
            .to_owned()
    };
    let place = |sha256| from_link(RATES_PLACE, sha256);
    let offer = |manifest: &str, source| (Ok(Arc::new(plugin(manifest, RATES_TEXTS))), source);
    let more = RATES.to_owned()
        + "\n[[sources]]\nname = \"roof\"\nurl = \"http://192.168.1.20/{{base}}\"\n\
           format = \"json\"\nevery = \"15m\"\n";
    let mut tag = place("1a");
    if let From::Link { place, .. } = &mut tag.from {
        place.follow = Follow::Tag("v1".to_owned());
    }

    *world.installed.lock().unwrap() = Err(NoPlugin::Changed);
    for (name, offered) in [
        ("before", offer(RATES, place("1a"))),
        (
            "before, a device",
            offer(&more, from_file("rates.zip", "1a")),
        ),
        ("before, a tag", offer(RATES, tag.clone())),
    ] {
        let address = check(Ok(vec![offered]));
        ask(name, world.get(&format!("{address}/0")));
        ask(name, world.post(&format!("{address}/0"), "seen=none"));
    }
    let faults = [
        NoPlugin::Mistake {
            text: "plugin.toml, line 1".to_owned(),
            author: Some("https://github.com/a/b".to_owned()),
        },
        NoPlugin::Elsewhere {
            id: "rates".to_owned(),
            name: "Rates".to_owned(),
            whence: RATES_PLACE.to_owned(),
        },
        NoPlugin::NotDrawn(String::new()),
    ];
    for fault in faults {
        let address = check(Err(fault.clone()));
        ask(&format!("{fault:?}"), world.get(&address));
        *world.offer_drawn.lock().unwrap() = Err(fault.clone());
        let address = check(Ok(vec![offer(RATES, place("1a"))]));
        ask(
            &format!("drawn, {fault:?}"),
            world.get(&format!("{address}/0")),
        );
        *world.offer_drawn.lock().unwrap() = Ok(true);
    }
    ask("no file", world.send_file("", ""));

    have(&world, plugin(RATES, RATES_TEXTS), Some(place("1a")));
    let refused = Err(NoPlugin::NoFile);
    let several = vec![
        offer(RATES, place("1a")),
        offer(&more, place("2b")),
        offer(&RATES.replace("\"rates\"", "\"moon\""), place("3c")),
        (refused, place("4d")),
    ];
    let address = check(Ok(several));
    ask("several", world.get(&address));
    ask("an update", world.get(&format!("{address}/1")));
    ask("the way back", world.get("/install"));
    let rest = address.strip_prefix("/install/").unwrap();
    let added = format!("/plugins/add/rates?installed&rest={rest}");
    ask("installed", world.get(&added));
    for (name, source) in [
        ("a link", Some(place("1a"))),
        ("a tag", Some(tag)),
        ("a file", Some(from_file("rates.zip", "1a"))),
        ("by hand", None),
    ] {
        let id = "rates".to_owned();
        world.state.lock().unwrap().sources.insert(id, source);
        ask(name, world.get("/origin/rates?looked"));
        ask(name, world.get("/plugins"));
    }
    *world.installed.lock().unwrap() = Err(NoPlugin::CardFull);
    ask("not deleted", world.post("/origin/rates/delete", ""));

    let id = || "rates".to_owned();
    let entries = || List {
        entries: listed(40),
        ..List::default()
    };
    let version = "1.3.0".parse().unwrap();
    let newer = Newer {
        version: Some(version),
    };
    for news in [
        News {
            is_asking: true,
            ..News::default()
        },
        News {
            is_silent: true,
            ..News::default()
        },
        News {
            list: List {
                is_newer: true,
                ..List::default()
            },
            ..News::default()
        },
        News {
            list: entries(),
            newer: [(id(), newer)].into(),
            ..News::default()
        },
        News {
            older: [(id(), version)].into(),
            gone: [id()].into(),
            ..News::default()
        },
        News {
            list: entries(),
            withdrawn: [(id(), Why::Harmful)].into(),
            ..News::default()
        },
    ] {
        world.state.lock().unwrap().news = Arc::new(news.clone());
        for address in [
            "/plugins?updated=rates",
            "/plugins?uninstalled=Rates",
            "/catalog?page=2",
            "/catalog?q=nothing",
            "/origin/rates?looked",
        ] {
            ask(&format!("{address} {news:?}"), world.get(address));
        }
    }
    world.is_slow.store(true, Ordering::SeqCst);
    ask("reading", world.get(&check(Err(NoPlugin::Full))));
}

/// The pages of calendars, with a new one, a mistake and one that does not open.
fn ask_calendars(pages: &mut Vec<(String, String)>) {
    let world = with_calendars();
    let steps = [
        "google",
        "apple",
        "icloud",
        "outlook",
        "other",
        "sign-in",
        "sign-in?icloud",
        "file",
        "file?replace=Work",
        "holidays",
        "holidays?replace=Work",
    ];
    let steps = steps.map(|its| format!("/plugins/today/calendars/add/{its}"));
    let others = [
        "/plugins/today",
        "/plugins/add/today",
        "/plugins/today/calendars/add",
        "/plugins/today/calendar?name=Family",
        "/plugins/today/calendar?name=Work",
    ];
    for address in others.map(str::to_owned).into_iter().chain(steps) {
        let answer = world.get(&address);
        assert_eq!(answer.status, StatusCode::OK, "{address}");
        pages.push((address, answer.text()));
    }
    let tries = "/calendars/try";
    for (trial, address, form) in [
        (Ok(trial(None)), tries, "link=club.example"),
        (Ok(trial(None)), tries, "link=club.example&replace=Work"),
        (Err(Fault::Status(503)), tries, "link=club.example"),
        (
            Err(Fault::NoAnswer),
            tries,
            "link=club.example&replace=Work",
        ),
        (Err(Fault::NotFound), "/calendars/again", "name=Work"),
        (Ok(trial(None)), "/calendars/again", "name=Family"),
        (
            Ok(trial(None)),
            "/change",
            "change=calendar-name&seen=0&name=Work&to=",
        ),
        (
            Ok(trial(None)),
            "/change",
            "change=calendar-name&seen=0&name=Club&to=Town",
        ),
    ] {
        *world.trial.lock().unwrap() = trial;
        let answer = world.post(address, &format!("from=today&{form}"));
        assert!(!answer.body.is_empty(), "{address} {form}");
        pages.push((format!("{address} {form}"), answer.text()));
    }
    let server = || Link::new("https://cloud.example/choir/").unwrap();
    let found = caldav::Found {
        name: "Choir".to_owned(),
        address: server(),
    };
    let found = caldav::Listed {
        calendars: vec![found],
        is_all: true,
    };
    let stranger = Stranger {
        site: Site::of(server().url()).unwrap(),
        fingerprint: ["AB"; 32].join(":").parse().unwrap(),
    };
    let stranger = Unfound {
        fault: Fault::Stranger,
        stranger: Some(stranger),
    };
    let signed = "address=cloud.example&user=mila&secret.password=x";
    for (found, address, form) in [
        (Err(stranger), "/calendars/sign-in", signed),
        (Err(Fault::Forbidden.into()), "/calendars/sign-in", signed),
        (Ok(found.clone()), "/calendars/sign-in", signed),
        (Ok(found.clone()), "/calendars/holidays", "country=DE"),
        (
            Ok(found.clone()),
            "/calendars/holidays",
            "country=DE&chosen=&school=on&region=",
        ),
    ] {
        *world.server.lock().unwrap() = found;
        let answer = world.post(address, &format!("from=today&{form}"));
        assert!(!answer.body.is_empty(), "{address} {form}");
        pages.push((format!("{address} {form}"), answer.text()));
    }
}

fn ask_made_up(world: &World, pages: &mut Vec<(String, String)>) {
    let mut visit = world.visit("plugins/one");
    pages.push(("made up".to_owned(), made_up(&visit)));
    let place = |found: Vec<Found>| Some(Ok(found));
    visit.path = "settings/place".to_owned();
    visit.query = Form::parse(b"q=Berlin&saved=draws");
    visit.found = place(vec![berlin(), berlin()]);
    pages.push(("made up, found".to_owned(), made_up(&visit)));
    visit.found = None;
    visit.query = Form::default();
    visit.located = place(vec![berlin(), berlin()]);
    pages.push(("made up, located".to_owned(), made_up(&visit)));
}

/// The names of all texts, one for all forms of a plural.
fn keys(prefix: &str, texts: &Value, all: &mut BTreeSet<String>) {
    let Value::Object(texts) = texts else {
        let forms = ["_one", "_two", "_few", "_many", "_other"];
        let form = forms.iter().find_map(|form| prefix.strip_suffix(form));
        all.insert(form.unwrap_or(prefix).to_owned());
        return;
    };
    for (key, text) in texts {
        keys(&format!("{prefix}.{key}"), text, all);
    }
}

/// That the other languages have the same texts is tested in crates/core/tests/languages.rs.
#[test]
fn every_text_of_a_page_is_there() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales");
    let cldr = concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales/cldr");
    let folders = [
        "pages/locales/shared",
        "pages/locales/panel",
        "pages/locales/plugins",
        "pages/locales/inputs",
        "pages/locales/photos",
        "pages/locales/calendars",
        "pages/locales/schedule",
        "pages/locales/settings",
        "pages/locales/others",
        root,
        cldr,
    ];
    let all = |folder: &str| {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(folder)
            .join("en.json");
        let texts = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
        let mut all = BTreeSet::new();
        keys("", &texts, &mut all);
        all
    };
    let mut known = BTreeSet::new();
    for folder in folders {
        let parts = |key: &String| key.split('.').nth(1).unwrap_or_default().to_owned();
        for part in all(folder).iter().map(parts).collect::<BTreeSet<_>>() {
            assert!(known.insert(part.clone()), "{part} is in two folders");
        }
    }
    let all: BTreeSet<_> = folders.into_iter().flat_map(all).collect();
    for file in files("")
        .iter()
        .filter(|file| file.extension().is_some_and(|end| end == "html"))
    {
        let page = fs::read_to_string(file).unwrap().replace('\'', "\"");
        for rest in page.split(" t(\"").chain(page.split("{{t(\"")).skip(1) {
            let (key, after) = rest.split_once('"').unwrap_or_default();
            let is_whole = after.starts_with([')', ',']);
            assert!(
                !is_whole || all.contains(&format!(".{key}")),
                "{}: {key}",
                file.display()
            );
        }
    }
}

#[test]
fn nothing_is_inline() {
    let mut pages = Vec::new();
    for file in files("") {
        let is_page = file.extension().is_some_and(|end| end == "html");
        // The pages for this computer alone have another policy.
        let is_alone = file.ends_with("dev.html") || file.ends_with("virtual.html");
        if is_page && !is_alone {
            pages.push(fs::read_to_string(file).unwrap());
        }
    }
    assert!(pages.len() > 4);
    let world = World::new(setup());
    let missing = world.get("/nowhere");
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert!(
        missing
            .header(CONTENT_SECURITY_POLICY)
            .contains("style-src 'self'")
    );
    pages.push(missing.text());
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    pages.push(world.post("/change", "change=language&lang=ru").text());
    let all = all_pages(&with_problems());
    pages.extend(all.into_iter().map(|(_, page)| page));
    for page in pages {
        the_data(&page.replace("{{ data }}", "{}"));
        for tag in page.split('<').skip(1) {
            let tag = tag.split_once('>').map_or(tag, |(tag, _)| tag);
            let words = tag.replace(" =", "=");
            let mut words = words.split_whitespace().skip(1);
            let is_inline = words.any(|word| {
                let name = word.split_once('=').map(|(name, _)| name);
                name.is_some_and(|name| name == "style" || name.starts_with("on"))
            });
            assert!(!is_inline, "{tag}");
            assert!(!tag.starts_with("style"), "{tag}");
            let is_script = tag.starts_with("script");
            let is_data = tag == "script type=\"application/json\" id=\"data\"";
            assert!(!is_script || is_data || tag.contains("src="), "{tag}");
        }
    }
}

/// The largest sum of linked styles and scripts on one page, in bytes.
const HEAVIEST: usize = 46_080;

#[test]
fn a_page_stays_light() {
    let files: BTreeMap<_, _> = linked().into_iter().collect();
    for (name, page) in all_pages(&with_problems()) {
        if name.starts_with("made up") {
            continue; // it has all of them
        }
        let (without, _) = page.split_once("<noscript>").unwrap();
        let (_, rest) = page.split_once("</noscript>").unwrap();
        let mut links = values(without, "href");
        links.extend(values(rest, "href"));
        links.retain(|link| link.ends_with(".css"));
        links.extend(
            values(&page, "src")
                .into_iter()
                .filter(|src| src.ends_with(".js")),
        );
        assert!(links.len() > 2, "{name}: {links:?}");
        let size = |link: &&str| files.get(*link).unwrap_or_else(|| panic!("{link}")).len();
        let sum: usize = links.iter().map(size).sum();
        assert!(sum <= HEAVIEST, "{name}: {sum} bytes, {links:?}");
    }
}

#[test]
fn a_page_with_changes_asks_before_it_is_left() {
    for (name, page) in all_pages(&with_problems()) {
        if name.starts_with("made up") {
            continue; // it is no page of its own
        }
        let has_line = page.contains("<div class=\"save\">");
        let is_added = page.contains("formaction=\"/preview\"");
        let has_question = page.contains(" id=\"leave\"");
        assert_eq!(has_question, has_line || is_added, "{name}");
        for css in ["ask", "why"] {
            let link = format!("/css/{css}.css");
            assert!(!has_question || page.contains(&link), "{name}: {css}");
        }
    }
}

#[test]
fn nothing_of_the_draft_is_left() {
    let is_text = |address: &str| address.ends_with(".css") || address.ends_with(".js");
    let files = linked().into_iter().filter(|(address, _)| is_text(address));
    let files = files.map(|(address, content)| (address, String::from_utf8(content).unwrap()));
    for (name, text) in files.chain(all_pages(&with_problems())) {
        for left in ["draft", "data-post", "data-play", ".html"] {
            assert!(!text.contains(left), "{left} in {name}");
        }
        let is_foreign = |letter| ('\u{400}'..'\u{500}').contains(&letter);
        assert!(
            !name.ends_with(".js") || !text.contains(is_foreign),
            "{name}"
        );
    }
}

#[test]
fn every_mark_opens() {
    let world = with_problems();
    let mut visit = world.visit("plugins");
    for lang in common::langs() {
        visit.lang = lang.to_owned();
        let page = made_up(&visit);
        let (page, end) = page.split_once("class=\"why\"").unwrap();
        let boxes: Vec<_> = end.split("class=\"why\"").collect();
        // Three plugins of the list, and a folder with the name of one of them.
        assert_eq!(boxes.len(), 4);
        let sections = boxes.iter().map(|its| its.matches("<section>").count());
        assert_eq!(
            sections.collect::<Vec<_>>(),
            [2, 1, 1, 1],
            "One, Two, Weather, the folder"
        );
        // Its words are those of the list of problems.
        let title = |rest: &str| rest.split_once('<').unwrap().0.to_owned();
        let mut listed: Vec<_> = page.split("<h3>").skip(1).map(title).collect();
        assert_eq!(listed.len(), 5, "the folder is not in use");
        listed.retain(|title| {
            boxes
                .iter()
                .any(|its| its.contains(&format!("<h2>{title}</h2>")))
        });
        assert_eq!(listed.len(), 4, "only the clock has no mark");
    }
    for (name, page) in all_pages(&world) {
        let targets: BTreeSet<_> = values(&page, "popovertarget").into_iter().collect();
        let ids = values(&page, "id");
        let popovers: Vec<_> = page
            .split('<')
            .filter(|tag| tag.split('>').next().unwrap().contains(" popover"))
            .filter(|tag| !tag.starts_with("button"))
            .collect();
        assert_eq!(targets.len(), popovers.len(), "{name}");
        for target in targets {
            let count = ids.iter().filter(|id| **id == target).count();
            assert_eq!(count, 1, "{name}: {target}");
        }
    }
}

#[test]
fn marks_in_the_line_of_pages() {
    let world = with_problems();
    let all = world.state.lock().unwrap().problems.clone();
    let [one, two, weather, folder, clock, _] = &all[..] else {
        unreachable!()
    };
    let calendar = |name: &str| Problem {
        topic: Topic::Calendar(name.to_owned()),
        ..one.clone()
    };
    for (problems, en, ru) in [
        (vec![], "", ""),
        (vec![folder], "", ""),
        (vec![&calendar("unused")], "", ""),
        (vec![one], "Plugins, one problem", "Плагины, неполадок: 1"),
        (
            vec![clock],
            "Settings, one problem",
            "Настройки, неполадок: 1",
        ),
        (
            vec![one, two, folder],
            "Plugins, 2 problems",
            "Плагины, неполадок: 2",
        ),
        (
            vec![one, two, weather, one, two],
            "Plugins, 5 problems",
            "Плагины, неполадок: 5",
        ),
    ] {
        world.state.lock().unwrap().problems = problems.into_iter().cloned().collect();
        for (lang, words) in [("en", en), ("ru", ru)] {
            world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
            for address in ADDRESSES.iter().chain(&["/nowhere"]) {
                if address.starts_with("/setup") {
                    continue;
                }
                let page = world.get(address).text();
                let (_, nav) = page.split_once("<nav class=\"nav\"").unwrap();
                let (nav, _) = nav.split_once("</nav>").unwrap();
                let marked = nav
                    .split("<li>")
                    .filter(|its| its.contains("class=\"help\""));
                let marked: String = marked
                    .flat_map(|its| its.split('<'))
                    .filter_map(|its| its.split_once('>'))
                    .map(|(_, text)| text)
                    .filter(|text| *text != "!")
                    .collect();
                assert_eq!(marked, words, "{address}");
            }
        }
    }
}

/// Only the first step of the setup and Settings, Language offer another language.
#[test]
fn the_language_is_chosen_in_two_places() {
    let world = World::new(setup());
    let mut pages: Vec<_> = ADDRESSES
        .iter()
        .chain(&["/nowhere?a=b"])
        .map(|address| (*address, world.get(address).text()))
        .collect();
    for address in ["/", "/plugins", "/c/48392071"] {
        pages.push((address, world.ask("GET", address, "", "").text()));
    }
    for (address, page) in pages {
        assert!(!page.contains("?lang="), "{address}");
        let has_choice = page.contains("name=\"lang\"");
        let is_place = ["/setup/language", "/settings/language"].contains(&address);
        assert_eq!(has_choice, is_place, "{address}");
    }
    // An address cannot change it either.
    world.state.lock().unwrap().setup.settings.lang = None;
    for token in ["", &world.token] {
        let page = world.ask("GET", "/?lang=ru", token, "").text();
        assert!(page.contains("<html lang=\"en\">"), "{page}");
    }
}

/// The picture on the page of the languages, before anything is saved.
#[test]
fn a_sample_has_the_language_units_and_clock_that_are_asked_for() {
    let world = World::new(setup());
    for (query, lang, imperial, twelve_hours) in [
        ("lang=ru&units=imperial&clock=24", "ru", true, false),
        ("lang=ru&units=metric&clock=12", "ru", false, true),
        ("lang=xx&units=metric", "en", false, false),
        ("", "en", false, false),
    ] {
        world.calls();
        world.get(&format!("/samples/weather?{query}"));
        let [Call::Draw { settings, .. }] = &world.calls()[..] else {
            panic!("one picture");
        };
        let settings = settings
            .clone()
            .unwrap_or_else(|| Box::new(setup().settings));
        assert_eq!(
            (
                settings.language(),
                settings.imperial,
                settings.twelve_hours
            ),
            (lang, imperial, twelve_hours),
            "{query}"
        );
    }
}

#[test]
fn the_board_is_found_only_on_a_press() {
    let world = World::new(setup());
    let places = [
        "/setup/place",
        "/settings/place",
        "/plugins/weather/place",
        "/plugins/add/weather/place",
    ];
    for address in places {
        for query in ["", "?locate=on", "?q=Berlin&locate=on"] {
            world.get(&format!("{address}{query}"));
            assert!(
                !world.calls().contains(&Call::Locate("en".to_owned())),
                "{query}"
            );
        }
        world.post(address, "locate=on&id=weather&from=half+six");
        assert_eq!(
            world.calls(),
            [Call::Locate("en".to_owned())],
            "nothing else"
        );
        let stranger = world.ask("POST", address, "", "locate=on");
        assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
        assert_eq!(world.calls(), []);
    }
    for address in [
        "/settings/place",
        "/setup/place",
        "/settings",
        "/plugins/one",
        "/",
    ] {
        let answer = world.post(address, "locate=on&q=Berlin");
        let is_place = address.ends_with("place");
        assert_eq!(world.calls().len(), usize::from(is_place), "{address}");
        let is_allowed = answer.status != StatusCode::METHOD_NOT_ALLOWED;
        assert_eq!(
            is_allowed,
            is_place || address == "/plugins/one",
            "{address}"
        );
    }
}

#[test]
fn a_place_is_a_question() {
    let world = World::new(setup());
    let mut visit = world.visit("setup/place");
    let mut far = berlin();
    far.place.name = "Farther".to_owned();
    far.detail = String::new();
    visit.located = Some(Ok(vec![berlin(), far.clone()]));
    let page = made_up(&visit);
    assert!(
        page.contains("It looks like you are here: Köln &amp; &quot;Berlin&quot;, Germany"),
        "{page}"
    );
    assert!(page.contains(">Yes, this is it</button>") && page.contains("<b>Farther</b>"));
    // Each is a button of a form, and the search for another one stays.
    assert!(values(&page, "name").contains(&"q"));
    let (_, question) = page.split_once("id=\"here\"").unwrap();
    let (question, _) = question.split_once("</form>").unwrap();
    assert_eq!(question.matches("<button").count(), 2);
    assert!(question.contains("name=\"change\" value=\"place\""));

    visit.lang = "ru".to_owned();
    visit.located = Some(Ok(vec![far]));
    let page = made_up(&visit);
    assert!(page.contains("Похоже, вы здесь: Farther</h2>"), "{page}");
    assert!(page.contains("<small>По интернет-адресу, через GeoJS</small>"));
    // Only who is asked for the search. All credits stand under "About".
    let (_, credit) = page.split_once("small quiet credit\">").unwrap();
    let (credit, _) = credit.split_once("</p>").unwrap();
    assert!(credit.starts_with("Поиск: <a ") && credit.matches("<a ").count() == 2);
    assert!(credit.contains(">Open-Meteo</a>") && credit.contains(">GeoNames</a>"));
    assert!(!page.contains("MaxMind"));
    for nothing in [Ok(Vec::new()), Err("no answer".to_owned())] {
        visit.located = Some(nothing);
        let page = made_up(&visit);
        assert!(
            page.contains("Так определить место не получилось."),
            "{page}"
        );
        assert!(!page.contains("Похоже") && values(&page, "name").contains(&"q"));
    }
    visit.located = None;
    let page = made_up(&visit);
    assert!(!page.contains("id=\"here\""));
    let (_, field) = page.split_once("id=\"town\"").unwrap();
    assert_eq!(values(field, "value")[0], "", "nothing was typed");
}

/// Serves the site with a made-up board, to look at it: `cargo test -p inkberry --test site -- --ignored
/// --nocapture look_at_the_pages`. `PORT` names the port, `STATE` what is wrong: `problems`, `refused`,
/// `located`, `calendars`, `system` for a board that can be switched off, `missing` for one without
/// its panel, `slow` for one that never ends a check, `LANGUAGE` the language, and `CLOCK=12` is the
/// clock of 12 hours. `LIST` is a folder that `inkberry catalog make` has made.
#[test]
#[ignore = "serves the pages until it is stopped"]
fn look_at_the_pages() {
    let state = std::env::var("STATE").unwrap_or_default();
    let world = match &*state {
        "problems" => with_problems(),
        "calendars" => with_calendars(),
        _ => World::new(setup()),
    };
    if state == "system" {
        let (wishes, word) = with_system(&world);
        println!("{} and {}", wishes.display(), word.display());
    }
    if state == "slow" {
        world.is_slow.store(true, Ordering::SeqCst);
    }
    if state == "missing" {
        lose_panel(&world, Kind::NotFound);
    }
    if state == "refused" {
        *world.saved.lock().unwrap() = Err(Refusal::Changed);
    }
    if let Ok(lang) = std::env::var("LANGUAGE") {
        world.state.lock().unwrap().setup.settings.lang = Some(lang);
    }
    if let Ok(list) = std::env::var("LIST") {
        let list = fs::read(Path::new(&list).join("plugins.json")).unwrap();
        let program: Version = env!("CARGO_PKG_VERSION").parse().unwrap();
        let list = catalog::read(
            &list,
            program,
            world.state.lock().unwrap().setup.settings.language(),
        )
        .unwrap();
        Arc::make_mut(&mut world.state.lock().unwrap().news).list = list;
    }
    let is_twelve = std::env::var("CLOCK").is_ok_and(|clock| clock == "12");
    world.state.lock().unwrap().setup.settings.twelve_hours = is_twelve;
    let places = [
        ("Berlin", "State of Berlin, Germany"),
        ("Potsdam", "Brandenburg, Germany"),
    ];
    let places = places.map(|(name, detail)| {
        let mut found = berlin();
        found.place.name = name.to_owned();
        found.detail = detail.to_owned();
        found
    });
    *world.places.lock().unwrap() = Ok(places.to_vec());
    *world.located.lock().unwrap() = Ok(places.to_vec());
    let weather = "../../tests/pictures/weather-berlin-calendar-800x480-color-en-days.png";
    let weather = Path::new(env!("CARGO_MANIFEST_DIR")).join(weather);
    *world.drawn.lock().unwrap() = fs::read(weather).unwrap();
    let port = std::env::var("PORT").unwrap_or_else(|_| "0".to_owned());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    let address = listener.local_addr().unwrap();
    *world.trial.lock().unwrap() = Ok(trial(Some("Club")));
    let found = ["Family", "Choir", "School"].map(|name| caldav::Found {
        name: name.to_owned(),
        address: Link::new(&format!("https://cloud.example/{name}/")).unwrap(),
    });
    *world.server.lock().unwrap() = Ok(caldav::Listed {
        calendars: found.to_vec(),
        is_all: true,
    });
    println!("http://{address}/ with the cookie inkberry={}", world.token);
    serve(listener, world.router.clone(), Limits::default()).unwrap();
}

#[test]
fn a_get_changes_nothing() {
    let world = World::new(setup());
    let tomorrow = "2026-12-30T07:15:00Z".parse().unwrap();
    world.now.lock().unwrap().wall = Some(tomorrow);
    world.get("/");
    assert_eq!(world.calls(), [Call::Phones(vec!["iPhone".to_owned()])]);
    let files = linked().into_iter().map(|(address, _)| address);
    let files: Vec<_> = files.collect();
    let others = [
        "/schedule?rest=one",
        "/plugins/one?change=now&out=one",
        "/plugins/again",
        "/samples/card",
        "/settings/place?q=Berlin&locate=on",
        "/setup/place?q=Berlin&locate=on",
        "/problems/again",
        "/change?change=language&lang=ru",
        "/preview?change=language&lang=ru",
        "/tiles/one",
        "/enter?screen=one&line=1",
        "/photos/one",
        "/photos/one/1767000000.png?delete&fit=fill",
        "/clock?now=1",
        "/calendars/try?from=calendar&link=club.example",
        "/calendars/again?from=calendar&name=Work",
        "/phones/remove?phone=1",
        "/phones/remove-others",
        "/system?do=off",
        "/status",
        "/picture",
        "/input",
        "/c/48392071",
        "/sign-in",
        "/code",
        "/api/status",
        "/api/picture",
        "/api/connect",
        "/api/access",
        "/api/other",
    ];
    let all = others.iter().chain(ADDRESSES).copied();
    for address in all.chain(files.iter().map(|file| &**file)) {
        let form = "change=language&lang=ru&phone=1&now=1&locate=on";
        let cookies = format!("inkberry={}", world.token);
        for method in ["GET", "HEAD"] {
            world.ask(method, address, &cookies, form);
            for call in world.calls() {
                let is_harmless = matches!(
                    call,
                    Call::Draw { .. } | Call::Find(..) | Call::Newest | Call::Look(Look::Daily)
                );
                assert!(is_harmless, "{method} {address}: {call:?}");
            }
        }
    }
    assert_eq!(world.auth.lock().unwrap().phones().len(), 1);
}

#[test]
fn the_cookie_comes_first() {
    let world = World::new(setup());
    let own = format!("inkberry={}", world.token);
    let others = [
        "",
        "inkberry=",
        "inkberry=0123",
        "other=1; inkberry=x",
        &world.token,
    ];
    for cookies in others {
        for (method, address) in [
            ("GET", "/"),
            ("GET", "/settings/place?q=Berlin"),
            ("GET", "/status"),
            ("GET", "/picture"),
            ("GET", "/tiles/one"),
            ("GET", "/samples/card"),
            ("POST", "/plugins/again"),
            ("POST", "/problems/again"),
            ("GET", "/settings/about"),
            ("POST", "/plugins/one/place"),
            ("POST", "/calendars/try"),
            ("POST", "/calendars/add"),
            ("POST", "/calendars/new-link"),
            ("POST", "/calendars/sign-in"),
            ("POST", "/calendars/trust"),
            ("POST", "/calendars/choose"),
            ("POST", "/calendars/holidays"),
            ("POST", "/calendars/file/calendar"),
            ("POST", "/calendars/again"),
            ("GET", "/preview?change=language&lang=ru"),
            ("POST", "/input"),
            ("POST", "/change"),
            ("POST", "/preview"),
            ("POST", "/enter"),
            ("POST", "/photos/one"),
            ("GET", "/photos/one/1767000000.png"),
            ("POST", "/photos/one/1767000000.png"),
            ("POST", "/clock"),
            ("POST", "/phones/remove"),
            ("POST", "/phones/remove-others"),
            ("POST", "/system"),
            ("DELETE", "/change"),
            ("GET", "/api/status"),
            ("GET", "/api/picture"),
            ("GET", "/api/other"),
            ("POST", "/api/other"),
        ] {
            let answer = world.ask(method, address, cookies, "change=language&lang=ru");
            assert_eq!(
                answer.status,
                StatusCode::UNAUTHORIZED,
                "{method} {address}"
            );
            assert!(!answer.text().contains("Weather"));
        }
    }
    assert_eq!(world.calls(), []);
    let among_others = world.ask("GET", "/status", &format!("a=b; {own}; c=d"), "");
    assert_eq!(among_others.status, StatusCode::OK);

    // The answer comes before the body.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let router = world.router.clone();
    thread::spawn(move || serve(listener, router, Limits::default()));
    let ask = |cookies: &str| {
        let mut stream = TcpStream::connect(address).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let head = format!(
            "POST /change HTTP/1.1\r\nHost: {address}\r\nOrigin: http://{address}\r\n\
             Cookie: {cookies}\r\nContent-Length: 60000\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).unwrap();
        let mut start = [0; 12];
        stream.read_exact(&mut start).map(|()| start)
    };
    assert_eq!(ask("").unwrap(), *b"HTTP/1.1 401");
    assert!(ask(&own).is_err(), "it waits for the body");
}

#[test]
fn a_preview_shows_the_change() {
    let world = World::new(setup());
    let mut soft = picture();
    inkberry::web::live::soften(&mut soft, setup().panel.palette);
    let settings = setup().settings;
    let with = |change: &dyn Fn(&mut Settings)| {
        let mut settings = settings.clone();
        change(&mut settings);
        settings
    };
    let expect = |form: &str, expected: Settings, screen: &str| {
        let by_address = world.get(&format!("/preview?{form}"));
        let answer = world.post("/preview", form);
        assert_eq!(
            (answer.status, &answer.body),
            (StatusCode::OK, &soft),
            "{form}"
        );
        assert_eq!(answer.header(CONTENT_TYPE), "image/png");
        assert_eq!(answer.header(CACHE_CONTROL), "no-store");
        assert_eq!(by_address.body, soft);
        let draw = Call::Draw {
            settings: Some(Box::new(expected)),
            of: Subject::Screen(screen.to_owned()),
        };
        assert_eq!(world.calls(), [draw.clone(), draw], "{form}");
    };
    let russian = with(&|settings| settings.lang = Some("ru".to_owned()));
    let lang = "change=language&lang=ru&seen=7";
    expect(lang, russian.clone(), "weather"); // the first one
    world.live.lock().unwrap().status.screen = Some("two".to_owned());
    expect(lang, russian.clone(), "two");
    expect(&format!("{lang}&show=three"), russian, "three");
    let one = with(&|settings| {
        settings.screens[1].settings = map(json!({ "text": "Hi", "color": "red" }));
    });
    let form = "change=screen&plugin=card&when=always&settings.text=Hi&settings.color=red";
    expect(&format!("{form}&id=one"), one, "one");
    let new = with(&|settings| {
        let mut screen = settings.screens[1].clone();
        screen.id = "card".to_owned();
        screen.settings = map(json!({ "text": "Hi", "color": "red" }));
        settings.screens.push(screen);
    });
    expect(form, new, "card");
    // With hours it does not stand at the end.
    let form = "change=screen&plugin=card&when=chosen&day=mon&from=06:00&to=09:00";
    world.post("/preview", form);
    let [Call::Draw { of, .. }] = &world.calls()[..] else {
        panic!("no picture")
    };
    assert_eq!(*of, Subject::Screen("card".to_owned()));

    let answer = world.post("/preview", "change=language&lang=none");
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(world.calls(), []);

    let tile = world.get("/tiles/one");
    assert_eq!((tile.status, tile.body), (StatusCode::OK, soft));
    let draw = Call::Draw {
        settings: None,
        of: Subject::Screen("one".to_owned()),
    };
    assert_eq!(world.calls(), [draw]);
    assert_eq!(world.get("/tiles/gone").status, StatusCode::NOT_FOUND);
    assert_eq!(world.get("/samples/card").status, StatusCode::OK);
    let draw = Call::Draw {
        settings: None,
        of: Subject::Sample("card".to_owned()),
    };
    assert_eq!(world.calls(), [draw]);
    assert_eq!(world.get("/samples/one").status, StatusCode::NOT_FOUND);
}

#[test]
fn nothing_to_show_is_a_blank_sheet() {
    let world = World::new(setup());
    world.drawn.lock().unwrap().clear();
    let blank = world.live.lock().unwrap().picture.clone();
    for address in ["/tiles/one", "/preview?change=start&show=one"] {
        let answer = world.get(address);
        assert_eq!(answer.status, StatusCode::OK, "{address}");
        assert_eq!(answer.header(CONTENT_TYPE), "image/png");
        assert_eq!(answer.body.len(), world.get("/picture").body.len());
        assert_ne!(answer.body, blank, "in the inks of the panel");
    }
    // A script keeps the picture that the page has.
    let form = world.post("/preview", "change=start&show=one");
    assert_eq!(form.status, StatusCode::NO_CONTENT);
}

#[test]
fn phones_are_signed_out() {
    let world = World::new(setup());
    let add = |browser: &str| {
        let mut auth = world.auth.lock().unwrap();
        let code = auth.code(Duration::ZERO, true, false);
        let from = [192, 0, 2, 21].into();
        auth.sign_in(&code, from, browser, None, Duration::ZERO, None)
            .unwrap()
    };
    let (android, _) = (add("Android"), add("Firefox"));
    let answer = world.post("/phones/remove", "phone=3");
    assert_eq!(answer.header(LOCATION), "/settings/phones");
    let phones = |names: &[&str]| Call::Phones(names.iter().map(|&name| name.to_owned()).collect());
    assert_eq!(world.calls(), [phones(&["iPhone", "Android"])]);
    assert_eq!(
        world.post("/phones/remove", "").status,
        StatusCode::BAD_REQUEST
    );

    world.post("/phones/remove-others", "");
    assert_eq!(world.calls(), [phones(&["iPhone"])]);
    let cookies = format!("inkberry={android}");
    let answer = world.ask("GET", "/status", &cookies, "");
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);

    let answer = world.post("/phones/remove", "phone=1");
    assert_eq!(answer.header(LOCATION), "/");
    let gone = "inkberry=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0";
    assert_eq!(answer.header(SET_COOKIE), gone);
    assert_eq!(world.get("/status").status, StatusCode::UNAUTHORIZED);
}

#[test]
fn the_board_is_asked_to_go_off() {
    let world = World::new(setup());
    for form in ["do=off", "do=restart"] {
        let answer = world.post("/system", form);
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "it cannot");
    }
    for (form, name) in [("do=off", "off"), ("do=restart", "restart")] {
        let (wishes, _) = with_system(&world);
        let there = || fs::read_dir(&wishes).unwrap().count();
        for wrong in ["", "do=", "do=updates", "do=../off", "off"] {
            let answer = world.post("/system", wrong);
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{wrong}");
        }
        for (method, cookies) in [("POST", ""), ("GET", &*format!("inkberry={}", world.token))] {
            let answer = world.ask(method, "/system?do=off", cookies, form);
            assert!(answer.status.is_client_error(), "{method}");
        }
        assert_eq!(there(), 0);
        assert_eq!(world.post("/system", form).next(), "/settings");
        assert_eq!(fs::read(wishes.join(name)).unwrap(), b"");
        for other in ["do=off", "do=restart"] {
            assert_eq!(world.post("/system", other).next(), "/settings");
            assert_eq!(there(), 1, "it is under way already");
        }
    }

    let mut world = World::new(setup());
    let (wishes, _) = with_system(&world);
    world.origin = "http://example.com".to_owned();
    assert_eq!(
        world.post("/system", "do=off").status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(fs::read_dir(&wishes).unwrap().count(), 0);
}

#[test]
fn only_a_newer_version_is_asked_for() {
    let world = World::new(setup());
    let (wishes, _) = with_system(&world);
    let there = || fs::read_dir(&wishes).unwrap().count();
    let own = concat!("do=update&version=", env!("CARGO_PKG_VERSION"));
    for old in [
        own,
        "do=update&version=0.0.1",
        "do=update&version=x",
        "do=update",
    ] {
        assert_eq!(world.post("/system", old).next(), "/settings/about");
        assert_eq!(there(), 0, "{old}");
    }
    // The panel comes first.
    let newer = "do=update&version=9.8.7";
    lose_panel(&world, Kind::Taken);
    assert_eq!(world.post("/system", newer).next(), "/settings/about");
    assert_eq!(there(), 0);
    world.state.lock().unwrap().problems.clear();
    assert_eq!(world.post("/system", newer).next(), "/settings/about");
    assert_eq!(fs::read(wishes.join("update")).unwrap(), b"");
}

/// Also if no phone looks any more, and whatever the wall clock does.
#[tokio::test(start_paused = true)]
async fn a_wish_that_nobody_takes_goes() {
    let world = World::new(setup());
    let (wishes, _) = with_system(&world);
    world.send("POST", "/system", "do=off").await;
    world.now.lock().unwrap().wall = Some("2027-02-01T07:15:00Z".parse().unwrap());
    tokio::time::sleep(Duration::from_secs(14)).await;
    assert!(wishes.join("off").exists());
    world.now.lock().unwrap().steady = Duration::from_secs(15);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!wishes.join("off").exists());
}

#[test]
fn a_phone_gives_its_time_and_presses() {
    let world = World::new(setup());
    assert_eq!(
        world.post("/clock", "now=1798528500123").status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        world.post("/clock", "now=soon").status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        world.post("/clock", "now=99999999999999999").status,
        StatusCode::BAD_REQUEST
    );
    world.post("/input", r#"{ "button": { "place": 1, "down": true } }"#);
    world.post("/input", r#"{ "command": "home" }"#);
    let calls = [
        Call::Clock("2026-12-29T07:15:00.123Z".parse().unwrap()),
        Call::Send(Event::Button {
            place: 1,
            down: true,
        }),
        Call::Send(Event::Command(Command::Home)),
    ];
    assert_eq!(world.calls(), calls);

    // A button of a page wants a page.
    for (now, calls) in [("1798528500123", &calls[..1]), ("", &[])] {
        let answer = world.post("/clock?page", &format!("now={now}"));
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        assert_eq!(answer.header(LOCATION), "/settings/problems");
        assert_eq!(world.calls(), calls);
    }

    assert!(!world.get("/nowhere").text().contains("data-clock"));
    world.state.lock().unwrap().clock = false;
    assert!(world.get("/nowhere").text().contains("<body data-clock>"));
}

#[test]
fn a_place_is_looked_for_in_the_language_of_the_page() {
    let mut world = World::new(setup());
    world.accepts = "ru".to_owned();
    for (chosen, lang) in [(None, "en"), (Some("ru"), "ru")] {
        world.state.lock().unwrap().setup.settings.lang = chosen.map(str::to_owned);
        let page = world.get("/settings/place?q=+K%C3%B6ln+").text();
        assert!(page.contains(&format!("<html lang=\"{lang}\">")), "{page}");
        assert_eq!(
            world.calls(),
            [Call::Find("Köln".to_owned(), lang.to_owned())]
        );
    }
    for address in [
        "/settings/place",
        "/settings/place?q=+",
        "/settings?q=Berlin",
    ] {
        world.get(address);
        assert_eq!(world.calls(), []);
    }
}

#[test]
fn the_files_can_be_kept() {
    let world = World::new(setup());
    let files: BTreeMap<_, _> = linked().into_iter().collect();
    let mut kinds = BTreeSet::new();
    for (address, content) in &files {
        let kind = match address.rsplit_once('.').unwrap().1 {
            "css" => "text/css",
            "js" => "text/javascript",
            "woff2" => "font/woff2",
            "webp" => "image/webp",
            "svg" => "image/svg+xml",
            end => panic!("a file of the kind {end}"),
        };
        kinds.insert(kind);
        let answer = world.ask("GET", address, "", "");
        assert_eq!(answer.status, StatusCode::OK, "{address}");
        assert_eq!(answer.header(CONTENT_TYPE), kind);
        assert_eq!(answer.header(CACHE_CONTROL), "max-age=600");
        assert_eq!(answer.body, *content, "{address}");
    }
    assert_eq!(kinds.len(), 5);
    // Nothing that a style names is missing. They all lie beside each other.
    let mut named = 0;
    for (address, style) in files
        .iter()
        .filter(|(address, _)| address.ends_with(".css"))
    {
        let style = str::from_utf8(style).unwrap();
        for rest in style.split("url(").skip(1) {
            let link = rest.split_once(')').unwrap().0.trim_matches(['"', '\'']);
            let file = link.replacen("..", "", 1);
            assert!(files.contains_key(&file), "{link} in {address}");
            named += 1;
        }
    }
    assert!(named > 4);
    assert_eq!(world.get("/status").header(CACHE_CONTROL), "no-store");
    world.live.lock().unwrap().page = Some(Page::Home);
    assert_eq!(world.get("/picture").status, StatusCode::OK);
}

/// What people read on a page, and what its scripts say to them.
fn read_or_said(page: &str) -> String {
    fn texts(value: &Value, all: &mut String) {
        match value {
            Value::String(text) => *all += &format!("{text}\n"),
            Value::Array(values) => values.iter().for_each(|its| texts(its, all)),
            // The page itself chooses between this one and `out_phone`; no script reads them.
            Value::Object(values) => values
                .iter()
                .filter(|(key, _)| *key != "out_note")
                .for_each(|(_, its)| texts(its, all)),
            _ => {}
        }
    }
    let mut all = words(page);
    if let Some(data) = the_data(page) {
        texts(&data, &mut all);
    }
    all
}

#[test]
fn a_panel_without_buttons_reads_of_none() {
    let read = |world: &World, address: &str| read_or_said(&page(&world.get(address)));
    let text = read(&World::new(setup()), "/setup/ready");
    assert!(text.contains("Button A on the frame shows them"), "{text}");
    assert!(!text.contains("On the page “Panel”"), "{text}");

    let mut setup = setup();
    setup.panel.buttons.clear();
    setup.settings.screens[1].out = true;
    let world = World::new(setup);
    let mut state = world.state.lock().unwrap();
    state.problems = vec![Problem {
        topic: Topic::Clock,
        cause: Cause::new(Kind::Plain, "in English"),
        since: None,
        kept: None,
    }];
    drop(state);
    for (shown, address) in [
        (Page::Home, "/"),
        (Page::Screen("weather".to_owned()), "/"),
        (Page::Home, "/setup/ready"),
        (Page::Home, "/schedule"),
        (Page::Home, "/plugins"),
        (Page::Home, "/plugins/weather"),
        (Page::Home, "/settings/problems"),
    ] {
        world.live.lock().unwrap().page = Some(shown);
        let text = read(&world, address);
        let mut lines = text.lines();
        let line = lines.find(|line| line.to_lowercase().contains("button"));
        assert_eq!(line, None, "{address}");
    }

    // The page has the name that stands in the line of pages.
    for lang in common::langs() {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        let visit = world.visit("setup/ready");
        let text = |key| visit.fill(&format!("{{{{ t('{key}') }}}}"), context! {});
        let [name, how] = ["pages.panel", "setup.others_how_plain"].map(|key| text(key).unwrap());
        assert!(how.contains(&name), "{lang}: {how}");
        assert!(read(&world, "/setup/ready").contains(&how), "{lang}");
    }
}

#[test]
fn without_the_panel_nothing_changes_on_it() {
    let world = with_inputs("no-panel");
    for draws in [Some(true), None] {
        *world.saved.lock().unwrap() = Ok(Saved {
            screen: None,
            draws,
        });
        let save = |settings: &str| {
            let form =
                format!("change=screen&seen=7&id=note&plugin=note{settings}&input.text=Hello");
            let answer = world.post("/change", &fresh(&world, &form));
            answer.header(LOCATION).to_owned()
        };
        world.state.lock().unwrap().problems.clear();
        assert_eq!(save("&settings.at_once=on"), "/plugins/note?saved=draws");
        lose_panel(&world, Kind::NotFound);
        assert_eq!(save("&settings.at_once=on"), "/plugins/note?saved=still");
        assert_eq!(save(""), "/plugins/note?saved=still");
    }
}
