//! The pages of the settings and the problems.

#[path = "common/site.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::fetch::places::Found;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry::release::Version;
use inkberry::web::pages::form::{Form, place, read};
use inkberry::web::pages::words::problem as in_words;
use inkberry_core::app::{Feed, Setup};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::data::Place;
use inkberry_core::settings::{Margins, Role, Turn};

use common::{Call, World, lose_panel, setup, with_system};

/// The rows of Settings without a problem, in their order.
const ROWS: [&str; 7] = [
    "phones", "buttons", "place", "language", "panel", "problems", "about",
];

fn world() -> World {
    World::new(setup())
}

fn plain(html: &str) -> String {
    let signs = [
        ("&#x2f;", "/"),
        ("&#x27;", "'"),
        ("&quot;", "\""),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    signs.iter().fold(html.to_owned(), |html, (sign, letter)| {
        html.replace(sign, letter)
    })
}

fn page(world: &World, name: &str) -> String {
    let address = format!("/settings/{name}");
    let answer = world.get(address.trim_end_matches('/'));
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    answer.text().replace("&#x2f;", "/")
}

/// The part of a page between two marks.
fn part<'a>(page: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = page
        .split_once(start)
        .unwrap_or_else(|| panic!("no {start} in {page}"));
    rest.split_once(end).unwrap().0
}

/// What stands between `<main>` and its end: the pages have more of their own.
fn main(page: &str) -> &str {
    part(page, "<main>", "</main>")
}

/// The words without their tags.
fn words(html: &str) -> String {
    let parts = html.split('<').map(|part| match part.split_once('>') {
        Some((_, text)) => text,
        None => part,
    });
    let text = parts.collect::<Vec<_>>().join(" ");
    plain(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn values<'a>(html: &'a str, attribute: &str) -> Vec<&'a str> {
    let begin = format!(" {attribute}=\"");
    let values = html.split(&*begin).skip(1);
    values.map(|rest| rest.split_once('"').unwrap().0).collect()
}

/// A row of Settings: its picture and its words.
fn row(page: &str, name: &str) -> (String, String) {
    let row = part(page, &format!("href=\"/settings/{name}\">"), "</a>");
    let (picture, say) = row.split_once("<span class=\"say\">").unwrap();
    assert!(picture.contains("aria-hidden=\"true\""), "{picture}");
    (picture.to_owned(), words(say))
}

/// The form `edit` as a browser sends it without a press on anything else.
fn sent(page: &str) -> String {
    let form = part(page, "<form id=\"edit\"", "</form>");
    let mut fields = Vec::new();
    let mut select = "";
    for tag in form.split('<').skip(1) {
        let tag = tag.split_once('>').unwrap().0;
        let value = |name| values(tag, name).first().copied().unwrap_or_default();
        let has = |word| tag.split_whitespace().any(|its| its == word);
        let is_choice = ["radio", "checkbox"].contains(&value("type"));
        if tag.starts_with("input") && (!is_choice || has("checked")) {
            fields.push((value("name"), value("value")));
        } else if tag.starts_with("select") {
            select = value("name");
        } else if tag.starts_with("option") && has("selected") {
            fields.push((select, value("value")));
        }
    }
    let mut form = form_urlencoded::Serializer::new(String::new());
    for (name, value) in fields {
        form.append_pair(name, &plain(value));
    }
    form.finish()
}

/// What the form of a page would change if it was sent as it is.
fn change(world: &World, page: &str) -> Change {
    let state = world.state.lock().unwrap();
    let edit = read(&Form::parse(sent(page).as_bytes()), &state, None).unwrap();
    assert_eq!(
        edit.seen,
        edit.change.seen(&state.setup.settings),
        "it is based on what the page showed"
    );
    edit.change
}

fn with(edit: impl FnOnce(&mut Setup)) -> World {
    let mut setup = setup();
    edit(&mut setup);
    World::new(setup)
}

fn hamburg() -> Place {
    Place {
        name: "Hamburg".to_owned(),
        latitude: 53.55,
        longitude: 9.99,
        time_zone: "Europe/Berlin".to_owned(),
    }
}

fn problem(topic: Topic, kind: Kind) -> Problem {
    Problem {
        topic,
        cause: Cause::new(kind, "line 4: <b>expected</b> a number"),
        since: Some("2026-12-29T06:00:00Z".parse().unwrap()),
        kept: None,
    }
}

fn screen(id: &str) -> Topic {
    Topic::Screen(id.to_owned())
}

/// It was here on this day for the first and the last time.
fn add_phone(world: &World, browser: &str, day: Option<&str>) {
    let mut auth = world.auth.lock().unwrap();
    let code = auth.code(Duration::ZERO, true, false);
    let from = [192, 0, 2, 21].into();
    let day = day.map(|day| day.parse().unwrap());
    auth.sign_in(&code, from, browser, None, Duration::ZERO, day)
        .unwrap();
}

/// Everything that can be wrong with the panel itself.
const OF_PANEL: [Topic; 7] = [
    Topic::Panel,
    Topic::Clock,
    Topic::PhoneClock,
    Topic::Network,
    Topic::Saving,
    Topic::Settings,
    Topic::States,
];

#[test]
fn settings_are_about_the_device() {
    let mut world = world();
    let list = page(&world, "");
    let rows = values(part(&list, "<ul class=\"glance", "</ul>"), "href");
    assert_eq!(rows, ROWS.map(|name| format!("/settings/{name}")));
    let text = words(main(&list)).to_lowercase();
    for other in ["look", "calendar", "tear-off"] {
        assert!(!text.contains(other), "{other} belongs to a plugin: {text}");
    }
    assert!(main(&list).contains("<a href=\"/plugins\">"));

    // Each row says what is set, and its picture shows it.
    world.live.lock().unwrap().status.buttons = ["Next", "Hours", "", "Agenda"]
        .iter()
        .zip(["A", "B", "C", "D"])
        .map(|(word, name)| (name.to_owned(), (*word).to_owned()))
        .collect();
    let list = page(&world, "");
    for (name, says, shows) in [
        ("phones", "1 is signed in", "<svg"),
        (
            "buttons",
            "A Next, B Hours, C not used, D Agenda",
            ">Agenda<",
        ),
        ("place", "Berlin", "<time>08:15</time>"),
        (
            "language",
            "English, °C and km/h Change",
            "/samples/weather",
        ),
        ("panel", "Buttons below", "data-turn=\"0\""),
        ("problems", "None", "Everything works"),
        (
            "about",
            concat!("Inkberry ", env!("CARGO_PKG_VERSION")),
            env!("CARGO_PKG_VERSION"),
        ),
    ] {
        let (picture, text) = row(&list, name);
        assert!(text.contains(says), "{name}: {text}");
        assert!(picture.contains(shows), "{name}: {picture}");
    }
    {
        let mut state = world.state.lock().unwrap();
        let settings = &mut state.setup.settings;
        settings.lang = Some("ru".to_owned());
        settings.imperial = true;
        settings.twelve_hours = true;
        settings.rotation = Turn::Right;
        settings.place = Some(Place {
            time_zone: "America/New_York".to_owned(),
            ..hamburg()
        });
    }
    let list = page(&world, "");
    for (name, says, shows) in [
        ("place", "Hamburg", "<time>2:15\u{202f}AM</time>"),
        ("place", "Hamburg", "view night"),
        (
            "language",
            "Русский, °F и мили в час, 12-часовой формат",
            "/samples/weather",
        ),
        ("panel", "Кнопки слева", "data-turn=\"90\""),
    ] {
        let (picture, text) = row(&list, name);
        assert!(text.contains(says), "{name}: {text}");
        assert!(picture.contains(shows), "{name}: {picture}");
    }

    // What the browser speaks changes nothing.
    world.state.lock().unwrap().setup.settings.lang = None;
    world.accepts = "ru".to_owned();
    let (_, text) = row(&page(&world, ""), "language");
    assert!(text.contains("English, °F"), "{text}");

    // Nobody has chosen a place, and the clock is not set.
    world.state.lock().unwrap().setup.settings.place = None;
    world.now.lock().unwrap().wall = None;
    let (picture, text) = row(&page(&world, ""), "place");
    assert!(
        text.contains("None") && !picture.contains("<time>"),
        "{text}"
    );
}

#[test]
fn the_board_can_be_switched_off() {
    let world = world();
    let list = page(&world, "");
    assert!(!list.contains("/system") && !words(main(&list)).contains("The board"));

    with_system(&world);
    for lang in common::langs() {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        let list = page(&world, "");
        for wish in ["restart", "off"] {
            let id = format!("ask-{wish}");
            assert_eq!(list.matches(&format!(" popovertarget=\"{id}\"")).count(), 2);
            let question = part(&list, &format!("id=\"{id}\""), "</form>");
            assert!(question.contains("action=\"/system\""), "{question}");
            let button = format!("<button class=\"do off\" name=\"do\" value=\"{wish}\">");
            assert!(question.contains(&button), "{question}");
        }
    }
    world.state.lock().unwrap().setup.settings.lang = None;
    let list = page(&world, "");
    let text = words(main(&list));
    for says in [
        "The board Restart the board Switch the board off",
        "Restart the board? The panel finishes its picture first.",
        "Switch the board off? The picture stays on the panel",
        "pull out its plug and put it in again.",
    ] {
        assert!(text.contains(says), "{says}: {text}");
    }
}

#[test]
fn a_board_that_goes_off_says_so() {
    let world = world();
    let both = || ["", "about"].map(|name| page(&world, name));
    for (wish, title, says) in [
        (
            "restart",
            "The board is restarting",
            "This page comes back by itself.",
        ),
        (
            "off",
            "The board is switching off",
            "Then you can pull out the plug.",
        ),
    ] {
        let (wishes, word) = with_system(&world);
        world.post("/system", &format!("do={wish}"));
        // Until the script has the wish, it can still say no.
        for page in both() {
            assert!(page.contains(&format!("<h1>{title}</h1>")), "{page}");
            assert!(page.contains("data-again"), "{page}");
            assert!(page.contains("content=\"2;url=/settings\""), "{page}");
        }
        fs::write(&word, wish).unwrap();
        fs::remove_file(wishes.join(wish)).unwrap();
        for page in both() {
            let text = words(main(&page));
            assert!(text.contains(title) && text.contains(says), "{text}");
            // The last page before the end has to stay.
            assert_eq!(page.contains("data-again"), wish == "restart", "{page}");
            assert_eq!(page.contains("http-equiv"), wish == "restart", "{page}");
        }
        assert!(words(&page(&world, "language")).contains("Language and units"));
    }
}

/// That is just when somebody needs it.
#[test]
fn a_board_without_its_panel_can_be_switched_off() {
    let world = world();
    lose_panel(&world, Kind::NotFound);
    for (wish, title) in [
        ("restart", "The board is restarting"),
        ("off", "The board is switching off"),
    ] {
        let (wishes, _) = with_system(&world);
        let list = page(&world, "");
        assert!(list.contains(&format!("popovertarget=\"ask-{wish}\"")));
        let answer = world.post("/system", &format!("do={wish}"));
        assert_eq!(answer.header(LOCATION), "/settings");
        assert!(wishes.join(wish).exists());
        assert!(page(&world, "").contains(&format!("<h1>{title}</h1>")));
    }
}

#[test]
fn a_missing_panel_is_a_problem_without_a_button() {
    let world = world();
    lose_panel(&world, Kind::Taken);
    let html = page(&world, "problems");
    let text = words(main(&html));
    for says in [
        "The panel cannot be reached",
        "Another program uses the panel",
        "What the program reports pin 8 is in use",
    ] {
        assert!(text.contains(says), "{says}: {text}");
    }
    assert!(!text.contains("author") && !main(&html).contains("<form"));
}

#[test]
fn a_board_that_stays_on_says_why() {
    let world = world();
    for (wish, word, says) in [
        (
            "off",
            "failed-off",
            "or type this at a computer: sudo poweroff",
        ),
        (
            "restart",
            "failed-restart",
            "or type this at a computer: sudo reboot",
        ),
        (
            "off",
            "early",
            "You can switch it off or restart it five minutes after its start.",
        ),
    ] {
        let (wishes, its_word) = with_system(&world);
        world.post("/system", &format!("do={wish}"));
        fs::write(&its_word, word).unwrap();
        fs::remove_file(wishes.join(wish)).unwrap();
        let list = page(&world, "");
        let text = words(main(&list));
        assert!(text.contains(says), "{word}: {text}");
        let reason = part(&list, "role=\"alert\" tabindex=\"-1\"", ">");
        assert!(reason.contains("autofocus"), "it stands far down");
        assert!(
            list.contains("popovertarget=\"ask-off\""),
            "one can try again"
        );
        let about = words(main(&page(&world, "about")));
        assert!(about.contains("Version") && !about.contains("The board"));
    }
}

#[test]
fn a_row_shows_only_some_of_many() {
    let world = world();
    for (count, drawn) in [(1, 1), (3, 3), (9, 4)] {
        while world.auth.lock().unwrap().phones().len() < count {
            add_phone(&world, "Android", None);
        }
        let (picture, text) = row(&page(&world, ""), "phones");
        assert_eq!(picture.matches("<svg").count(), drawn);
        assert!(text.contains(&format!("{count} ")), "{text}");
    }

    let of_panel = OF_PANEL.map(|topic| problem(topic, Kind::Plain));
    let ill = |id: &str| problem(screen(id), Kind::Setting);
    let three = vec![ill("one"), ill("two"), of_panel[0].clone()];
    let mut nine = ["weather", "one", "two", "three"].map(ill).to_vec();
    nine.extend(of_panel[..5].iter().cloned());
    for (problems, drawn, says) in [
        (vec![ill("one")], 1, "“Card 2”: a setting does not fit"),
        (vec![of_panel[3].clone()], 1, "No internet"),
        (three, 3, "3: “Card 2”, “Card 3”, the panel itself"),
        (nine, 3, "9: “Weather”, “Card 2”, “Card 3” and others"),
    ] {
        world.state.lock().unwrap().problems = problems;
        let list = page(&world, "");
        let rows = values(part(&list, "<ul class=\"glance", "</ul>"), "href");
        assert_eq!(rows.len(), ROWS.len());
        assert_eq!(rows[0], "/settings/problems", "it comes first");
        let (picture, text) = row(&list, "problems");
        assert_eq!(picture.matches("class=\"one\"").count(), drawn, "{picture}");
        assert_eq!(picture.matches("class=\"bang\"").count(), drawn);
        assert!(text.contains(says), "{text}");
    }
}

#[test]
fn only_what_the_panel_can() {
    let poor = |names: &[&str]| {
        with(|setup| {
            setup.panel.buttons = names.iter().map(|&name| name.to_owned()).collect();
            (setup.panel.fast, setup.panel.light) = (None, false);
        })
    };
    let world = poor(&["A", "B", "C", "D"]);
    let panel = page(&world, "panel");
    assert!(!panel.contains("name=\"fast\"") && !panel.contains("name=\"light\""));
    assert!(!panel.contains("After a press"), "{panel}");
    assert!(!page(&world, "buttons").contains("blinks"));
    let rich = self::world();
    let panel = page(&rich, "panel");
    assert!(panel.contains("name=\"fast\"") && panel.contains("name=\"light\""));
    assert!(panel.contains("About 10 seconds instead of 19."), "{panel}");
    assert!(panel.contains("Inky Impression 7.3") && panel.contains("800 × 480"));
    assert!(page(&rich, "buttons").contains("blinks twice"));

    let names = ["one", "two", "three", "four", "five"];
    for count in 0..=5 {
        let world = poor(&names[..count]);
        let buttons = page(&world, "buttons");
        let chosen = values(&buttons, "name").into_iter();
        let chosen: Vec<_> = chosen
            .filter_map(|name| name.strip_prefix("buttons."))
            .collect();
        assert_eq!(chosen, names[..count].get(1..).unwrap_or_default());
        assert_eq!(buttons.contains("Button one always"), count > 0);
        assert_eq!(buttons.contains("<form id=\"edit\""), count > 0);
        assert_eq!(buttons.contains("Next plugin"), count == 0);
        let all = ["", "phones", "buttons", "panel", "problems"];
        let all = all.map(|name| words(main(&page(&world, name)))).join(" ");
        let all = all.to_lowercase();
        assert_eq!(all.contains("hold"), count > 0, "{count}: {all}");
        if count == 0 {
            assert!(!all.contains("Buttons below"), "{all}");
        }
    }
    // With one button Home is the last stop, and holding it does something else.
    let world = poor(&["one"]);
    assert!(!page(&world, "phones").contains("hold"));
    assert!(page(&world, "phones").contains("press button one"));
}

#[test]
fn a_form_shows_what_is_set() {
    let world = with(|setup| {
        let settings = &mut setup.settings;
        settings.lang = Some("ru".to_owned());
        settings.imperial = true;
        settings.twelve_hours = true;
        settings.rotation = Turn::Left;
        (settings.fast, settings.light, settings.labels) = (false, true, false);
    });
    let language = Change::Language {
        lang: "ru".to_owned(),
        imperial: Some(true),
        twelve_hours: Some(true),
    };
    assert_eq!(change(&world, &page(&world, "language")), language);
    let panel = Change::Panel {
        rotation: Turn::Left,
        fast: Some(false),
        light: Some(true),
        margins: Some(Margins::default()),
    };
    assert_eq!(change(&world, &page(&world, "panel")), panel);

    // Whatever the buttons do: who saves the page as it is changes nothing.
    let calendar = |setup: &mut Setup| {
        let mut screen = setup.settings.screens[1].clone();
        let manifest = setup.plugins["card"].clone();
        (screen.id, screen.plugin) = ("dates".to_owned(), "calendar".to_owned());
        setup.settings.screens.push(screen);
        setup.plugins.insert("calendar".to_owned(), manifest);
    };
    for has_calendar in [false, true] {
        for roles in [
            vec![],
            vec![("B", Role::Refresh), ("D", Role::Nothing)],
            vec![("B", Role::Action(3)), ("D", Role::Action(3))],
            vec![("B", Role::Nothing), ("C", Role::Nothing)],
            vec![
                ("C", Role::Screen("two".to_owned())),
                ("B", Role::Action(1)),
            ],
            vec![("D", Role::Screen("weather".to_owned()))],
        ] {
            let roles = roles
                .into_iter()
                .map(|(name, role)| (name.to_owned(), role));
            let roles: BTreeMap<_, _> = roles.collect();
            let world = with(|setup| {
                setup.settings.buttons = roles.clone();
                setup.settings.labels = false;
                if has_calendar {
                    calendar(setup);
                }
            });
            if has_calendar {
                let mut state = world.state.lock().unwrap();
                let plugins = Arc::make_mut(&mut state.plugins);
                let card = plugins["card"].clone();
                plugins.insert("calendar".to_owned(), card);
            }
            let page = page(&world, "buttons");
            let same = Change::Buttons {
                roles,
                labels: false,
            };
            assert_eq!(change(&world, &page), same, "{has_calendar}");
            assert_eq!(page.matches(" selected").count(), 3);
        }
    }
    // Nobody counts from 0, but a file can say so.
    let world = with(|setup| {
        let roles = &mut setup.settings.buttons;
        roles.insert("B".to_owned(), Role::Action(0));
    });
    let buttons = page(&world, "buttons");
    let second = part(&buttons, "name=\"buttons.B\"", "</select>");
    assert!(second.contains(" selected>Do nothing<"), "{second}");

    // The last button opens Calendar until another choice, and the page says so.
    let world = with(calendar);
    Arc::make_mut(&mut world.state.lock().unwrap().plugins).insert(
        "calendar".to_owned(),
        Arc::new(inkberry::plugins::open("calendar").unwrap()),
    );
    let buttons = page(&world, "buttons");
    let last = part(&buttons, "name=\"buttons.D\"", "</select>");
    let chosen = last.split("<option").find(|tag| tag.contains(" selected"));
    assert!(chosen.unwrap().contains(">Calendar<"), "{last}");
    assert!(
        last.contains("value=\"action.3\""),
        "it can offer something, too"
    );
}

#[test]
fn a_button_says_what_it_does() {
    let world = world();
    {
        let mut live = world.live.lock().unwrap();
        live.status.screen = Some("weather".to_owned());
        live.status.actions = vec![("switch".to_owned(), "Hours".to_owned())];
    }
    let buttons = page(&world, "buttons");
    let keys = part(&buttons, "<ol class=\"keys", "</ol>");
    assert_eq!(words(keys), "A Next B Hours C not used D not used");
    let second = part(&buttons, "id=\"row-B\"", "id=\"row-C\"");
    assert!(second.contains("data-word=\"Hours\""), "{second}");
    assert!(words(second).contains("“Weather”: “Hours”"), "{second}");
    let third = part(&buttons, "id=\"row-C\"", "id=\"row-D\"");
    assert!(words(third).contains("None of your plugins uses it yet."));

    // Another view, another word; an own name.
    world.live.lock().unwrap().status.actions[0].1 = "Days".to_owned();
    {
        let mut state = world.state.lock().unwrap();
        let settings = &mut state.setup.settings;
        settings.screens[2].name = Some("Shopping".to_owned());
        let opens = Role::Screen("two".to_owned());
        settings.buttons.insert("C".to_owned(), opens);
    }
    let buttons = page(&world, "buttons");
    let keys = part(&buttons, "<ol class=\"keys", "</ol>");
    assert_eq!(words(keys), "A Next B Days C Shopping D not used");
    let third = part(&buttons, "id=\"row-C\"", "id=\"row-D\"");
    let (_, note) = third.split_once("</select>").unwrap();
    assert!(words(note).contains("Press it again, and the schedule goes on."));
}

#[test]
fn a_refused_form_is_there_again() {
    let world = world();
    let found = Found {
        place: hamburg(),
        region: Some("DE".to_owned()),
        detail: "Germany".to_owned(),
    };
    let found: String = form_urlencoded::byte_serialize(place(&found).as_bytes()).collect();
    for refusal in [Refusal::Changed, Refusal::NotSaved(String::new())] {
        *world.saved.lock().unwrap() = Err(refusal);
        for form in [
            "change=language&seen=7&lang=ru&units=imperial&clock=12".to_owned(),
            "change=panel&seen=7&rotation=270&fast=&light=&light=on\
                &margin.top=3&margin.right=12&margin.bottom=5&margin.left=10"
                .to_owned(),
            "change=buttons&seen=7&buttons.B=refresh&buttons.C=screen.two&buttons.D=nothing"
                .to_owned(),
            format!("change=place&seen=7&place={found}"),
        ] {
            let page = world.post("/change", &form).text().replace("&#x2f;", "/");
            let state = world.state.lock().unwrap().clone();
            let typed = read(&Form::parse(form.as_bytes()), &state, None).unwrap();
            assert_eq!(change(&world, &page), typed.change, "{form}: {page}");
            assert!(page.contains("form=\"edit\""));
            let is_its_own = page.contains("<p class=\"up\"><a href=\"/settings\">");
            assert!(is_its_own, "{form}: {page}");
            assert_eq!(page.matches("<h1>").count(), 1, "{form}: {page}");
        }
    }
}

const MARGINS: Margins = Margins {
    top: 3,
    right: 12,
    bottom: 5,
    left: 10,
};

#[test]
fn space_for_a_mat() {
    let mat = |world: &World| {
        let list = page(world, "");
        words(&list).contains("Buttons below, space for a mat")
    };
    let fields = |page: &str| {
        let fields = page.split("<input").filter(|its| its.contains("\"margin."));
        let fields = fields.map(|its| (values(its, "name")[0], values(its, "value")[0]));
        let fields = fields.map(|(name, value)| format!("{name}={value}"));
        fields.collect::<Vec<_>>().join(" ")
    };
    let world = world();
    let none = "margin.top=0 margin.right=0 margin.bottom=0 margin.left=0";
    let html = page(&world, "panel");
    assert_eq!(fields(&html), none);
    assert!(
        !html.contains("class=\"clock\""),
        "form.js would make 03:00 of 3"
    );
    assert!(!mat(&world));

    // What the file has above the limit is shown as far as it counts, so it can be saved.
    let world = with(|setup| {
        setup.settings.margins = Margins {
            left: 99,
            ..MARGINS
        };
        setup.panel = setup.panel.with_margins(&setup.settings.margins);
    });
    let html = page(&world, "panel");
    let set = "margin.top=3 margin.right=12 margin.bottom=5 margin.left=15";
    assert_eq!(fields(&html), set);
    assert!(mat(&world));

    for (typed, field) in [("x", "top"), ("-1", "right"), ("1.5", "bottom")] {
        let form = format!("change=panel&rotation=0&margin.{field}={typed}");
        let rest = ["top", "right", "bottom", "left"].into_iter();
        let rest = rest.filter(|side| *side != field);
        let rest: String = rest.map(|side| format!("&margin.{side}=7")).collect();
        let answer = world.post("/change", &(form + &rest));
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        let html = answer.text();
        let own = format!("margin.{field}={typed}");
        assert!(fields(&html).contains(&own), "{html}");
        assert_eq!(fields(&html).matches("=7").count(), 3, "{html}");
        let wrong = part(&html, &format!("name=\"margin.{field}\""), ">");
        assert!(wrong.contains("aria-invalid"), "{wrong}");
        assert_eq!(html.matches("aria-invalid").count(), 1);
        let sentence = "Enter a whole number of millimetres from 0 to 15.";
        assert!(words(&html).contains(sentence), "{html}");
        assert_eq!(world.calls().len(), 0);
    }

    // On a small panel the code to sign in would not fit any more.
    let small = with(|setup| setup.panel.most_margin = 0);
    let html = page(&small, "panel");
    assert!(!html.contains("margin.") && !html.contains("Space for a mat"));
}

#[test]
fn each_clock_shows_what_it_does_to_a_time() {
    for (lang, examples) in [
        (
            "en",
            [
                "24 hours, for example 18:30",
                "12 hours, for example 6:30 PM",
            ],
        ),
        ("tr", ["24 saat, örneğin 18:30", "12 saat, örneğin ÖS 6:30"]),
    ] {
        let world = with(|setup| setup.settings.lang = Some(lang.to_owned()));
        let page = page(&world, "language").replace('\u{202f}', " ");
        let mut shown = page.split("type=\"radio\" name=\"clock\"").skip(1);
        for example in examples {
            assert!(shown.next().unwrap().contains(example), "{example}: {page}");
        }
    }
}

/// Another phone has chosen the other clock since the page was made.
#[test]
fn a_late_form_shows_both_clocks() {
    let world = world();
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    let form = "change=language&seen=7&lang=en&units=metric&clock=12";
    let page = world.post("/change", form).text();
    let text = words(main(&page));
    for clock in ["Clock 12 hours", "Clock 24 hours"] {
        assert!(text.contains(clock), "{clock}: {text}");
    }
}

#[test]
fn turned_pictures() {
    for turn in [Turn::None, Turn::Right, Turn::Half, Turn::Left] {
        let world = with(|setup| {
            let panel = &mut setup.panel;
            (panel.width, panel.height) = turn.size(panel.width, panel.height);
            setup.settings.rotation = turn;
            setup.settings.margins = MARGINS;
            setup.panel = setup.panel.with_margins(&MARGINS);
        });
        let page = page(&world, "panel");
        assert!(page.contains("800 × 480"), "it is the same panel: {page}");
        let (width, height) = turn.size(159, 96);
        assert!(page.contains(&format!("{width} × {height} mm")), "{page}");
        let pictures = part(&page, "<div class=\"glass\">", "</div>");
        let pictures: Vec<_> = pictures.split("<img").skip(1).collect();
        assert_eq!(pictures.len(), 4);
        for (picture, (degrees, size)) in pictures.into_iter().zip([
            (0, ("800", "480")),
            (180, ("800", "480")),
            (90, ("480", "800")),
            (270, ("480", "800")),
        ]) {
            let src = plain(values(picture, "src")[0]);
            assert_eq!(src, format!("/preview?change=panel&rotation={degrees}"));
            assert_eq!(values(picture, "class"), [format!("t{degrees}")]);
            assert_eq!(
                (values(picture, "width")[0], values(picture, "height")[0]),
                size
            );
            assert_eq!(world.get(&src).status, StatusCode::OK);
            let [Call::Draw { settings, .. }] = &world.calls()[..] else {
                panic!("no picture")
            };
            let settings = settings.as_ref().unwrap();
            assert_eq!(settings.margins, MARGINS);
            let rotation = settings.rotation;
            assert_eq!(serde_json::json!(rotation), degrees);
        }
        for (degrees, keys) in [
            (0, "Buttons below"),
            (180, "Buttons above"),
            (90, "Buttons on the left"),
            (270, "Buttons on the right"),
        ] {
            let way = part(&page, &format!("id=\"turn-{degrees}\""), "</label>");
            assert!(words(way).contains(keys), "{way}");
        }
    }
    // Without a plugin there is nothing to draw.
    let world = with(|setup| setup.settings.screens.clear());
    assert!(!page(&world, "panel").contains("/preview?"));
}

/// Each kind with each topic that can have it, one after another.
fn all_problems() -> Vec<Problem> {
    let rates = Feed::Source {
        screen: "one".to_owned(),
        name: "rates".to_owned(),
    };
    let of_job = [
        Kind::TookTooLong,
        Kind::TooMuchMemory,
        Kind::Stopped,
        Kind::Mistake,
        Kind::Setting,
        Kind::Plain,
    ];
    let of_data = [
        Kind::Gone,
        Kind::Forbidden,
        Kind::Unreadable,
        Kind::NoAnswer,
        Kind::Stranger,
        Kind::Setting,
        Kind::Plain,
    ];
    let all = |topic: Topic, kinds: &[Kind]| -> Vec<Problem> {
        let kinds = kinds.iter().map(|&kind| problem(topic.clone(), kind));
        kinds.collect()
    };
    let mut problems = all(screen("one"), &of_job);
    problems.extend(all(Topic::Data(rates), &of_data));
    problems.extend(all(Topic::Data(Feed::Weather(None)), &of_data));
    problems.extend(all(Topic::Calendar("Work".to_owned()), &of_data[..4]));
    let folder = Topic::Plugin("gone".to_owned());
    problems.extend(all(folder, &[Kind::Refused, Kind::NeedsScripts]));
    problems.extend(OF_PANEL.map(|topic| problem(topic, Kind::Plain)));
    problems
}

/// A plugin by somebody else that has a source and shows calendars, and one whose folder is wrong.
fn strange() -> World {
    let world = with(|setup| {
        let card = Arc::make_mut(setup.plugins.get_mut("card").unwrap());
        let source = serde_json::json!([
            { "name": "rates", "url": "https://rates.example/?key=secret", "every": "1h", "format": "json" }
        ]);
        card.sources = serde_json::from_value(source).unwrap();
        card.uses = serde_json::from_value(serde_json::json!(["calendars"])).unwrap();
        setup.settings.screens[1].name = Some("Rates <2>".to_owned());
        setup.settings.screens[3].plugin = "gone".to_owned();
    });
    world.state.lock().unwrap().door.0 = Some("192.0.2.10:8080".to_owned());
    world
}

#[test]
fn every_problem_has_its_sentence() {
    let world = strange();
    for lang in common::langs() {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        for problem in all_problems() {
            world.state.lock().unwrap().problems = vec![problem.clone()];
            let state = world.state.lock().unwrap().clone();
            let its = in_words(&problem, &state, lang);
            let page = page(&world, "problems");
            let text = plain(main(&page));
            for says in [&its.title, &its.what, &its.meanwhile, &its.since.unwrap()] {
                assert!(
                    !says.is_empty() && text.contains(says.as_str()),
                    "{says}: {text}"
                );
            }
            assert_eq!(page.contains("<pre lang=\"en\">"), its.author.is_some());
            assert!(!page.contains("<b>expected"), "{page}");
            assert!(!page.contains("secret"));
            // One picture with its mark, in one of the two parts.
            assert_eq!(page.matches("<section class=\"trouble\">").count(), 1);
            assert_eq!(main(&page).matches("class=\"bang\"").count(), 1);
            let is_panel = OF_PANEL.contains(&problem.topic);
            let headings = ["pages.plugins", "pages.panel"].map(|key| {
                let mark = format!("<h2>{{{{ t('{key}') }}}}</h2>");
                let filled = world.visit("").fill(&mark, minijinja::context! {});
                filled.unwrap()
            });
            let [plugins, panel] = headings.each_ref().map(String::as_str);
            assert_eq!(
                (page.contains(panel), page.contains(plugins)),
                (is_panel, !is_panel)
            );
            assert_eq!(page.contains("class=\"frame\""), is_panel);
            // The words of the popover are the same.
            if !is_panel {
                let mark = "{% import 'parts.html' as p %}{{ p.whys(marks.screens) }}";
                let whys = world.visit("plugins").fill(mark, minijinja::context! {});
                assert!(plain(&whys.unwrap()).contains(&its.title));
            }
        }
    }
    world.state.lock().unwrap().setup.settings.lang = None;

    // A plugin that cannot draw has no picture, but its name. Older data still make one.
    for (problem, has_picture) in [
        (problem(screen("one"), Kind::Stopped), false),
        (problem(screen("one"), Kind::Setting), true),
        (
            problem(Topic::Data(Feed::Weather(None)), Kind::NoAnswer),
            false,
        ),
        (
            Problem {
                kept: Some("2026-12-29T05:00:00Z".parse().unwrap()),
                ..problem(Topic::Data(Feed::Weather(None)), Kind::NoAnswer)
            },
            true,
        ),
        (
            problem(Topic::Plugin("gone".to_owned()), Kind::Refused),
            false,
        ),
    ] {
        world.state.lock().unwrap().problems = vec![problem.clone()];
        let page = page(&world, "problems");
        assert_eq!(page.contains("src=\"/tiles/"), has_picture, "{problem:?}");
        assert_eq!(page.contains("class=\"print bare\""), !has_picture);
    }

    // One that waits for a place has its sample, also in the small picture of the row.
    world.state.lock().unwrap().problems = vec![problem(screen("weather"), Kind::Setting)];
    let place = world.state.lock().unwrap().setup.settings.place.take();
    for name in ["problems", ""] {
        let page = page(&world, name);
        let picture = match name {
            "" => row(&page, "problems").0,
            _ => part(&page, "class=\"askew\"", "</div>").to_owned(),
        };
        assert!(picture.contains("src=\"/preview?"), "{picture}");
    }
    world.state.lock().unwrap().setup.settings.place = place;

    // What only lies in the catalogue disturbs nobody.
    let unused = problem(Topic::Plugin("unused".to_owned()), Kind::Refused);
    for problems in [vec![], vec![unused]] {
        world.state.lock().unwrap().problems = problems;
        let page = page(&world, "problems");
        assert!(page.contains("<h1>Everything works</h1>"), "{page}");
        assert!(!page.contains("class=\"trouble\"") && !page.contains("unused"));
    }
    world.state.lock().unwrap().problems = all_problems();
    let page = page(&world, "problems");
    let count = all_problems().len();
    assert!(page.contains(&format!("{count} in all.")), "{page}");
    assert_eq!(page.matches("class=\"trouble\"").count(), count);
}

#[test]
fn each_problem_can_be_acted_on() {
    let world = strange();
    let form = |address: &str, name: &str, value: &str| {
        format!(
            "method=\"post\" action=\"{address}\"><button class=\"do main\" name=\"{name}\" value=\"{value}\">"
        )
    };
    let link = |address: &str| format!("<a class=\"do main\" href=\"{address}\">");
    let weather = Topic::Data(Feed::Weather(None));
    for (topic, kind, expected) in [
        (screen("one"), Kind::Stopped, form("/input", "show", "one")),
        (screen("one"), Kind::Setting, link("/plugins/one")),
        (
            Topic::Calendar("Work".to_owned()),
            Kind::Gone,
            link("/plugins/one/calendar?name=Work"),
        ),
        (
            weather.clone(),
            Kind::NoAnswer,
            form("/problems/again", "do", "again"),
        ),
        (weather, Kind::Setting, link("/plugins/weather")),
        (
            Topic::Plugin("gone".to_owned()),
            Kind::Refused,
            form("/plugins/again", "do", "again"),
        ),
        (Topic::Panel, Kind::Plain, form("/input", "do", "refresh")),
        (
            Topic::Network,
            Kind::Plain,
            form("/problems/again", "do", "again"),
        ),
        (
            Topic::Saving,
            Kind::Plain,
            form("/problems/again", "do", "again"),
        ),
        (Topic::Clock, Kind::Plain, form("/clock?page", "now", "")),
        (
            Topic::PhoneClock,
            Kind::Plain,
            form("/clock?page", "now", ""),
        ),
        (Topic::Settings, Kind::Plain, String::new()),
        (
            Topic::Plugin("gone".to_owned()),
            Kind::NeedsScripts,
            String::new(),
        ),
    ] {
        world.state.lock().unwrap().problems = vec![problem(topic.clone(), kind)];
        let page = page(&world, "problems");
        assert!(page.contains(&expected), "{expected}: {page}");
        let acts = main(&page).matches("class=\"do main\"").count();
        assert_eq!(acts, usize::from(!expected.is_empty()), "{topic:?}");
        // The time comes from a script.
        let needs_script = matches!(topic, Topic::Clock | Topic::PhoneClock);
        assert_eq!(page.contains("class=\"dos scripted\""), needs_script);
    }
}

#[test]
fn phones_can_be_removed() {
    let world = world();
    let alone = page(&world, "phones");
    assert!(!alone.contains("remove-others"), "there is nobody else");
    assert!(
        words(&alone).contains("iPhone This one. Signed in today"),
        "{alone}"
    );
    for address in ["192.0.2.10:8080", "inkberry.local:8080"] {
        assert!(alone.contains(address), "{address}");
    }
    assert!(alone.contains("action=\"/code\"") && alone.contains("hold button A"));

    let yesterday = Some("2026-12-28");
    add_phone(&world, "Android", yesterday);
    add_phone(&world, "Firefox on Windows", yesterday);
    let page = page(&world, "phones");
    let list = part(&page, "<ul class=\"rowed", "</ul>");
    let rows: Vec<_> = list.split("<li>").skip(1).map(words).collect();
    let rows: Vec<_> = rows.iter().map(String::as_str).collect();
    assert_eq!(
        rows,
        [
            "iPhone This one. Signed in today Sign out",
            "Android phone Last here yesterday Remove",
            "Computer, Windows Last here yesterday Remove",
        ]
    );
    // Nothing goes without a question.
    assert!(!list.contains("<form"));
    for (id, title) in [
        ("1", "Sign out here?"),
        ("2", "Remove: Android phone?"),
        ("3", "Remove: Computer, Windows?"),
    ] {
        assert!(list.contains(&format!("popovertarget=\"ask-{id}\"")));
        let ask = part(
            &page,
            &format!("<div class=\"ask\" id=\"ask-{id}\""),
            "</form>",
        );
        assert!(ask.contains(title), "{ask}");
        assert!(ask.contains("action=\"/phones/remove\""));
        assert!(ask.contains(&format!("name=\"phone\" value=\"{id}\"")));
    }
    let ask = part(&page, "id=\"ask-others\"", "</form>");
    assert!(ask.contains("action=\"/phones/remove-others\""));

    world.post("/phones/remove", "phone=2");
    assert!(!self::page(&world, "phones").contains("Android"));
    // The own one: from now on it is a stranger.
    let answer = world.post("/phones/remove", "phone=1");
    assert_eq!(answer.headers.get(LOCATION).unwrap(), "/");
    assert_eq!(
        world.get("/settings/phones").status,
        StatusCode::UNAUTHORIZED
    );
}

#[test]
fn days_are_named() {
    let world = world();
    for (day, says) in [
        (Some("2026-12-29"), "Android phone Last here today Remove"),
        (
            Some("2026-12-14"),
            "Android phone Last here on 14 December Remove",
        ),
        // The clock was not set.
        (None, "Android phone Remove"),
    ] {
        add_phone(&world, "Android", day);
        let text = words(&page(&world, "phones"));
        assert!(text.contains(says), "{says}: {text}");
        world.auth.lock().unwrap().remove(2);
    }
}

#[test]
fn the_place_of_the_panel() {
    let world = with(|setup| {
        setup.settings.screens[0].place = Some(hamburg());
    });
    let first = page(&world, "place");
    assert!(first.contains("Now: Berlin."), "{first}");
    assert!(first.contains("“Weather, Hamburg”"), "it keeps its own");
    assert!(first.contains("name=\"q\"") && first.contains("name=\"locate\""));

    let found = Found {
        place: hamburg(),
        region: Some("DE".to_owned()),
        detail: "Germany".to_owned(),
    };
    *world.places.lock().unwrap() = Ok(vec![found.clone()]);
    *world.located.lock().unwrap() = Ok(vec![found.clone()]);
    let located = world.post("/settings/place", "locate=on").text();
    for (page, id) in [(page(&world, "place?q=Ham"), "found"), (located, "here")] {
        let results = part(&page, &format!("id=\"{id}\""), "</form>");
        let hidden = values(results, "name")
            .into_iter()
            .zip(values(results, "value"));
        let mut form = form_urlencoded::Serializer::new(String::new());
        for (name, value) in hidden {
            form.append_pair(name, &plain(value));
        }
        world.calls();
        let answer = world.post("/change", &form.finish());
        let [Call::Change(edit)] = &world.calls()[..] else {
            panic!("no change: {page}")
        };
        let place = Change::Place {
            place: hamburg(),
            region: Some("DE".to_owned()),
        };
        assert_eq!(edit.change, place);
        assert_eq!(
            edit.seen,
            place.seen(&world.state.lock().unwrap().setup.settings)
        );
        assert_eq!(
            answer.headers.get(LOCATION).unwrap(),
            "/settings/place?saved"
        );
    }

    // Afterwards the place itself is the title. A search goes on from there.
    let saved = page(&world, "place?saved=draws");
    assert!(saved.contains("<h1>Berlin</h1>") && !saved.contains("name=\"q\""));
    assert!(saved.contains("href=\"/settings/place\"") && saved.contains("“Weather, Hamburg”"));
    let world = with(|setup| setup.settings.place = None);
    for address in ["place", "place?saved"] {
        let page = page(&world, address);
        assert!(
            page.contains("name=\"q\"") && !page.contains("Now:"),
            "{page}"
        );
        assert!(!page.contains("place of its own"));
    }
}

/// Chinese has no space between sentences.
#[test]
fn sentences_follow_each_other() {
    let world = with(|setup| setup.settings.place = Some(hamburg()));
    for (lang, both) in [("de", "Hamburg. Für"), ("zh-Hans", "Hamburg。用于")] {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        let page = words(&page(&world, "place"));
        assert!(page.contains(both), "{lang}: {page}");
    }
}

#[test]
fn about_says_if_there_is_more() {
    let world = world();
    let own: Version = env!("CARGO_PKG_VERSION").parse().unwrap();
    let newer = Version {
        minor: own.minor + 1,
        ..own
    };
    let project = "https://github.com/example/inkberry";
    let ask = |newest, project| {
        let mut visit = world.visit("settings/about");
        visit.newest = newest;
        let page = visit.about(project).replace("&#x2f;", "/");
        assert!(page.contains(concat!("<dd>", env!("CARGO_PKG_VERSION"), "</dd>")));
        page
    };
    let latest = ask(Some(own), Some(project));
    assert!(latest.contains("The latest version") && !latest.contains("releases"));
    let more = ask(Some(newer), Some(project));
    let link = format!("href=\"{project}/releases/latest\"");
    assert!(more.contains(&link), "{more}");
    let number = format!("{}.{}.{}", newer.major, newer.minor, newer.patch);
    assert!(more.contains(&format!("There is a new version {number}")));
    let silent = ask(None, Some(project));
    assert!(silent.contains(&format!("href=\"{project}\"")));
    assert!(!silent.contains("version ") && !silent.contains("releases"));
    // Until the project has an address nothing is said about it.
    let nameless = ask(Some(newer), None);
    assert!(!nameless.contains("github.com/example") && !nameless.contains("new version"));
}

const PROJECT: &str = "https://github.com/example/inkberry";
const LINE: &str =
    "curl -fsSL https://github.com/example/inkberry/releases/latest/download/install.sh | sudo sh";

/// The page About of a program that knows its project, when version 9.8.7 is out.
fn about_newer(world: &World) -> String {
    let mut visit = world.visit("settings/about");
    visit.newest = Some("9.8.7".parse().unwrap());
    visit.about(Some(PROJECT)).replace("&#x2f;", "/")
}

#[test]
fn about_offers_the_update() {
    let world = world();
    // Nobody is there who could install it.
    let page = about_newer(&world);
    assert!(!page.contains("/system") && !page.contains("popovertarget"));
    assert!(page.contains(LINE), "{page}");

    with_system(&world);
    for lang in common::langs() {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        let page = about_newer(&world);
        assert!(page.contains(LINE), "{lang}");
        let button = "<button class=\"do main\" type=\"button\" popovertarget=\"ask-update\">";
        assert!(main(&page).contains(button), "{lang}: {page}");
        let question = part(&page, "id=\"ask-update\"", "</form>");
        for holds in [
            "action=\"/system\"",
            "<input type=\"hidden\" name=\"version\" value=\"9.8.7\">",
            "name=\"do\" value=\"update\"",
        ] {
            assert!(question.contains(holds), "{lang}: {question}");
        }
        let mut visit = world.visit("settings/about");
        for (newest, project) in [
            (None, Some(PROJECT)),
            (env!("CARGO_PKG_VERSION").parse().ok(), Some(PROJECT)),
            ("9.8.7".parse().ok(), None),
        ] {
            visit.newest = newest;
            let page = visit.about(project);
            assert!(!page.contains("ask-update") && !page.contains("curl"));
        }
    }
    world.state.lock().unwrap().setup.settings.lang = None;
    let text = words(&about_newer(&world));
    assert!(text.contains("Update Inkberry? The board fetches the newest version"));
    assert!(text.contains("the one before comes back by itself."));
    // It is another way, and no second step after the button.
    assert!(text.contains("Update To update at a computer, connect to the board"));
}

#[test]
fn the_panel_comes_before_the_update() {
    let world = world();
    with_system(&world);
    lose_panel(&world, Kind::NotFound);
    let page = about_newer(&world);
    assert!(!page.contains("ask-update") && !page.contains("curl"));
    assert!(main(&page).contains("href=\"/settings/problems\""));
    let text = words(main(&page));
    let says =
        "An update has to wait until the panel works again. What to do stands under Problems";
    assert!(text.contains(says), "{text}");
}

#[test]
fn an_update_takes_the_place_of_the_settings() {
    let world = world();
    let (wishes, word) = with_system(&world);
    world.post("/system", "do=update&version=9.8.7");
    for step in ["asked", "taken"] {
        for name in ["", "about"] {
            let page = page(&world, name);
            assert!(page.contains("<h1>Inkberry is being updated</h1>"));
            assert!(page.contains("data-again") && page.contains(";url=/settings/about\""));
            assert!(words(main(&page)).contains("do not pull out the plug."));
        }
        if step == "asked" {
            fs::write(&word, "update").unwrap();
            fs::remove_file(wishes.join("update")).unwrap();
        }
    }
    assert!(words(&page(&world, "language")).contains("Language and units"));
}

#[test]
fn about_says_what_has_become_of_the_update() {
    let world = world();
    let (_, word) = with_system(&world);
    let of = |lang: &str| {
        world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
        about_newer(&world)
    };
    for lang in common::langs() {
        let endings = ["network", "terminal", "back", "failed-update"].map(|its| {
            fs::write(&word, its).unwrap();
            let page = of(lang);
            assert!(
                page.contains("popovertarget=\"ask-update\""),
                "one can try again"
            );
            assert!(page.contains(LINE), "{lang}");
            words(part(&page, "role=\"alert\"", "</p>"))
        });
        let all: BTreeSet<_> = endings.iter().collect();
        assert_eq!(all.len(), endings.len(), "{lang}");
    }
    for (its, says) in [
        ("network", "The board could not fetch the update."),
        (
            "terminal",
            "This version has to be installed at a computer once.",
        ),
        (
            "back",
            "The new version did not keep running. The one before is back",
        ),
        (
            "failed-update",
            "The update did not work. Inkberry goes on as before.",
        ),
    ] {
        fs::write(&word, its).unwrap();
        let text = words(main(&of("en")));
        assert!(text.contains(says), "{text}");
        // Here it is not about the board.
        let list = page(&world, "");
        assert!(!words(main(&list)).contains(says) && !list.contains("role=\"alert\""));
    }
    for its in ["early", "failed-off", "off"] {
        fs::write(&word, its).unwrap();
        assert!(!of("en").contains("role=\"alert\""), "{its}");
    }
}

#[test]
fn about_names_what_is_used() {
    let about = page(&world(), "about");
    let text = words(main(&about));
    assert!(text.contains("Licence MIT"), "{text}");
    // The same parts as in the list that comes with every release.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let release = fs::read_to_string(root.join("tools/release")).unwrap();
    let others = part(&release, "OTHERS = {", "\n}");
    let others = others.lines().filter_map(|line| {
        let (_, line) = line.split_once('"')?;
        let mut parts = line.split(" | ");
        let name = parts.next()?;
        Some((name, parts.next()?, parts.next()?.split('"').next()?))
    });
    let mut count = 0;
    for (name, licence, address) in others {
        let name = name.split(',').next().unwrap();
        // Neither the version of a font nor that of a tool stands here.
        let is_number = |end: &str| end.starts_with(|first: char| first.is_ascii_digit());
        let name = match name.rsplit_once(' ') {
            Some((name, end)) if is_number(end) => name,
            _ => name,
        };
        assert!(text.contains(name), "{name} is missing: {text}");
        assert!(
            text.contains(licence.split('-').next().unwrap()),
            "{licence}"
        );
        assert!(about.contains(address), "{address}");
        count += 1;
    }
    assert!(count >= 11, "{count}");
    // Whom the search for a place asks, in the words of their licences.
    for link in [
        "https://www.geonames.org/",
        "https://creativecommons.org/licenses/by/4.0/",
        "https://www.geojs.io/",
        "https://www.maxmind.com",
    ] {
        assert!(about.contains(&format!("href=\"{link}\"")), "{link}");
    }
    let geolite = "This product includes GeoLite Data created by MaxMind, available from \
                   https://www.maxmind.com";
    assert!(text.contains(geolite), "{text}");
    for theme in inkberry::themes::THEMES {
        assert!(text.contains(theme.font), "{}", theme.font);
    }
}

#[test]
fn every_page_leads_back() {
    let world = world();
    for name in ROWS.iter().chain(&[""]) {
        for lang in common::langs() {
            world.state.lock().unwrap().setup.settings.lang = Some(lang.to_owned());
            let page = page(&world, name);
            assert!(
                page.contains("<a href=\"/settings\" aria-current=\"page\">"),
                "{name}"
            );
            let is_below = page.contains("<p class=\"up\"><a href=\"/settings\">");
            assert_eq!(is_below, !name.is_empty(), "{name}");
            assert_eq!(page.matches("<h1>").count(), 1, "{name}");
        }
    }
    assert_eq!(world.get("/settings/other").status, StatusCode::NOT_FOUND);
}
