//! The page of the panel: what hangs there, what comes next and what one can press.

#[path = "common/site.rs"]
mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::header::LOCATION;
use inkberry::plugins::open_beside;
use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry_core::app::{Blink, Feed, Missing, Notice, Page};
use inkberry_core::data::Shared;
use inkberry_core::settings::{Hours, Screen, Settings};
use jiff::civil::{Date, date, time};
use serde_json::json;

use common::{World, lose_panel, setup};

const TODAY: Date = date(2026, 12, 29);

fn hours(from: (i8, i8), to: (i8, i8)) -> Option<Hours> {
    Some(Hours {
        days: Vec::new(),
        from: time(from.0, from.1, 0, 0),
        to: time(to.0, to.1, 0, 0),
    })
}

/// An ordinary day: Weather from 06:30 to 09:00, Calendar from 18:00 to 22:00, Today for the
/// rest, Tasks only by hand. It is 08:15, and Weather is on the panel.
fn world() -> World {
    let mut setup = setup();
    let [weather, today, calendar, tasks] = &mut setup.settings.screens[..] else {
        unreachable!()
    };
    weather.when = hours((6, 30), (9, 0));
    calendar.when = hours((18, 0), (22, 0));
    for (screen, name) in [
        (weather, "Weather"),
        (today, "Today"),
        (calendar, "Calendar"),
        (tasks, "Tasks"),
    ] {
        screen.id = name.to_lowercase();
        screen.name = Some(name.to_owned());
    }
    setup.settings.screens.swap(1, 2);
    let world = World::new(setup);
    show(&world, Page::Screen("weather".to_owned()));
    buttons(&world, &["Next", "Hours", "", "Calendar"]);
    world
}

fn show(world: &World, page: Page) {
    let mut live = world.live.lock().unwrap();
    live.status.screen = page.screen().map(str::to_owned);
    live.page = Some(page);
}

/// The first buttons of a panel with what they do.
fn buttons(world: &World, labels: &[&str]) {
    let names = ["A", "B", "C", "D", "E"].map(str::to_owned);
    let names = names[..labels.len()].to_vec();
    world.state.lock().unwrap().setup.panel.buttons = names.clone();
    let labels = labels.iter().map(|label| (*label).to_owned());
    world.live.lock().unwrap().status.buttons = names.into_iter().zip(labels).collect();
}

fn at(world: &World, wall: &str) {
    world.now.lock().unwrap().wall = Some(wall.parse().unwrap());
}

/// The page without its texts for the script.
fn get(world: &World, address: &str) -> String {
    let page = world.get(address).text();
    let (page, _) = page.split_once("<script type=").unwrap();
    page.replace("&#x2f;", "/")
        .replace("&quot;", "\"")
        .replace("&#x27;", "'")
}

/// What stands between two pieces of a page.
fn between<'a>(page: &'a str, start: &str, end: &str) -> &'a str {
    let (_, rest) = page.split_once(start).unwrap_or_else(|| panic!("{start}"));
    rest.split_once(end).unwrap_or_else(|| panic!("{end}")).0
}

/// Title and line above the panel, and whether there is a way back to the schedule.
fn now(world: &World) -> (String, String, bool) {
    let page = get(world, "/");
    let now = between(&page, "id=\"now\"", "</div>");
    let back = between(now, "id=\"back\"", ">");
    (
        between(now, "<h1>", "</h1>").to_owned(),
        between(now, "id=\"till\">", "</p>").to_owned(),
        !back.contains("hidden"),
    )
}

/// The places on the shelf: the rest of each after its tag.
fn shelf(page: &str) -> Vec<String> {
    let shelf = between(page, "id=\"shelf\"", "</ul>");
    shelf.split("<li").skip(1).map(str::to_owned).collect()
}

/// Whether the place opens the page of its plugin instead of showing it.
fn assert_leads_to(place: &str, id: &str) {
    let link = format!("<a class=\"stand\" href=\"/plugins/{id}\">");
    assert!(place.contains(&link), "{place}");
    assert!(
        place.contains("<small>Open its settings</small>"),
        "{place}"
    );
    assert!(!place.contains("name=\"show\""), "{place}");
    assert!(!place.contains(" disabled"), "{place}");
}

/// What `id="said"` says.
fn said(world: &World, address: &str) -> String {
    let page = get(world, address);
    let said = between(&page, "id=\"said\"", "</p>");
    said.split_once('>').unwrap().1.to_owned()
}

fn problem(topic: Topic, kind: Kind) -> Problem {
    Problem {
        topic,
        cause: Cause::new(kind, "in English"),
        since: Some("2026-12-29T06:00:00Z".parse().unwrap()),
        kept: None,
    }
}

#[test]
fn the_panel_page_shows_every_plugin() {
    let world = world();
    let page = get(&world, "/");
    assert!(page.contains("src=\"/picture"), "{page}");
    let places = shelf(&page);
    let ids = ["weather", "calendar", "today", "tasks"];
    assert_eq!(places.len(), 5, "and the way to more plugins");
    for (place, id) in places.iter().zip(ids) {
        assert!(place.contains("name=\"show\""), "{place}");
        assert!(place.contains(&format!("value=\"{id}\"")), "{place}");
        assert!(place.contains(&format!("src=\"/tiles/{id}\"")), "{place}");
        assert!(!place.contains("disabled"), "{place}");
        assert_eq!(place.starts_with(" class=\"gone\""), id == "weather");
        assert_eq!(place.contains("aria-current"), id == "weather");
        assert_eq!(place.contains("on the panel"), id == "weather", "{place}");
        assert_eq!(place.contains("Not in the schedule"), id == "tasks");
    }
    assert!(places[4].contains("href=\"/plugins\""));

    let source = Feed::Weather(None);
    {
        let mut state = world.state.lock().unwrap();
        let screens = &mut state.setup.settings.screens;
        screens[1].rests_on = Some(TODAY);
        screens[2].out = true;
        state.problems = vec![
            problem(Topic::Screen("tasks".to_owned()), Kind::TookTooLong),
            problem(Topic::Screen("today".to_owned()), Kind::Setting),
        ];
    }
    let page = get(&world, "/");
    let places = shelf(&page);
    assert!(places[1].contains("Not shown today"), "{}", places[1]);
    assert!(places[2].contains("Not in the schedule"), "{}", places[2]);
    assert!(places[3].contains("Cannot be shown now"), "{}", places[3]);
    assert!(!places[3].contains("<a "), "{}", places[3]);
    let stops = places.iter().map(|place| place.contains(" disabled"));
    assert_eq!(
        stops.collect::<Vec<_>>(),
        [false, false, false, true, false]
    );
    let mark = between(&places[3], "popovertarget=\"", "\"");
    let why = between(&page, &format!("id=\"{mark}\""), "</div>");
    assert!(why.contains("“Tasks”: takes too long to draw"), "{why}");

    // Without its data a plugin has nothing to draw, but old ones are enough.
    let is_stopped = |kept: Option<&str>| {
        let mut its = problem(Topic::Data(source.clone()), Kind::NoAnswer);
        its.kept = kept.map(|time| time.parse().unwrap());
        world.state.lock().unwrap().problems = vec![its];
        shelf(&get(&world, "/"))[0].contains(" disabled")
    };
    assert!(is_stopped(None));
    assert!(!is_stopped(Some("2026-12-29T06:00:00Z")));

    // One that waits for a calendar.
    let world = self::world();
    {
        let setup = &mut world.state.lock().unwrap().setup;
        let plugin = setup.settings.screens[1].plugin.clone();
        let mut manifest = setup.plugins[&plugin].clone();
        Arc::make_mut(&mut manifest).uses = vec![Shared::Calendars];
        setup.plugins.insert("events".to_owned(), manifest);
        setup.settings.screens[1].plugin = "events".to_owned();
    }
    let place = &shelf(&get(&world, "/"))[1];
    assert_leads_to(place, "calendar");
    assert!(place.contains("No calendar connected"), "{place}");
    // With a fault of its own as well it stays grey.
    let slow = problem(Topic::Screen("calendar".to_owned()), Kind::TookTooLong);
    world.state.lock().unwrap().problems = vec![slow];
    let place = &shelf(&get(&world, "/"))[1];
    assert!(place.contains(" disabled"), "{place}");
    assert!(!place.contains("<a "), "{place}");

    // One that waits for a place.
    let world = self::world();
    world.state.lock().unwrap().setup.settings.place = None;
    let places = shelf(&get(&world, "/"));
    let place = places.iter().find(|its| its.contains("Weather")).unwrap();
    assert_leads_to(place, "weather");
    assert!(
        place.contains("<img src=\"/preview?"),
        "its sample: {place}"
    );
    let note = "<small>No place chosen. The picture is a sample.</small>";
    assert!(place.contains(note), "{place}");

    // One whose plugin has gone has no picture.
    let world = self::world();
    let mut state = world.state.lock().unwrap();
    state.setup.settings.screens[3].plugin = "gone".to_owned();
    drop(state);
    let places = shelf(&get(&world, "/"));
    assert!(places[3].contains(" disabled"), "{}", places[3]);
    assert!(!places[3].contains("<img"), "{}", places[3]);
    assert!(!places[3].contains("<a "), "{}", places[3]);
}

#[test]
fn a_panel_without_buttons_has_them_on_its_page() {
    let world = world();
    buttons(&world, &[]);
    let page = get(&world, "/");
    let under = between(&page, "id=\"under\"", "</form>");
    assert!(under.contains("name=\"do\" value=\"next\">Next plugin"));
    assert!(under.contains("formaction=\"/code\">All plugins and the code"));
    assert!(!page.contains("on the frame"), "nothing to press there");
    assert!(!page.contains("Let another phone in"), "that is the same");
}

#[test]
fn the_panel_page_says_what_comes() {
    let world = world();
    let says = |title: &str, lead: &str, back| (title.to_owned(), lead.to_owned(), back);
    let weather = "“Weather” is on the panel";
    let today = "“Today” is on the panel";
    let expected = says(weather, "Until 09:00, then “Today”.", false);
    assert_eq!(now(&world), expected);
    let page = get(&world, "/");
    let day = "Today “Weather” from 06:30 to 09:00, “Calendar” from 18:00 to 22:00, the rest of the \
               time “Today”.";
    assert!(page.contains(day), "{page}");
    assert!(page.contains("class=\"strip\""));

    // One that rests or cannot be drawn is passed over.
    let set = |change: &dyn Fn(&mut inkberry::web::site::State)| {
        change(&mut world.state.lock().unwrap());
    };
    show(&world, Page::Screen("today".to_owned()));
    at(&world, "2026-12-29T10:00:00Z");
    let expected = says(today, "Until 18:00, then “Calendar”.", false);
    assert_eq!(now(&world), expected);
    set(&|state| state.setup.settings.screens[1].rests_on = Some(TODAY));
    let next_day = says(today, "Until 06:30 tomorrow, then “Weather”.", false);
    assert_eq!(now(&world), next_day);
    set(&|state| state.setup.settings.screens[1].rests_on = None);
    let slow = problem(Topic::Screen("calendar".to_owned()), Kind::TookTooLong);
    set(&|state| state.problems = vec![slow.clone()]);
    assert_eq!(now(&world), next_day);
    set(&|state| state.problems.clear());
    // Nor does one come that waits for a place, and the day does not name it.
    let place = world.state.lock().unwrap().setup.settings.place.take();
    let zone = place.as_ref().unwrap().time_zone.clone();
    set(&|state| {
        state.setup.settings.time_zone = Some(zone.clone());
        state.setup.settings.screens[1].plugin = "weather".to_owned();
    });
    let page = get(&world, "/");
    assert_eq!(now(&world), says(today, "All day.", false));
    assert!(page.contains("Today “Today” all day."), "{page}");
    assert!(!between(&page, "class=\"strip\"", "<line").contains("Calendar"));
    set(&|state| {
        state.setup.settings.place = place.clone();
        state.setup.settings.screens[1].plugin = "card".to_owned();
    });
    at(&world, "2026-12-29T21:30:00Z");
    assert_eq!(now(&world), next_day);
    set(&|state| state.setup.settings.screens.drain(..2).for_each(drop));
    assert_eq!(now(&world), says(today, "All day.", false));

    // They take turns.
    let world = self::world();
    let turns = |minutes| {
        let mut state = world.state.lock().unwrap();
        state.setup.settings.change_every_minutes = minutes;
    };
    turns(15);
    let lead = "The plugins take turns, every 15 min.";
    assert_eq!(now(&world), says(weather, lead, false));
    world.state.lock().unwrap().setup.settings.screens.pop();
    at(&world, "2026-12-29T10:00:00Z");
    show(&world, Page::Screen("today".to_owned()));
    let lead = "Until 18:00, then the plugins take turns.";
    assert_eq!(now(&world), says(today, lead, false));
}

#[test]
fn the_panel_page_has_the_clock_of_12_hours() {
    let world = world();
    let set = |change: &dyn Fn(&mut Settings)| {
        change(&mut world.state.lock().unwrap().setup.settings);
    };
    set(&|settings| settings.twelve_hours = true);
    assert_eq!(now(&world).1, "Until 9\u{202f}AM, then “Today”.");
    let page = get(&world, "/");
    let day = "Today “Weather” from 6:30\u{202f}AM to 9\u{202f}AM, “Calendar” from 6\u{202f}PM to \
               10\u{202f}PM, the rest of the time “Today”.";
    assert!(page.contains(day), "{page}");
    let hours = |world: &World| {
        let page = get(world, "/");
        let hours = page.split("<text class=\"hour\"").skip(1);
        let hours = hours.map(|its| between(its, ">", "<").to_owned());
        hours.collect::<Vec<_>>()
    };
    let twelve = ["12 AM", "6 AM", "12 PM", "6 PM", "12 AM"];
    assert_eq!(
        hours(&world),
        twelve.map(|its| its.replace(' ', "\u{202f}"))
    );

    // Its words can end with a point, and a sentence has only one.
    set(&|settings| settings.lang = Some("es".to_owned()));
    world.state.lock().unwrap().by_hand = Some(Some(Duration::from_secs(600)));
    set(&|settings| settings.change_every_minutes = 15);
    let lead = "Hasta las 8:25\u{202f}a.\u{202f}m. Después sigue la programación.";
    assert_eq!(now(&world).1, lead);

    set(&|settings| settings.twelve_hours = false);
    assert_eq!(hours(&world), ["00:00", "06:00", "12:00", "18:00", "24:00"]);
}

#[test]
fn a_choice_by_hand_has_an_end() {
    let world = world();
    let says = |title: &str, lead: &str, back| (title.to_owned(), lead.to_owned(), back);
    let by_hand = |minutes: Option<u64>| {
        let end = minutes.map(|minutes| Duration::from_secs(minutes * 60));
        world.state.lock().unwrap().by_hand = Some(end);
    };
    show(&world, Page::Screen("tasks".to_owned()));
    let title = "“Tasks” is on the panel";
    by_hand(Some(10));
    let lead = "Until 08:25, then “Weather” by the schedule.";
    assert_eq!(now(&world), says(title, lead, true));
    by_hand(Some(60));
    let lead = "Until 09:15, then “Today” by the schedule.";
    assert_eq!(now(&world), says(title, lead, true));
    by_hand(None);
    let lead = "You chose it yourself. It stays until you choose another.";
    assert_eq!(now(&world), says(title, lead, true));

    show(&world, Page::Screen("weather".to_owned()));
    by_hand(Some(10));
    let lead = "You chose it yourself. From 08:25 on, the schedule goes on.";
    assert_eq!(now(&world), says("“Weather” is on the panel", lead, true));

    // By the schedule nobody or everybody comes then.
    show(&world, Page::Screen("tasks".to_owned()));
    let lead = "Until 08:25. Then the schedule goes on.";
    let set = |change: &dyn Fn(&mut Settings)| {
        change(&mut world.state.lock().unwrap().setup.settings);
    };
    set(&|settings| settings.change_every_minutes = 15);
    assert_eq!(now(&world), says(title, lead, true));
    set(&|settings| {
        settings.change_every_minutes = 0;
        settings.screens.iter_mut().for_each(|its| its.out = true);
    });
    assert_eq!(now(&world), says(title, lead, true));

    // The page says how long a picture stays that is pressed now.
    let page = get(&world, "/");
    assert!(page.contains("It is on the panel for 10 minutes, then"));
    set(&|settings| settings.by_hand_minutes = 0);
    let page = get(&world, "/");
    assert!(page.contains("It stays on the panel until you choose another."));
}

#[test]
fn home_and_notices_have_their_words() {
    let world = world();
    show(&world, Page::Home);
    let title = "The sign-in code is on the panel";
    let code = {
        let mut auth = world.auth.lock().unwrap();
        let code = auth.code(Duration::ZERO, true, false);
        auth.on_panel(true);
        code
    };
    let (is, how, back) = now(&world);
    assert_eq!((&*is, back), (title, true));
    let expected = "On a phone, point the camera at the square. On a computer, open \
                    inkberry.local:8080 and type the 8 digits. The code is valid until 08:25.";
    assert_eq!(how, expected);
    let page = get(&world, "/");
    assert!(!page.contains(&code) && !page.contains(&code[4..]));
    assert!(shelf(&page).iter().all(|place| !place.contains("gone")));

    world.state.lock().unwrap().door.0 = None;
    let (_, how, _) = now(&world);
    assert!(
        how.contains("The panel is not in your home network"),
        "{how}"
    );
    world.now.lock().unwrap().steady = Duration::from_secs(600);
    let (is, how, _) = now(&world);
    assert_eq!(is, "All plugins are on the panel");
    assert!(!how.contains("08:25"), "{how}");

    let slow = problem(Topic::Screen("tasks".to_owned()), Kind::TookTooLong);
    world.state.lock().unwrap().problems = vec![slow];
    for (notice, title) in [
        (Notice::Broken, "“Tasks” cannot be drawn"),
        (Notice::NoData, "No data have arrived yet"),
        (Notice::NoClock, "The panel does not know the time"),
    ] {
        show(&world, Page::Notice(notice));
        let lead = "The panel goes on by itself as soon as it can.";
        let expected = (title.to_owned(), lead.to_owned(), false);
        assert_eq!(now(&world), expected);
    }

    // Here nothing goes on by itself.
    for (place, calendars, title, to_do) in [
        (true, false, "The panel has no place yet", "Choose a place"),
        (
            false,
            true,
            "No calendar is connected yet",
            "Connect a calendar",
        ),
        (
            true,
            true,
            "A calendar or a place is missing",
            "Connect a calendar",
        ),
    ] {
        show(
            &world,
            Page::Notice(Notice::Unset(Missing { place, calendars })),
        );
        let (is, how, _) = now(&world);
        assert_eq!(is, title);
        assert!(how.starts_with(to_do), "{how}");
    }

    let mut live = world.live.lock().unwrap();
    (live.page, live.status.screen) = (None, None);
    drop(live);
    assert_eq!(now(&world).0, "The first picture will appear soon");
    // Without a clock there is no today.
    world.now.lock().unwrap().wall = None;
    let page = get(&world, "/");
    assert!(!page.contains("class=\"strip\""));
}

/// The new picture is there at once, but nothing says that it is on the panel already.
#[test]
fn while_it_draws_one_line_says_so() {
    let world = world();
    let (reload, blinks) = ("http-equiv=\"refresh\"", "class=\"glass drawing\"");
    let page = get(&world, "/");
    assert!(!page.contains(reload) && !page.contains(blinks));
    let draw = |page| {
        show(&world, page);
        let status = &mut world.live.lock().unwrap().status;
        status.drawing = Some(19);
        status.version = 7;
    };
    let still = "The panel is still drawing: about 19 seconds.";
    for (page, title) in [
        (
            Page::Screen("tasks".to_owned()),
            "“Tasks” will appear in a moment",
        ),
        (Page::Home, "The sign-in code will appear in a moment"),
        (
            Page::Notice(Notice::NoData),
            "A new picture will appear in a moment",
        ),
    ] {
        draw(page);
        let (is, line, _) = now(&world);
        assert_eq!((&*is, &*line), (title, still));
        let page = get(&world, "/");
        assert!(page.contains("<p class=\"lead quiet\" id=\"till\">"));
        assert!(page.contains(blinks) && page.contains("src=\"/picture?7\""));
        assert!(page.contains(&format!("{reload} content=\"19;url=/\"")));
    }
    world.live.lock().unwrap().status.drawing = None;
    let page = get(&world, "/");
    assert!(!page.contains(still) && !page.contains(blinks));
    assert!(page.contains("src=\"/picture?7\""), "the same picture");

    // The code that was just asked for: the panel has not begun.
    let world = self::world();
    let page = get(&world, "/?code=asked");
    assert!(page.contains("<h1>The sign-in code will appear in a moment</h1>"));
    assert!(page.contains("about 10 seconds."));
    assert!(page.contains("src=\"/img/code.svg\""));
    assert!(page.contains(&format!("{reload} content=\"10;url=/\"")));
    show(&world, Page::Home);
    let page = get(&world, "/?code=asked");
    assert!(!page.contains("on its way"), "it is there");
}

/// Not that of the phone, which can be in another time zone.
#[test]
fn a_page_knows_the_time_of_the_panel() {
    let world = world();
    let minute = |address| {
        let page = world.get(address).text();
        let (head, _) = page.split_once("/js/room.js").unwrap();
        let (_, meta) = head.split_once("<meta name=\"minute\" content=\"")?;
        Some(meta.split_once('"').unwrap().0.to_owned())
    };
    let wall = |time: &str| world.now.lock().unwrap().wall = Some(time.parse().unwrap());
    wall("2026-12-29T07:15:30Z");
    for address in ["/", "/plugins", "/settings"] {
        assert_eq!(minute(address).as_deref(), Some("495.5"), "{address}");
    }
    let zone = |zone: Option<&str>| {
        let settings = &mut world.state.lock().unwrap().setup.settings;
        settings.place = None;
        settings.time_zone = zone.map(str::to_owned);
    };
    zone(Some("America/New_York"));
    assert_eq!(minute("/").as_deref(), Some("135.5"));
    zone(None);
    assert_eq!(minute("/").as_deref(), Some("435.5"));
    world.now.lock().unwrap().wall = None;
    assert_eq!(minute("/"), None);
}

#[test]
fn buttons_say_what_they_do() {
    let world = world();
    for labels in [
        &["Next"][..],
        &["Next", "Hours"],
        &["Next", "Hours", "", "Calendar"],
        &["Next", "Hours", "", "Calendar", "Tasks"],
    ] {
        buttons(&world, labels);
        for in_picture in [true, false] {
            let mut state = world.state.lock().unwrap();
            state.setup.settings.labels = in_picture;
            drop(state);
            let page = get(&world, "/");
            let keys = between(&page, "class=\"keys", "</form>");
            assert!(keys.starts_with(&format!(" n{}\"", labels.len())));
            let keys: Vec<_> = keys.split("<button").skip(1).collect();
            assert_eq!(keys.len(), labels.len());
            for ((key, label), name) in keys.iter().zip(labels).zip(["A", "B", "C", "D", "E"]) {
                let word = if label.is_empty() { "not used" } else { label };
                assert!(key.contains(&format!("name=\"button\" value=\"{name}\"")));
                assert!(key.contains(&format!("<b>{name}</b> <span>{word}</span>")));
                assert_eq!(key.contains("key no"), label.is_empty());
            }
        }
    }
    let page = get(&world, "/");
    assert!(page.contains("Buttons A to E work here as on the frame. Hold A for about a second"));
    buttons(&world, &["Next"]);
    let page = get(&world, "/");
    assert!(page.contains("Button A works here as on the frame. Hold it for about a second"));
}

#[test]
fn a_press_is_answered() {
    let world = world();
    let blink = |blinks, blink| {
        let status = &mut world.live.lock().unwrap().status;
        (status.blinks, status.blink) = (blinks, Some(blink));
    };
    blink(4, Blink::Refused);
    let nothing = "Button C does nothing now: “Weather” does not use it.";
    assert_eq!(said(&world, "/?pressed=C&blinks=3"), nothing);
    assert_eq!(said(&world, "/?pressed=C&blinks=4"), "");
    assert_eq!(said(&world, "/?pressed=Z&blinks=3"), "");
    assert_eq!(said(&world, "/?pressed=C"), "");
    assert_eq!(said(&world, "/"), "");
    // The panel may not have taken the press yet.
    let again = "content=\"3;url=/\"";
    assert!(get(&world, "/?pressed=C&blinks=4").contains(again));
    assert!(!get(&world, "/?pressed=C&blinks=3").contains(again));

    blink(5, Blink::Failed);
    let failed = "This did not work. The last picture stays.";
    assert_eq!(said(&world, "/?pressed=B&blinks=4"), failed);

    blink(6, Blink::Refused);
    world.live.lock().unwrap().status.drawing = Some(10);
    let busy = "Not possible now: the panel is still drawing. Press again when it has finished.";
    assert_eq!(said(&world, "/?pressed=C&blinks=5"), busy);
    // Another press is not lost.
    world.state.lock().unwrap().waits = true;
    let waits = "What you pressed last comes right after this picture.";
    assert_eq!(said(&world, "/"), waits);
    world.live.lock().unwrap().status.drawing = None;
    assert_eq!(said(&world, "/"), "");

    show(&world, Page::Home);
    assert_eq!(
        said(&world, "/?pressed=C&blinks=5"),
        "Button C does nothing now."
    );

    // It has its use, but that shows nothing.
    show(&world, Page::Screen("weather".to_owned()));
    let empty = "Button D has nothing to show now.";
    assert_eq!(said(&world, "/?pressed=D&blinks=5"), empty);
}

#[test]
fn the_panel_page_names_the_problems() {
    let world = world();
    let screen = |id: &str| problem(Topic::Screen(id.to_owned()), Kind::TookTooLong);
    let all = [
        problem(Topic::Panel, Kind::Plain),
        screen("weather"),
        screen("tasks"),
        screen("today"),
        problem(Topic::Saving, Kind::Plain),
    ];
    let wrong = |count: usize| {
        world.state.lock().unwrap().problems = all[..count].to_vec();
        let page = get(&world, "/");
        let link = "<a href=\"/settings/problems\">What to do</a>";
        let (_, rest) = page.split_once("class=\"wrong\"")?;
        let its = rest.split_once("</div>").unwrap().0.to_owned();
        assert!(its.contains(link), "{its}");
        Some(its)
    };
    assert_eq!(wrong(0), None);
    let one = wrong(1).unwrap();
    assert!(one.contains("The panel does not draw. <a"), "{one}");
    assert!(!one.contains("<h2>"), "{one}");
    let two = wrong(2).unwrap();
    assert!(two.contains("<h2>Your help is needed</h2>"), "{two}");
    assert_eq!(two.matches("<li>").count(), 2);
    assert!(!two.contains("And "), "{two}");
    // Those of plugins stand first.
    let five = wrong(5).unwrap();
    assert!(five.contains("<li>“Weather”: takes too long to draw.</li>"));
    assert!(five.contains("<li>“Tasks”: takes too long to draw.</li>"));
    assert_eq!(five.matches("<li>").count(), 2);
    assert!(five.contains("And 3 more. <a"), "{five}");
}

/// The other tests see only what a page links to; the script of this one has more imported.
#[test]
fn the_panel_page_stays_light_with_what_it_imports() {
    let world = world();
    let page = world.get("/").text();
    let (before, rest) = page.split_once("<noscript>").unwrap();
    let page = format!("{before}{}", rest.split_once("</noscript>").unwrap().1);
    let files: Vec<_> = page
        .split('"')
        .filter(|text| text.starts_with('/') && (text.contains(".css") || text.contains(".js")))
        .collect();
    assert!(files.iter().any(|file| file.contains("panel.js")));
    let size = |file: &str| {
        let answer = world.get(file);
        assert!(answer.status.is_success(), "{file}");
        answer.body.len()
    };
    let sum = files.iter().map(|file| size(file)).sum::<usize>() + size("/live.js");
    assert!(sum <= 46_080, "{sum} bytes: {files:?}");
}

#[cfg(feature = "scripts")]
#[test]
fn the_sun_shows_another_hour() {
    use std::fs;
    use std::path::Path;

    use rquickjs::{CatchResultExt, Context, Runtime};

    const BROWSER: &str = "const room = {}, addEventListener = () => {};
        const document = {
            body: { dataset: {} }, addEventListener, querySelectorAll: () => [],
            querySelector: q => ({
                '#data': { textContent: DATA }, 'meta[name=clock]': { content: DIAL },
            })[q],
        };";
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("pages/js");
    let files = ["site.js", "day.js", "panel-parts.js"];
    let files = files.map(|file| fs::read_to_string(folder.join(file)).unwrap());
    let world = world();
    let look = |minute: u32| {
        let page = world.get("/").text();
        let data = json!(between(&page, "id=\"data\">", "</script>"));
        let clock = json!(between(&page, "<meta name=\"clock\" content=\"", "\""));
        let ask = format!(
            "(its => [its.id, its.name, its.title, its.line].join('; '))(lookAt({minute}))"
        );
        let script = format!(
            "const DATA = {data}, DIAL = {clock};{BROWSER}{};{ask}",
            files.join("\n")
        );
        let runtime = Runtime::new().unwrap();
        Context::full(&runtime).unwrap().with(|js| {
            let answer = js.eval::<String, _>(script).catch(&js);
            answer.unwrap_or_else(|error| panic!("{error}"))
        })
    };
    assert_eq!(
        look(20 * 60),
        "calendar; Calendar; “Calendar” at 20:00; From 18:00 to 22:00."
    );
    let twelve = |lang: &str, is| {
        let settings = &mut world.state.lock().unwrap().setup.settings;
        (settings.lang, settings.twelve_hours) = (Some(lang.to_owned()), is);
    };
    twelve("en", true);
    assert_eq!(
        look(20 * 60 + 5).replace('\u{202f}', " "),
        "calendar; Calendar; “Calendar” at 8:05 PM; From 6 PM to 10 PM."
    );
    twelve("es", true);
    assert_eq!(
        look(20 * 60).replace('\u{202f}', " "),
        "calendar; Calendar; “Calendar” a las 8 p. m.; De 6 p. m. a 10 p. m."
    );
    twelve("en", false);
    assert_eq!(
        look(12 * 60),
        "today; Today; “Today” at 12:00; Whenever nothing else is scheduled."
    );
    let set = |change: &dyn Fn(&mut Settings)| {
        change(&mut world.state.lock().unwrap().setup.settings);
    };
    // They take turns: nobody knows whose minute it is, and the first gives the picture.
    set(&|settings| settings.change_every_minutes = 15);
    assert_eq!(
        look(7 * 60),
        "weather; ; “Weather”, “Today”, “Tasks” at 07:00; The plugins take turns, every 15 min."
    );
    set(&|settings| {
        settings.change_every_minutes = 0;
        settings.screens.iter_mut().for_each(|its| its.out = true);
    });
    assert_eq!(
        look(12 * 60),
        "; ; Nothing new at 12:00; The last picture stays."
    );
}

#[test]
fn the_panel_says_who_has_it() {
    let world = world();
    let note = open_beside(Path::new(""), "note").unwrap();
    let screen = Screen {
        id: "note".to_owned(),
        plugin: "note".to_owned(),
        ..Screen::default()
    };
    let mut state = world.state.lock().unwrap();
    let manifest = note.manifest.clone();
    state.setup.plugins.insert("note".to_owned(), manifest);
    Arc::make_mut(&mut state.plugins).insert("note".to_owned(), Arc::new(note));
    state.setup.settings.screens.push(screen);
    drop(state);
    // Without a message there is nothing to show.
    let places = shelf(&get(&world, "/"));
    assert_leads_to(&places[4], "note");
    assert!(places[4].contains("Nothing in it yet"), "{}", places[4]);
    assert!(places[4].contains("The picture is a sample"));

    let message = json!({ "text": "Soup", "sent": "2026-12-29T07:15:00Z", "until": null });
    let until = "2026-12-29T08:15:00Z".parse().unwrap();
    let mut state = world.state.lock().unwrap();
    state.states = [(
        "note".to_owned(),
        [("message".to_owned(), message)].into_iter().collect(),
    )]
    .into();
    state.taken_over = Some(("note".to_owned(), until));
    // A choice by hand below it does not count.
    state.by_hand = Some(Some(Duration::from_secs(600)));
    drop(state);
    show(&world, Page::Screen("note".to_owned()));
    let places = shelf(&get(&world, "/"));
    assert!(places[4].contains("name=\"show\" value=\"note\""));
    assert!(!places[4].contains(" disabled") && !places[4].contains("<a "));
    let says = |lead: &str, back| ("“Note” is on the panel".to_owned(), lead.to_owned(), back);
    let lead =
        "Until 09:15, or until someone presses “Got it” on the frame. Then the schedule goes on.";
    assert_eq!(now(&world), says(lead, true));
    buttons(&world, &[]);
    assert_eq!(
        now(&world),
        says("Until 09:15. Then the schedule goes on.", true)
    );
    buttons(&world, &["Next", "Got it"]);

    // While Home lies over it, that is what is said.
    show(&world, Page::Home);
    assert!(!now(&world).0.contains("Note"));

    show(&world, Page::Screen("today".to_owned()));
    assert!(now(&world).1.starts_with("Until 08:25"), "chosen by hand");
    let mut state = world.state.lock().unwrap();
    (state.taken_over, state.by_hand) = (None, None);
    drop(state);
    assert!(!now(&world).2, "the list");
}

#[test]
fn without_the_panel_the_page_says_what_to_do() {
    let world = world();
    lose_panel(&world, Kind::Taken);
    {
        let mut state = world.state.lock().unwrap();
        let slow = problem(Topic::Screen("tasks".to_owned()), Kind::TookTooLong);
        state.problems.push(slow);
        state.setup.settings.place = None;
        let live = &mut *world.live.lock().unwrap();
        (live.page, live.status.screen) = (None, None);
    }
    for labels in [&["Next", "Hours", "", "Calendar"][..], &[]] {
        buttons(&world, labels);
        for address in ["/", "/?code=asked"] {
            let (title, lead, back) = {
                let page = get(&world, address);
                let now = between(&page, "id=\"now\"", "</div>");
                let back = between(now, "id=\"back\"", ">");
                (
                    between(now, "<h1>", "</h1>").to_owned(),
                    between(now, "id=\"till\">", "</p>").to_owned(),
                    !back.contains("hidden"),
                )
            };
            assert_eq!(title, "The panel cannot be reached");
            assert!(lead.starts_with("Another program uses the panel, or"));
            assert!(lead.contains("switched off on the small computer. Stop the"));
            assert!(!back);
        }
        let page = get(&world, "/");
        assert!(page.contains("src=\"/picture?0\""));
        for gone in [
            "/code",
            "Draw it again",
            "name=\"do\" value=\"next\"",
            "data-key",
        ] {
            assert!(!page.contains(gone), "{gone}");
        }
        assert!(!page.contains("on the frame"));
        let stays = between(&page, "id=\"stays\">", "</p>");
        assert_eq!(stays, "This works again as soon as the panel answers.");
        // The title says it already.
        let wrong = between(&page, "class=\"wrong\"", "</div>");
        assert!(
            wrong.contains("“Tasks”: takes too long to draw."),
            "{wrong}"
        );
        assert!(!wrong.contains("cannot be reached"), "{wrong}");

        // One that waits for a place can get it now as well.
        let places = shelf(&page);
        assert_leads_to(&places[0], "weather");
        for place in &places[1..4] {
            assert!(place.contains(" disabled"), "{place}");
        }
        assert!(places[1].contains("src=\"/tiles/calendar\""));
        assert!(!places[1].contains("Cannot be shown now"), "it can");
        assert!(places[3].contains("Cannot be shown now"));
    }
    assert!(world.get("/").text().contains("\"lacks_panel\":true"));
    world.state.lock().unwrap().problems.clear();
    assert!(world.get("/").text().contains("\"lacks_panel\":false"));
}

/// Nothing offers what cannot happen.
#[test]
fn without_the_panel_no_page_shows_something_on_it() {
    let world = world();
    let get = |address: &str| world.get(address).text().replace("&#x2f;", "/");
    for (address, offer) in [
        ("/plugins/today", "form=\"show\""),
        ("/plugins/today/added", "name=\"show\""),
        ("/settings/phones", "action=\"/code\""),
    ] {
        world.state.lock().unwrap().problems.clear();
        let page = get(address);
        assert!(page.contains(offer), "{address}: {page}");
        lose_panel(&world, Kind::NotFound);
        let page = get(address);
        assert!(!page.contains(offer), "{address}: {page}");
    }
    let phones = get("/settings/phones");
    assert!(phones.contains("no new phone can sign in now"), "{phones}");
    assert_eq!(world.get("/setup/done").header(LOCATION), "/");

    world.state.lock().unwrap().setup.settings.screens.clear();
    let page = get("/");
    assert!(page.contains("No plugins yet"), "{page}");
    assert!(page.contains("The panel is not found. <a href=\"/settings/problems\">"));
    assert!(!page.contains("code.svg"), "{page}");
}
