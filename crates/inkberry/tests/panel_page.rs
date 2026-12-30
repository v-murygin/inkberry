//! The page of the panel: what hangs there, what comes next and what one can press.

#[path = "common/site.rs"]
mod common;

use std::time::Duration;

use inkberry::problems::{Cause, Kind, Problem, Topic};
use inkberry_core::app::{Blink, Feed, Notice, Page};
use inkberry_core::settings::{Hours, Settings};
use jiff::civil::{Date, date, time};

use common::{World, setup};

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

    // One whose plugin has gone has no picture.
    let world = self::world();
    let mut state = world.state.lock().unwrap();
    state.setup.settings.screens[3].plugin = "gone".to_owned();
    drop(state);
    let places = shelf(&get(&world, "/"));
    assert!(places[3].contains(" disabled"), "{}", places[3]);
    assert!(!places[3].contains("<img"), "{}", places[3]);
}

#[test]
fn a_panel_without_buttons_has_them_on_its_page() {
    let world = world();
    buttons(&world, &[]);
    let page = get(&world, "/");
    let under = between(&page, "id=\"under\"", "</form>");
    assert!(under.contains("name=\"do\" value=\"next\">Next plugin"));
    assert!(under.contains("formaction=\"/code\">All plugins and the code"));
    assert!(page.contains("This panel has no buttons."));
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
    let lead = "You chose it yourself. It stays until another choice.";
    assert_eq!(now(&world), says(title, lead, true));

    show(&world, Page::Screen("weather".to_owned()));
    by_hand(Some(10));
    let lead = "You chose it yourself. From 08:25 on it goes by the schedule.";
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
    assert!(page.contains("It stays on the panel until another choice."));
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
                    inkberry.local:8080 and type the 8 digits. The code counts until 08:25.";
    assert_eq!(how, expected);
    let page = get(&world, "/");
    assert!(!page.contains(&code) && !page.contains(&code[4..]));
    assert!(shelf(&page).iter().all(|place| !place.contains("gone")));

    world.state.lock().unwrap().door.0 = None;
    let (_, how, _) = now(&world);
    assert!(how.contains("The panel is not in the network"), "{how}");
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
        let lead = "It goes on by itself as soon as it can.";
        let expected = (title.to_owned(), lead.to_owned(), false);
        assert_eq!(now(&world), expected);
    }

    let mut live = world.live.lock().unwrap();
    (live.page, live.status.screen) = (None, None);
    drop(live);
    assert_eq!(now(&world).0, "The first picture is on its way");
    // Without a clock there is no today.
    world.now.lock().unwrap().wall = None;
    let page = get(&world, "/");
    assert!(!page.contains("class=\"strip\""));
}

#[test]
fn while_it_draws_the_page_says_how_long() {
    let world = world();
    let reload = "http-equiv=\"refresh\"";
    let page = get(&world, "/");
    assert!(!page.contains(reload) && !page.contains("data-draw"));
    let draw = |page| {
        show(&world, page);
        world.live.lock().unwrap().status.drawing = Some(19);
        get(&world, "/")
    };
    let page = draw(Page::Screen("tasks".to_owned()));
    assert!(page.contains("<h1>The panel is drawing “Tasks”</h1>"));
    assert!(page.contains("This takes about 19 seconds. The panel blinks, and that is normal."));
    assert!(page.contains("data-draw=\"19\""));
    assert!(page.contains(&format!("{reload} content=\"19;url=/\"")));
    assert!(page.contains("src=\"/tiles/tasks\" width=\"800\" height=\"480\" alt=\"Picture of “T"));
    let page = draw(Page::Home);
    assert!(page.contains("<h1>The panel is drawing the sign-in code</h1>"));
    assert!(page.contains("src=\"/img/code.svg\""));
    let page = draw(Page::Notice(Notice::NoData));
    assert!(page.contains("<h1>The panel is drawing</h1>"));

    // The code that was just asked for: the panel has not begun.
    let world = self::world();
    let page = get(&world, "/?code=asked");
    assert!(page.contains("<h1>The panel is drawing the sign-in code</h1>"));
    assert!(page.contains("This takes about 10 seconds."));
    assert!(page.contains(&format!("{reload} content=\"10;url=/\"")));
    show(&world, Page::Home);
    let page = get(&world, "/?code=asked");
    assert!(!page.contains("The panel is drawing"), "it is there");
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
    let nothing = "Button C does nothing now: “Weather” has no use for it.";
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
    world.live.lock().unwrap().status.drawing = None;

    show(&world, Page::Home);
    assert_eq!(
        said(&world, "/?pressed=C&blinks=5"),
        "Button C does nothing now."
    );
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
            querySelector: q => q === '#data' ? { textContent: DATA } : null,
        };";
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("pages/js");
    let files = ["site.js", "day.js", "panel-parts.js"];
    let files = files.map(|file| fs::read_to_string(folder.join(file)).unwrap());
    let world = world();
    let look = |minute: u32| {
        let page = world.get("/").text();
        let (_, data) = page.split_once("id=\"data\">").unwrap();
        let data = data.split_once("</script>").unwrap().0;
        let data = serde_json::to_string(data).unwrap();
        let ask = format!(
            "(its => [its.id, its.name, its.title, its.line].join('; '))(lookAt({minute}))"
        );
        let script = format!("const DATA = {data};{BROWSER}{};{ask}", files.join("\n"));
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
