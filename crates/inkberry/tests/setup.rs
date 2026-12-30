//! The first steps with a panel that has no plugins yet.

#[path = "common/site.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::fetch::places::Found;
use inkberry::plugins::open_beside;
use inkberry::themes;
use inkberry_core::app::{Notice, Page, Setup};
use inkberry_core::change::Change;
use inkberry_core::data::Place;
use inkberry_core::settings::Screen;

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
        (id.to_owned(), plugin)
    });
    let mut state = world.state.lock().unwrap();
    state.plugins = Arc::new(opened.collect());
    let manifests = state.plugins.iter();
    let manifests = manifests.map(|(id, plugin)| (id.clone(), plugin.manifest.clone()));
    state.setup.plugins = manifests.collect();
    drop(state);
    world
}

const PLUGINS: &[&str] = &["today", "weather", "calendar", "card"];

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

/// Sends the first form that has the button, with everything that it hides, and saves the change as the keeper does.
/// Gives the change and the next address.
fn press(world: &World, page: &str, button: &str) -> (Change, String) {
    let place = page
        .find(&format!(">{button}<"))
        .unwrap_or_else(|| panic!("{button} in {page}"));
    let form = page[..place].rfind("<form").unwrap();
    let form = &page[form..place];
    let button = &form[form.rfind("<button").unwrap()..];
    let value = |tag: &str, name: &str| {
        let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
        // Only a place has marks in it, and then it ends with a bracket.
        let end = match rest.starts_with('[') {
            true => rest.find("]\"").unwrap() + 1,
            false => rest.find('"').unwrap(),
        };
        Some(rest[..end].to_owned())
    };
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
        .apply(&state.setup, &["en", "ru"], &themes::names());
    state.setup.settings = settings.unwrap();
    (edit.change.clone(), answer.header(LOCATION).to_owned())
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
    assert!(page.contains("<html lang=\"ru\">"), "that of the browser");
    assert!(page.contains("<h1>Выберите язык</h1>") && page.contains("Choose a language"));
    assert_eq!(step(&page), "Язык");
    assert!(!page.contains("aria-label=\"Страницы\""));
    // Each button has the picture of the panel in its own language.
    assert!(page.contains("lang=en\"") && page.contains("lang=ru\""));
    world.calls();
    world.get("/samples/today?lang=en");
    world.get("/samples/today?lang=no");
    let langs = world.calls().into_iter().map(|call| match call {
        Call::Draw { settings, .. } => settings.and_then(|settings| settings.lang),
        call => panic!("{call:?}"),
    });
    assert_eq!(langs.collect::<Vec<_>>(), [Some("en".to_owned()), None]);
    let (change, next) = press(&world, &page, "English");
    let expected = Change::Language {
        lang: "en".to_owned(),
        imperial: None,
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
    assert!(page.contains("<h1>“Today” comes first</h1>"), "{page}");
    assert_eq!(step(&page), "First plugin");
    assert!(page.contains("src=\"/preview?change=start\""));
    let names: Vec<_> = page.split("class=\"tag\">").skip(1).collect();
    assert_eq!(names.len(), 2);
    assert!(names[0].starts_with("Weather<") && names[1].starts_with("Calendar<"));
    assert!(page.contains("src=\"/preview?change=start&amp;show=weather\""));
    assert!(!page.contains("show=calendar"), "it waits for a calendar");
    assert!(page.contains("Button A on the frame goes through them."));
    let (change, next) = press(&world, &page, "Show it on the panel");
    assert_eq!((change, &*next), (Change::Start, "/setup/done"));
    assert_eq!(ids(&world), ["today", "weather", "calendar"]);

    let page = text(&world, "/setup/done");
    assert!(page.contains("<h1>The panel is drawing its first picture</h1>"));
    assert!(page.contains("about 19 seconds") && page.contains("data-draw=\"19\""));
    let again = "<meta http-equiv=\"refresh\" content=\"19;url=/setup/done\"></noscript>";
    assert!(page.contains(again), "{page}");
    assert!(page.contains("class=\"nav\"") && page.contains("aria-current=\"page\">Panel"));
    assert!(page.contains("method=\"post\" action=\"/code\""));
    world.live.lock().unwrap().page = Some(Page::Screen("today".to_owned()));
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
        assert!(page.contains("You can go on without a place."));
        // Script writes the zone of the phone over it.
        assert!(page.contains("name=\"time_zone\" value=\"UTC\""));
        let (_, note) = page.split_once("<noscript><p").unwrap();
        assert!(note.split_once("</noscript>").unwrap().0.contains("UTC"));
        let (change, next) = press(&world, &page, "Go on without a place");
        assert_eq!((change, &*next), (Change::Zone("UTC".to_owned()), "/setup"));

        assert_eq!(world.get("/").header(LOCATION), "/setup");
        let page = text(&world, "/setup");
        assert!(page.contains("<h1>“Calendar” comes first</h1>"), "{page}");
        assert!(page.contains("These need a place first: “Today”, “Weather”."));
        assert!(!page.contains("class=\"tag\""), "nothing else is ready");
        press(&world, &page, "Show it on the panel");
        assert_eq!(ids(&world), ["calendar", "today", "weather"]);
    }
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
