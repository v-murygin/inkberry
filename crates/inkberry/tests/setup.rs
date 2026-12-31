//! The first steps with a panel that has no plugins yet.

#[path = "common/site.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::fetch::places::Found;
use inkberry::languages::LOCALES;
use inkberry::plugins::open_beside;
use inkberry::themes;
use inkberry_core::app::{Missing, Notice, Page, Setup};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::data::Place;
use inkberry_core::settings::{Screen, Settings, Turn};

use common::{Call, World};

const NO_FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/starter");

fn setup() -> Setup {
    let mut setup = common::setup();
    let settings = &mut setup.settings;
    (settings.lang, settings.place) = (None, None);
    settings.screens.clear();
    setup
}

/// With these plugins, whose names are their ids.
fn world(setup: Setup, plugins: &[&str]) -> World {
    let world = World::new(setup);
    let opened = plugins.iter().map(|&id| {
        let plugin = open_beside(Path::new(NO_FOLDER), id).unwrap();
        (id.to_owned(), Arc::new(plugin))
    });
    let mut state = world.state.lock().unwrap();
    state.plugins = Arc::new(opened.collect());
    let manifests = state.plugins.iter();
    let manifests = manifests.map(|(id, plugin)| (id.clone(), plugin.manifest.clone()));
    state.setup.plugins = manifests.collect();
    drop(state);
    world
}

const PLUGINS: &[&str] = &["today", "weather", "calendar", "tasks", "card"];

fn berlin() -> Found {
    Found {
        place: Place {
            name: "Berlin".to_owned(),
            latitude: 52.52,
            longitude: 13.41,
            time_zone: "Europe/Berlin".to_owned(),
        },
        region: Some("DE".to_owned()),
        detail: "Germany".to_owned(),
    }
}

fn text(world: &World, address: &str) -> String {
    let answer = world.get(address);
    assert_eq!(answer.status, StatusCode::OK, "{address}");
    let text = answer.text().replace("&#x2f;", "/").replace("&quot;", "\"");
    text.replace("&#x27;", "'")
}

/// The value of an attribute.
fn value(tag: &str, name: &str) -> Option<String> {
    let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
    // Only a place has marks in it, and then it ends with a bracket.
    let end = match rest.starts_with('[') {
        true => rest.find("]\"").unwrap() + 1,
        false => rest.find('"').unwrap(),
    };
    Some(rest[..end].to_owned())
}

/// Sends the first form that has the button, with everything that it hides, and saves the change as the keeper does.
/// Gives the change and the next address.
fn press(world: &World, page: &str, button: &str) -> (Change, String) {
    let place = page
        .find(&format!(">{button}<"))
        .unwrap_or_else(|| panic!("{button} in {page}"));
    let form = page[..place].rfind("<form").unwrap();
    let form = &page[form..place];
    let button = &form[form.rfind("<button").unwrap()..];
    assert_eq!(value(form, "action").unwrap(), "/change");
    let hidden = form
        .split('<')
        .filter(|tag| tag.starts_with("input type=\"hidden\""));
    let mut fields = form_urlencoded::Serializer::new(String::new());
    for tag in hidden.chain([button]) {
        if let Some((name, value)) = value(tag, "name").zip(value(tag, "value")) {
            fields.append_pair(&name, &value);
        }
    }
    world.calls();
    let answer = world.post("/change", &fields.finish());
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.text());
    let [Call::Change(edit)] = &world.calls()[..] else {
        panic!("one change");
    };
    let mut state = world.state.lock().unwrap();
    let settings = edit
        .clone()
        .apply(&state.setup, &common::langs(), &themes::names());
    state.setup.settings = settings.unwrap();
    (edit.change.clone(), answer.header(LOCATION).to_owned())
}

/// The page that asks how the frame hangs, with each drawing as nothing but its words.
fn hung(page: &str) -> String {
    assert!(page.contains("<h1>How does the frame hang?</h1>"), "{page}");
    assert_eq!(step(page), "How it hangs");
    let mut page = page.to_owned();
    while let Some((before, rest)) = page.split_once("<svg") {
        page = [before, rest.split_once("</svg>").unwrap().1].concat();
    }
    page.replace("<span>", "").replace("</span>", "")
}

/// The step that a page of the setup marks.
fn step(page: &str) -> &str {
    let (_, step) = page.split_once("aria-current=\"step\">").unwrap();
    step.split_once('<').unwrap().0
}

fn ids(world: &World) -> Vec<String> {
    let state = world.state.lock().unwrap();
    let screens = state.setup.settings.screens.iter();
    screens.map(|screen| screen.id.clone()).collect()
}

/// The languages that a page of the setup offers, each as code and name.
fn tongues(page: &str) -> Vec<String> {
    let (_, list) = page.split_once("class=\"tongues\"").unwrap();
    let (list, _) = list.split_once("</ul>").unwrap();
    let buttons = list.split("<button ").skip(1).map(|button| {
        let (tag, rest) = button.split_once('>').unwrap();
        let lang = value(tag, "lang").unwrap();
        assert_eq!(value(tag, "value").as_ref(), Some(&lang), "{tag}");
        format!("{lang} {}", rest.split_once('<').unwrap().0)
    });
    buttons.collect()
}

/// Nobody has chosen yet: everything is in English, whatever the browser speaks.
#[test]
fn before_a_choice_there_is_only_english() {
    let mut world = world(setup(), PLUGINS);
    for (accepts, first) in [
        ("ru,en;q=0.5", "ru"),
        ("en-US,ru;q=0.5", "en"),
        ("xx", "en"),
        ("", "en"),
    ] {
        world.accepts = accepts.to_owned();
        let page = text(&world, "/setup");
        assert!(tongues(&page)[0].starts_with(first), "{accepts}");
        let (before, list) = page.split_once("<ul class=\"tongues\">").unwrap();
        let (_, after) = list.split_once("</ul>").unwrap();
        for (address, page) in [
            ("/setup", format!("{before}{after}")),
            ("/", world.ask("GET", "/", "", "").text()),
            (
                "/c/48392071",
                world.ask("GET", "/c/48392071", "", "").text(),
            ),
            ("/?lang=ru", world.ask("GET", "/?lang=ru", "", "").text()),
        ] {
            assert!(page.contains("<html lang=\"en\">"), "{address}");
            let is_foreign = |letter| ('\u{400}'..'\u{500}').contains(&letter);
            assert!(!page.contains(is_foreign), "{address}: {page}");
        }
    }
}

#[test]
fn setup_leads_through() {
    let mut world = world(setup(), PLUGINS);
    world.accepts = "ru".to_owned();
    let start = world.get("/");
    assert_eq!(
        (start.status, start.header(LOCATION)),
        (StatusCode::SEE_OTHER, "/setup")
    );
    let page = text(&world, "/setup");
    assert!(page.contains("<html lang=\"en\">"), "until the choice");
    assert!(page.contains("<h1>Choose a language</h1>"), "{page}");
    assert_eq!(step(&page), "Language");
    assert!(!page.contains("aria-label=\"Pages\""));
    // Each by its own name, and that of the browser first.
    let tongues = tongues(&page);
    assert_eq!(tongues.len(), LOCALES.len());
    assert_eq!(tongues[..2], ["ru Русский", "en English"]);
    let (change, next) = press(&world, &page, "English");
    let expected = Change::Language {
        lang: "en".to_owned(),
        imperial: None,
        twelve_hours: None,
    };
    assert_eq!((change, &*next), (expected, "/setup"));

    // Another phone goes on where the first has stopped.
    let code = world.auth.lock().unwrap().code(Duration::ZERO, true, false);
    let answer = world.ask("POST", "/sign-in", "", &format!("code={code}"));
    let cookie = answer
        .header(axum::http::header::SET_COOKIE)
        .split_once(';')
        .unwrap()
        .0
        .to_owned();
    let other = world.ask("GET", "/setup", &cookie, "");
    let page = text(&world, "/setup");
    assert_eq!(other.text(), world.get("/setup").text());
    assert!(
        page.contains("<h1>Where does the panel hang?</h1>"),
        "{page}"
    );
    assert_eq!(step(&page), "Place");
    assert!(!page.contains("name=\"minute\""), "it has no time zone yet");
    assert!(
        page.contains("<a href=\"/setup/language\">Language</a>"),
        "back"
    );
    assert!(
        !page.contains("without a place"),
        "only when the search fails"
    );
    assert!(page.contains("action=\"/setup/place\" method=\"get\""));

    *world.places.lock().unwrap() = Ok(vec![berlin()]);
    let page = text(&world, "/setup/place?q=Berlin");
    assert_eq!(
        world.calls().last(),
        Some(&Call::Find("Berlin".to_owned(), "en".to_owned()))
    );
    let (change, next) = press(&world, &page.replace("<b>Berlin</b>", ">Berlin<"), "Berlin");
    let expected = Change::Place {
        place: berlin().place,
        region: Some("DE".to_owned()),
    };
    assert_eq!((change, &*next), (expected, "/setup"));

    let page = text(&world, "/setup");
    assert!(page.contains("name=\"minute\""), "of the place");
    let (change, next) = press(&world, &hung(&page), "Buttons on the right");
    let expected = Change::Panel {
        rotation: Turn::Left,
        fast: None,
        light: None,
        margins: None,
    };
    assert_eq!((change, &*next), (expected, "/setup/ready"));

    let page = text(&world, "/setup/ready");
    assert!(page.contains("<h1>“Today” comes first</h1>"), "{page}");
    assert!(
        page.contains("<a href=\"/setup/hangs\">How it hangs</a>"),
        "back"
    );
    assert_eq!(world.get("/preview?change=start").status, StatusCode::OK);
    let calls = world.calls();
    let Some(Call::Draw { settings, .. }) = calls.last() else {
        panic!("{calls:?}")
    };
    let rotation = settings.as_ref().map(|settings| settings.rotation);
    assert_eq!(rotation, Some(Turn::Left), "the right way up");
    assert_eq!(step(&page), "First plugin");
    assert!(page.contains("src=\"/preview?change=start\""));
    let cards: Vec<_> = page.split("class=\"tag\">").skip(1).collect();
    let names: Vec<_> = cards.iter().map(|rest| rest.split('<').next()).collect();
    assert_eq!(names, ["Weather", "Calendar", "Tasks"].map(Some));
    assert!(page.contains("src=\"/preview?change=start&amp;show=weather\""));
    assert!(page.contains("src=\"/preview?change=start&amp;show=calendar\""));
    assert!(cards[1].contains("No calendar connected"), "it is a sample");
    assert!(!cards[0].contains("No calendar connected"));
    assert!(cards[2].contains("Nothing in it yet"));
    assert!(page.contains("src=\"/samples/tasks\""));
    assert!(page.contains("Button A on the frame shows them one after the other."));
    let (change, next) = press(&world, &page, "Show it on the panel");
    assert_eq!((change, &*next), (Change::Start, "/setup/done"));
    assert_eq!(ids(&world), ["today", "weather", "calendar", "tasks"]);

    let page = text(&world, "/setup/done");
    assert!(page.contains("<h1>The panel is drawing its first picture</h1>"));
    assert!(page.contains("about 19 seconds") && page.contains("class=\"glass drawing\""));
    let again = "<meta http-equiv=\"refresh\" content=\"19;url=/setup/done\"></noscript>";
    assert!(page.contains(again), "{page}");
    assert!(page.contains("class=\"nav\"") && page.contains("aria-current=\"page\">Panel"));
    assert!(page.contains("method=\"post\" action=\"/code\""));
    // The picture is made, but it takes the panel some seconds to draw it.
    {
        let mut live = world.live.lock().unwrap();
        live.page = Some(Page::Screen("today".to_owned()));
        live.status.drawing = Some(19);
    }
    let page = text(&world, "/setup/done");
    assert!(page.contains(again) && !page.contains("is on the panel</h1>"));
    world.live.lock().unwrap().status.drawing = None;
    let page = text(&world, "/setup/done");
    assert!(page.contains("<h1>“Today” is on the panel</h1>") && !page.contains("http-equiv"));
    for address in ["/setup", "/"] {
        let is_setup = text_or_next(&world, address).contains("/setup");
        assert!(!is_setup, "it is over");
    }
}

#[test]
fn the_setup_offers_a_calendar() {
    let world = world(setup(), PLUGINS);
    let offers = |ids: &[&str]| {
        let mut state = world.state.lock().unwrap();
        let screens = ids.iter().map(|id| Screen {
            id: (*id).to_owned(),
            plugin: (*id).to_owned(),
            ..Default::default()
        });
        state.setup.settings.screens = screens.collect();
        drop(state);
        let page = text(&world, "/setup/done");
        let (_, next) = page.split_once("What you can do next").unwrap();
        next.contains("href=\"/plugins/calendar/calendars/add\"")
    };
    assert!(offers(&["weather", "calendar", "today"]));
    assert!(!offers(&["weather", "card"]));
}

/// A page, or the address to which this one leads.
fn text_or_next(world: &World, address: &str) -> String {
    let answer = world.get(address);
    match answer.status {
        StatusCode::SEE_OTHER => answer.header(LOCATION).to_owned(),
        _ => answer.text(),
    }
}

#[test]
fn setup_goes_on_without_a_place() {
    let mut setup = setup();
    setup.settings.lang = Some("en".to_owned());
    for places in [Ok(Vec::new()), Err("no answer".to_owned())] {
        let world = self::world(setup.clone(), PLUGINS);
        let is_found = places.is_ok();
        *world.places.lock().unwrap() = places;
        let page = text(&world, "/setup/place?q=Berlen");
        let says = match is_found {
            true => "No place called “Berlen”",
            false => "The search does not answer",
        };
        assert!(page.contains(says), "{page}");
        assert!(page.contains("Without a place there is no weather."));
        // Script writes the zone of the phone over it.
        assert!(page.contains("name=\"time_zone\" value=\"UTC\""));
        let (_, note) = page.split_once("<noscript><p").unwrap();
        assert!(note.split_once("</noscript>").unwrap().0.contains("UTC"));
        let (change, next) = press(&world, &page, "Go on without a place");
        assert_eq!((change, &*next), (Change::Zone("UTC".to_owned()), "/setup"));

        assert_eq!(world.get("/").header(LOCATION), "/setup");
        let page = text(&world, "/setup");
        let (_, next) = press(&world, &hung(&page), "Buttons below");
        let page = text(&world, &next);
        assert!(page.contains("<h1>“Calendar” comes first</h1>"), "{page}");
        assert!(page.contains("The picture is a sample."));
        assert!(page.contains("Connect a calendar or choose a place"));
        assert!(page.contains("src=\"/preview?change=start\""));
        for (id, note) in [
            ("today", "No calendar and no place"),
            ("weather", "No place chosen"),
        ] {
            let (_, its) = page
                .split_once(&format!("change=start&amp;show={id}\""))
                .unwrap();
            assert!(its.split_once("</li>").unwrap().0.contains(note), "{id}");
        }
        press(&world, &page, "Show it on the panel");
        assert_eq!(ids(&world), ["calendar", "tasks", "today", "weather"]);

        // Then nothing is being drawn for which one could wait.
        let missing = Missing {
            place: true,
            calendars: true,
        };
        world.live.lock().unwrap().page = Some(Page::Notice(Notice::Unset(missing)));
        let page = text(&world, "/setup/done");
        assert!(
            page.contains("<h1>A calendar or a place is missing</h1>"),
            "{page}"
        );
        assert!(page.contains("href=\"/settings/place\""));
        assert!(!page.contains("http-equiv") && !page.contains("glass drawing"));
    }
}

/// The step does not show how the panel draws after a press.
#[test]
fn how_it_hangs_changes_nothing_else() {
    let mut setup = setup();
    (setup.settings.fast, setup.settings.light) = (true, true);
    setup.settings.rotation = Turn::Half;
    let world = world(setup.clone(), PLUGINS);
    let page = text(&world, "/setup/hangs");
    let marked = part(&page, "aria-current=\"true\"", "</button>");
    assert!(marked.contains("Buttons above"), "{marked}");
    press(&world, &hung(&page), "Buttons on the left");
    let expected = Settings {
        rotation: Turn::Right,
        ..setup.settings
    };
    assert_eq!(world.state.lock().unwrap().setup.settings, expected);
    // Whoever taps the marked one just goes on: nothing is drawn anew.
    let page = text(&world, "/setup/hangs");
    press(&world, &hung(&page), "Buttons on the left");
    assert_eq!(world.state.lock().unwrap().setup.settings, expected);

    // Two people do it at the same time.
    *world.saved.lock().unwrap() = Err(Refusal::Changed);
    let answer = world.post("/change", "change=panel&setup=&seen=7&rotation=0");
    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert_eq!(step(&answer.text()), "How it hangs");
}

#[test]
fn a_frame_without_buttons_is_only_turned() {
    let mut setup = setup();
    setup.panel.buttons.clear();
    let page = text(&world(setup, PLUGINS), "/setup/hangs");
    assert!(hung(&page).contains(">Not turned<"), "{page}");
    assert!(!page.contains("Buttons"), "{page}");
}

/// What stands between them.
fn part<'a>(page: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = page.split_once(start).unwrap();
    rest.split_once(end).unwrap().0
}

#[test]
fn an_empty_list_leads_to_setup() {
    let mut empty = common::setup();
    empty.settings.screens.clear();
    let mut without = empty.clone();
    without.settings.place = None;
    let world = world(without, PLUGINS);
    assert_eq!(world.get("/").header(LOCATION), "/setup");
    let world = self::world(empty, PLUGINS);
    world.live.lock().unwrap().page = Some(Page::Notice(Notice::Start));
    let page = text(&world, "/");
    assert!(page.contains("<h1>No plugins yet</h1>"), "{page}");
    assert!(page.contains("class=\"nav\"") && page.contains("href=\"/plugins\""));
    for (id, name) in [
        ("calendar", "Calendar"),
        ("tasks", "Tasks"),
        ("today", "Today"),
        ("weather", "Weather"),
    ] {
        assert!(
            page.contains(&format!("href=\"/plugins/add/{id}\"")),
            "{id}"
        );
        assert!(page.contains(&format!("src=\"/samples/{id}\"")));
        assert!(page.contains(&format!("class=\"tag\">{name}<small>")));
    }
    assert!(!page.contains("id=\"day\""));
}
