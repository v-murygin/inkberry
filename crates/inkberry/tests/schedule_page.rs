//! The page of the schedule: a week of sheets, the hours of each plugin and what counts at once.

#[path = "common/site.rs"]
mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use axum::http::header::LOCATION;
use inkberry::web::pages::form::{Form, read};
use inkberry_core::change::{Change, Refusal};
use inkberry_core::settings::{Hours, Screen, Weekday};
use jiff::civil::{Date, date, time};
use serde_json::Value;

use common::{Answer, Call, World, setup};

/// A Tuesday, the day of the tests' board. It is 08:15 there.
const TODAY: Date = date(2026, 12, 29);
const WORK: [Weekday; 5] = [
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
];

/// Named after its id.
fn screen(id: &str, when: Option<Hours>) -> Screen {
    let mut screen = setup().settings.screens[1].clone();
    let (first, rest) = id.split_at(1);
    screen.id = id.to_owned();
    screen.name = Some(first.to_uppercase() + rest);
    screen.when = when;
    screen
}

fn hours(days: &[Weekday], from: (i8, i8), to: (i8, i8)) -> Option<Hours> {
    Some(Hours {
        days: days.to_vec(),
        from: time(from.0, from.1, 0, 0),
        to: time(to.0, to.1, 0, 0),
    })
}

/// Calendar in the evening, Weather on the mornings of work days, else Today. Nothing is left for Tasks.
fn sample() -> Vec<Screen> {
    vec![
        screen("calendar", hours(&[], (18, 0), (22, 0))),
        screen("weather", hours(&WORK, (6, 30), (9, 0))),
        screen("today", None),
        screen("tasks", None),
    ]
}

fn world(screens: Vec<Screen>) -> World {
    let mut setup = setup();
    setup.settings.screens = screens;
    World::new(setup)
}

fn change(world: &World, change: impl Fn(&mut inkberry_core::settings::Settings)) {
    change(&mut world.state.lock().unwrap().setup.settings);
}

/// What stands between two marks.
fn cut<'a>(page: &'a str, from: &str, to: &str) -> &'a str {
    let (_, rest) = page
        .split_once(from)
        .unwrap_or_else(|| panic!("no {from} in {page}"));
    rest.split_once(to).unwrap_or((rest, "")).0
}

fn row<'a>(page: &'a str, id: &str) -> &'a str {
    cut(page, &format!("<li id=\"w-{id}\""), "</li>")
}

/// The ids of the rows: those of the schedule, and those that are not in it.
fn rows(page: &str) -> [Vec<&str>; 2] {
    let lists = cut(page, "<div class=\"lists\">", "<div class=\"rules");
    let (here, outs) = lists.split_once("<div class=\"outs\"").unwrap();
    [here, outs].map(|list| {
        let ids = list.split("<li id=\"w-").skip(1);
        ids.map(|rest| rest.split_once('"').unwrap().0).collect()
    })
}

/// The classes of what hangs on the wall on this day.
fn wall(page: &str, day: &str) -> Vec<String> {
    let wall = cut(page, "id=\"wall\"", "<div class=\"grips\"");
    let day = cut(wall, &format!("data-day=\"{day}\">"), "</div>");
    let classes = day.split("class=\"").skip(1);
    let classes = classes.map(|rest| rest.split_once('"').unwrap().0);
    classes.map(str::to_owned).collect()
}

fn sentence<'a>(page: &'a str, day: &str) -> &'a str {
    let day = cut(
        cut(page, "<div class=\"sum", "</div>"),
        &format!("data-day=\"{day}\""),
        "</p>",
    );
    day.split_once('>').unwrap().1
}

/// The part of a row that says why it does not come, if it is seen.
fn lot<'a>(row: &'a str, kind: &str) -> Option<&'a str> {
    let part = cut(row, &format!("data-lot=\"{kind}\""), "</div>");
    let (attributes, part) = part.split_once('>').unwrap();
    (!attributes.contains("hidden")).then_some(part)
}

fn button<'a>(page: &'a str, name: &str, id: &str) -> &'a str {
    let button = format!("name=\"{name}\" value=\"{id}\"");
    let (before, after) = page
        .split_once(&button)
        .unwrap_or_else(|| panic!("no {button}"));
    let begin = before.rfind('<').unwrap();
    &page[begin..before.len() + button.len() + after.find("</button>").unwrap()]
}

/// What a browser sends of the page's form, with one button if there is one.
fn filled(page: &str, button: &str) -> String {
    let form = cut(page, "<form id=\"edit\"", "</form>");
    let mut fields = form_urlencoded::Serializer::new(String::new());
    for tag in form.split('<').skip(1) {
        let tag = tag.split_once('>').unwrap().0;
        let value = |name: &str| {
            let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
            Some(rest.split_once('"')?.0)
        };
        let is_open = ["type=\"radio\"", "type=\"checkbox\""]
            .iter()
            .any(|kind| tag.contains(kind))
            && !tag.contains(" checked");
        if tag.starts_with("input ") && !is_open {
            fields.append_pair(value("name").unwrap(), value("value").unwrap());
        }
    }
    let select = cut(form, "<select", "</select>");
    let chosen = select
        .split("<option ")
        .find(|option| option.contains(" selected"));
    let chosen = cut(chosen.expect("one is chosen"), "value=\"", "\"");
    fields.append_pair("by_hand_minutes", chosen);
    format!("{}{button}", fields.finish())
}

/// Sends a form as the keeper would take it.
fn save(world: &World, form: &str) -> Result<(), Refusal> {
    let state = world.state.lock().unwrap().clone();
    let edit = read(&Form::parse(form.as_bytes()), &state, Some(TODAY))?;
    let settings = edit.apply(&state.setup, &common::langs(), &["calendar"])?;
    world.state.lock().unwrap().setup.settings = settings;
    Ok(())
}

fn ids(world: &World) -> Vec<String> {
    let state = world.state.lock().unwrap();
    let screens = state.setup.settings.screens.iter();
    screens.map(|its| its.id.clone()).collect()
}

/// The form that comes again.
fn refused(world: &World, refusal: Refusal, form: &str) -> Answer {
    *world.saved.lock().unwrap() = Err(refusal);
    world.post("/change", form)
}

#[test]
fn a_week_of_sheets() {
    let world = world(sample());
    let page = world.get("/schedule").text();
    let days = cut(&page, "id=\"week\"", "</fieldset>");
    let names: Vec<_> = days.split("id=\"").skip(1).map(|day| &day[..3]).collect();
    assert_eq!(names, ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]);
    assert!(cut(days, "id=\"tue\"", "</label>").contains(" checked><span data-is=\"today\">Tue"));
    // Its sentence and its sheets.
    assert_eq!(page.matches("class=\"here\" data-day=").count(), 2);
    assert_eq!(page.matches("class=\"here\" data-day=\"tue\"").count(), 2);

    let colour = inkberry::web::pages::words::sheet("card");
    let base = format!("sheet {colour} base");
    let (sheet, on) = (format!("sheet {colour}"), format!("sheet {colour} on"));
    // Weather is on the panel now, so it is in the hand.
    let morning = ["paper a6 a_30 b9", "word a6 a_30 b9"];
    let evening = ["paper a18 b22", "word a18 b22"];
    let mut tuesday = vec![&*base, "paper a0 b24", "word a9 b18", &on];
    tuesday.extend(morning);
    tuesday.push(&sheet);
    tuesday.extend(evening);
    assert_eq!(wall(&page, "tue"), tuesday);
    let mut saturday = vec![&*base, "paper a0 b24", "word a0 b18", &sheet];
    saturday.extend(evening);
    assert_eq!(wall(&page, "sat"), saturday);
    assert!(cut(&page, "class=\"now ", "</p>").contains("<time>08:15</time>"));
    let scale = cut(&page, "<div class=\"hours\"", "</div>");
    assert!(scale.contains("<span class=\"a6\">") && scale.contains("<span class=\"a9\" hidden>"));
    assert!(cut(&page, "class=\"picked slip\"", "</p>").contains("<b>Weather</b>"));

    // A night stands on both days, on this week's Saturday and on Sunday.
    change(&world, |settings| {
        settings.screens = vec![screen("photos", hours(&[Weekday::Sat], (22, 0), (6, 30)))];
    });
    let page = world.get("/schedule").text();
    assert_eq!(
        wall(&page, "sat"),
        ["empty a0 b22", &sheet, "paper a22 b24", "word a22 b24"]
    );
    assert_eq!(
        wall(&page, "sun"),
        [
            "empty a6 a_30 b24",
            &sheet,
            "paper a0 b6 b_30",
            "word a0 b6 b_30"
        ]
    );
    assert!(cut(&page, "class=\"empty", "</span>").contains("The last picture stays"));
    assert!(page.contains("<p class=\"picked slip\" hidden>"));

    // Taking turns, one stands below the other.
    change(&world, |settings| {
        settings.screens = sample()[2..].to_vec();
        settings.change_every_minutes = 30;
    });
    let page = world.get("/schedule").text();
    let turns = |nth| format!("paper turn a0 b24 n2 i{nth}");
    assert_eq!(wall(&page, "wed"), [&*sheet, &turns(0), &sheet, &turns(1)]);

    // Who rests today is missing today only.
    change(&world, |settings| {
        settings.screens = sample();
        settings.change_every_minutes = 0;
        settings.screens[1].rests_on = Some(TODAY);
    });
    let page = world.get("/schedule").text();
    let mornings = |day| wall(&page, day).contains(&morning[0].to_owned());
    assert_eq!(
        ["mon", "tue", "wed"].map(mornings),
        [true, false, true],
        "Monday is the next one"
    );
}

#[test]
fn every_day_in_a_sentence() {
    let world = world(sample());
    let page = world.get("/schedule").text();
    assert_eq!(
        sentence(&page, "tue"),
        "On Tuesdays “Weather” from 06:30 to 09:00, “Calendar” from 18:00 to 22:00, the rest of \
         the time “Today”."
    );
    assert_eq!(
        sentence(&page, "sun"),
        "On Sundays “Calendar” from 18:00 to 22:00, the rest of the time “Today”."
    );
    // While someone rests, today is not like other Tuesdays.
    change(&world, |settings| {
        settings.lang = Some("ru".to_owned());
        settings.screens[1].rests_on = Some(TODAY);
    });
    let page = world.get("/schedule").text();
    assert_eq!(
        sentence(&page, "tue"),
        "Сегодня с 18:00 до 22:00 «Calendar», в остальное время «Today»."
    );
    assert_eq!(
        sentence(&page, "wed"),
        "По средам с 06:30 до 09:00 «Weather», с 18:00 до 22:00 «Calendar», в остальное время \
         «Today»."
    );
    change(&world, |settings| {
        settings.lang = None;
        settings.screens = vec![screen("photos", hours(&[], (22, 0), (6, 30)))];
    });
    let page = world.get("/schedule").text();
    assert_eq!(
        sentence(&page, "fri"),
        "On Fridays “Photos” from 22:00 to 06:30. The rest of the time the last picture stays."
    );
    change(&world, |settings| {
        settings.screens = sample()[2..3].to_vec()
    });
    assert_eq!(
        sentence(&world.get("/schedule").text(), "tue"),
        "On Tuesdays “Today” all day."
    );
    change(&world, |settings| settings.screens[0].out = true);
    assert_eq!(
        sentence(&world.get("/schedule").text(), "mon"),
        "On Mondays the panel changes nothing by itself."
    );
}

#[test]
fn a_row_says_why_a_plugin_never_comes() {
    let world = world(sample());
    let page = world.get("/schedule").text();
    let [here, outs] = rows(&page);
    assert_eq!(here, ["calendar", "weather", "today"]);
    assert_eq!(outs, ["tasks"]);
    let tasks = row(&page, "tasks");
    let taken = lot(tasks, "taken").unwrap();
    assert!(
        taken.contains("“Today” takes up all the free time."),
        "{taken}"
    );
    assert!(taken.contains("Give it hours of its own") && taken.contains("Show this one instead"));
    assert!(
        [lot(tasks, "back"), lot(tasks, "rest")]
            .iter()
            .all(Option::is_none)
    );
    assert!(row(&page, "weather").contains("06:30–09:00, on weekdays</small>"));
    let is_quiet = |id| {
        let kinds = ["taken", "back", "rest"].iter();
        kinds
            .map(|kind| lot(row(&page, id), kind))
            .all(|lot| lot.is_none())
    };
    assert!(is_quiet("weather") && is_quiet("today"));

    // One with hours of its own that stands too low needs only another place.
    change(&world, |settings| settings.screens.swap(1, 2));
    let page = world.get("/schedule").text();
    assert_eq!(
        rows(&page),
        [vec!["calendar", "today"], vec!["weather", "tasks"]]
    );
    let weather = row(&page, "weather");
    assert!(weather.contains("06:30–09:00, on weekdays</small>"));
    for button in ["&give=weather", "&instead=weather"] {
        let world = self::world(world.state.lock().unwrap().setup.settings.screens.clone());
        save(&world, &filled(&page, button)).unwrap();
        let screens = world.state.lock().unwrap().setup.settings.screens.clone();
        assert_eq!(screens[1], sample()[1], "{button}");
    }

    // While they take turns nobody is in the way.
    change(&world, |settings| settings.change_every_minutes = 30);
    let page = world.get("/schedule").text();
    assert_eq!(rows(&page)[1], Vec::<&str>::new());
    assert!(page.contains("<div class=\"outs\" hidden>"));

    change(&world, |settings| {
        settings.change_every_minutes = 0;
        settings.screens = sample();
        settings.screens[0].out = true;
    });
    let page = world.get("/schedule").text();
    assert_eq!(
        rows(&page),
        [vec!["weather", "today"], vec!["calendar", "tasks"]]
    );
    let calendar = row(&page, "calendar");
    let back = lot(calendar, "back").unwrap();
    assert!(back.contains("Its hours and settings are kept."));
    assert!(button(back, "back", "calendar").contains("Put back into the schedule"));
    assert!(calendar.contains("18:00–22:00, every day</small>"));
    // Hours cannot be changed there, but they are sent as they were.
    assert!(calendar.contains("<div data-hours hidden>"));
}

#[test]
fn the_schedule_can_be_changed() {
    let world = world(sample());
    let page = world.get("/schedule").text();
    // Saved as it is, nothing changes.
    let before = world.state.lock().unwrap().setup.settings.clone();
    save(&world, &filled(&page, "")).unwrap();
    assert_eq!(world.state.lock().unwrap().setup.settings, before);

    let form = filled(&page, "")
        .replace("from.weather=06%3A30", "from.weather=7")
        .replace("turns=0", "turns=1")
        .replace("by_hand_minutes=10", "by_hand_minutes=60");
    let answer = world.post("/change", &form);
    assert_eq!(answer.status, StatusCode::SEE_OTHER);
    assert_eq!(answer.header(LOCATION), "/schedule?saved");
    let calls = world.calls();
    let [Call::Change(edit)] = &calls[..] else {
        panic!("{calls:?}")
    };
    let Change::Schedule {
        order,
        when,
        change_every_minutes,
        by_hand_minutes,
    } = &edit.change
    else {
        panic!("{edit:?}")
    };
    assert_eq!(order, &["calendar", "weather", "today", "tasks"]);
    let weather = when["weather"].as_ref().unwrap();
    assert_eq!(
        (weather.from, &weather.days[..]),
        (time(7, 0, 0, 0), &WORK[..])
    );
    assert_eq!(when["today"], None);
    assert_eq!((*change_every_minutes, *by_hand_minutes), (30, 60));

    // The arrows, without script.
    assert!(button(&page, "up", "calendar").contains(" disabled"));
    assert!(!button(&page, "up", "weather").contains(" disabled"));
    assert!(button(&page, "down", "today").contains(" disabled"));
    save(&world, &filled(&page, "&up=weather")).unwrap();
    assert_eq!(ids(&world), ["weather", "calendar", "today", "tasks"]);

    let page = world.get("/schedule").text();
    save(&world, &filled(&page, "&instead=tasks")).unwrap();
    assert_eq!(ids(&world), ["weather", "calendar", "tasks", "today"]);
    let page = world.get("/schedule").text();
    save(&world, &filled(&page, "&give=today")).unwrap();
    assert_eq!(ids(&world), ["weather", "calendar", "today", "tasks"]);
    let today = world.state.lock().unwrap().setup.settings.screens[2].clone();
    assert_eq!(today.when, hours(&[], (12, 0), (14, 0)));
    assert_eq!(rows(&world.get("/schedule").text())[1], Vec::<&str>::new());
}

#[test]
fn the_schedule_has_the_clock_of_12_hours() {
    let world = world(sample());
    let set = |lang: &str, twelve_hours| {
        change(&world, |settings| {
            settings.lang = Some(lang.to_owned());
            settings.twelve_hours = twelve_hours;
        });
        world.get("/schedule").text().replace('\u{202f}', " ")
    };
    let scale = |page: &str| {
        let scale = cut(page, "<div class=\"hours\"", "</div>").split("</span>");
        let hours = scale.filter_map(|its| Some(its.rsplit_once('>')?.1.to_owned()));
        hours.collect::<Vec<_>>()
    };
    let page = set("en", false);
    let hours = "00:00 03:00 06:00 09:00 12:00 15:00 18:00 21:00 24:00";
    assert_eq!(scale(&page).join(" "), hours);
    // Cut off after five letters, "6:30 PM" would be read as half past six in the morning.
    let field = "inputmode=\"numeric\" autocomplete=\"off\" maxlength=\"12\" class=\"clock\" \
                 name=\"from.weather\" value=\"06:30\"";
    assert!(page.contains(field), "{page}");

    let page = set("en", true);
    let hours = [
        "12 AM", "3 AM", "6 AM", "9 AM", "12 PM", "3 PM", "6 PM", "9 PM", "12 AM",
    ];
    assert_eq!(scale(&page), hours);
    assert!(cut(&page, "class=\"now ", "</p>").contains("<time>8:15 AM</time>"));
    assert_eq!(
        sentence(&page, "tue"),
        "On Tuesdays “Weather” from 6:30 AM to 9 AM, “Calendar” from 6 PM to 10 PM, the rest of \
         the time “Today”."
    );
    let weather = row(&page, "weather");
    assert!(weather.contains("6:30 AM–9 AM, on weekdays</small>"));
    // The keys for numbers have no letters.
    let field = "inputmode=\"text\" autocomplete=\"off\" maxlength=\"12\" class=\"clock\" \
                 name=\"from.weather\" value=\"6:30 AM\"";
    assert!(weather.contains(field), "{weather}");
    let example = "There is no such time. Write it like this: 6:30 AM.";
    assert!(weather.contains(example), "{weather}");
    // One that gets hours without script has them in the same way when its form comes again.
    let form = filled(&page, "&give=tasks").replace("&seen=", "&seen=1");
    let again = refused(&world, Refusal::Changed, &form).text();
    let again = again.replace('\u{202f}', " ");
    assert!(row(&again, "tasks").contains("name=\"from.tasks\" value=\"12 PM\""));
    let mini = cut(&again, "class=\"edit mini set\"", "<div class=\"sky\"");
    assert_eq!(scale(mini), ["12", "6", "12", "6", "12"]);

    // The wider time hides an hour that is further away.
    world.now.lock().unwrap().wall = Some("2026-12-29T06:40:00Z".parse().unwrap());
    for (twelve_hours, hides) in [(false, false), (true, true)] {
        let page = set("en", twelve_hours);
        let six = page.contains("<span class=\"a6\" hidden>");
        assert_eq!(six, hides, "{page}");
    }

    // Saved as it is, nothing changes.
    for lang in common::langs() {
        set(lang, true);
        let page = world.get("/schedule").text();
        let before = world.state.lock().unwrap().setup.settings.clone();
        save(&world, &filled(&page, "")).unwrap();
        assert_eq!(world.state.lock().unwrap().setup.settings, before, "{lang}");
    }
}

/// Otherwise its hours would stand below the one that is always on when it comes back.
#[test]
fn one_that_is_out_keeps_its_place() {
    let world = world(sample());
    change(&world, |settings| settings.screens[1].out = true);
    let page = world.get("/schedule").text();
    assert_eq!(
        rows(&page),
        [vec!["calendar", "today"], vec!["weather", "tasks"]]
    );
    save(&world, &filled(&page, "&by_hand_minutes=30")).unwrap();
    assert_eq!(ids(&world), ["calendar", "weather", "today", "tasks"]);
    // The arrow passes over it.
    let page = world.get("/schedule").text();
    save(&world, &filled(&page, "&down=calendar")).unwrap();
    assert_eq!(ids(&world), ["today", "weather", "calendar", "tasks"]);
}

#[test]
fn leaving_out_asks_first() {
    let mut world = world(sample());
    let page = world.get("/schedule").text();
    let weather = row(&page, "weather");
    let (rest, out) = (
        button(weather, "rest", "weather"),
        button(weather, "out", "weather"),
    );
    assert!(rest.contains("form=\"now\"") && rest.ends_with(">Leave out today"));
    assert!(out.contains("form=\"now\"") && out.ends_with(">Take out of the schedule"));
    let data: Value = serde_json::from_str(cut(&page, "id=\"data\">", "</script>")).unwrap();
    let texts = &data["texts"]["schedule"];
    assert_eq!(texts["rest_ask"], "{{name}}: leave out today?");
    assert_eq!(texts["out_ask"], "{{name}}: take out of the schedule?");
    assert!(texts["rest_text"].is_string() && texts["out_text"].is_string());
    assert!(page.contains("id=\"ask\" popover role=\"alertdialog\""));
    assert!(
        !weather.contains("popovertarget=\"ask\""),
        "without script it counts at once"
    );

    // Without script the small form sends them.
    let small = cut(&page, "<form id=\"now\"", "</form>");
    assert!(small.contains("name=\"change\" value=\"now\""));
    let seen = cut(small, "name=\"seen\" value=\"", "\"");
    let now = |button: &str, id: &str| {
        save(&world, &format!("change=now&seen={seen}&{button}={id}")).unwrap();
        let settings = world.state.lock().unwrap().setup.settings.clone();
        let mut screens = settings.screens.into_iter();
        let screen = screens.find(|its| its.id == id).unwrap();
        (screen.rests_on, screen.out)
    };
    assert_eq!(now("rest", "weather"), (Some(TODAY), false));
    let page = world.get("/schedule").text();
    let weather = row(&page, "weather");
    let resting = lot(weather, "rest").unwrap();
    assert!(resting.contains("until midnight"));
    assert!(button(resting, "wake", "weather").contains("Bring back"));
    assert!(weather.contains("Not shown today</small>"));
    assert!(weather.contains("<div data-today hidden>"));
    assert_eq!(now("wake", "weather"), (None, false));
    assert_eq!(now("out", "weather"), (None, true));
    assert_eq!(now("back", "weather"), (None, false));

    // Weather comes on work days, and this is a Tuesday.
    let page = world.get("/schedule").text();
    assert!(row(&page, "weather").contains("<div data-today>"));
    change(&world, |settings| {
        settings.screens[1].when = hours(&[Weekday::Sat], (6, 30), (9, 0));
    });
    let page = world.get("/schedule").text();
    assert!(row(&page, "weather").contains("<div data-today hidden>"));

    // Without a clock there is no today.
    world.now.lock().unwrap().wall = None;
    world.state.lock().unwrap().clock = false;
    let page = world.get("/schedule").text();
    assert!(row(&page, "calendar").contains("<div data-today hidden>"));
    assert!(!page.contains("data-is=") && page.contains("<p class=\"now\" hidden>"));
    assert!(page.contains("id=\"mon\" value=\"mon\" aria-label=\"Monday\" checked"));
    assert_eq!(wall(&page, "sat").len(), wall(&page, "sun").len() + 3);

    // The answer to a button of the small form, when the card is full, sends it again and not the
    // schedule.
    world.kind = "text/html".to_owned();
    let page = refused(
        &world,
        Refusal::NotSaved(String::new()),
        "change=now&seen=7&out=weather",
    );
    let again = page.text();
    let again = cut(&again, "<form id=\"edit\"", "</form>");
    assert!(again.contains("name=\"out\" value=\"weather\""), "{again}");
    assert!(!again.contains("name=\"order\""));
}

#[test]
fn a_dialog_keeps_the_open_changes() {
    for off in [false, true] {
        let world = world(sample());
        let page = world.get("/schedule").text();
        let seen = cut(
            cut(&page, "<form id=\"now\"", "</form>"),
            "name=\"seen\" value=\"",
            "\"",
        );
        save(&world, &format!("change=now&seen={seen}&out=calendar")).unwrap();
        let mut form = filled(&page, "").replace("to.weather=09%3A00", "to.weather=10");
        if off {
            form = form.replace("when.calendar=chosen", "when.calendar=off");
        }
        save(&world, &form).unwrap();
        let screens = world.state.lock().unwrap().setup.settings.screens.clone();
        assert_eq!(screens[1].when.as_ref().unwrap().to, time(10, 0, 0, 0));
        assert!(screens[0].out);
        assert_eq!(screens[0].when, sample()[0].when);
    }
}

#[test]
fn the_interval_comes_from_the_panel() {
    let world = world(sample());
    let field = |page: &str| {
        let field = cut(page, "name=\"change_every_minutes\"", ">").to_owned();
        let number = |name: &str| cut(&field, &format!(" {name}=\""), "\"").parse::<u32>();
        ["min", "max", "value"].map(|name| number(name).unwrap())
    };
    assert_eq!(field(&world.get("/schedule").text()), [3, 720, 30]);
    change(&world, |settings| settings.change_every_minutes = 45);
    let page = world.get("/schedule").text();
    assert_eq!(field(&page), [3, 720, 45]);
    let turns = cut(&page, "name=\"turns\" value=\"1\"", ">");
    assert!(turns.contains("checked"));
    let slow = std::time::Duration::from_secs(40 * 60 + 1);
    change(&world, |settings| settings.change_every_minutes = 0);
    world.state.lock().unwrap().setup.panel.min_interval = slow;
    assert_eq!(field(&world.get("/schedule").text()), [41, 720, 41]);

    let wrong = Refusal::Wrong {
        field: "change_every_minutes".to_owned(),
        reason: "out_of_range",
    };
    let form = "change=schedule&turns=1&change_every_minutes=2&by_hand_minutes=10";
    let page = refused(&world, wrong, form).text();
    assert_eq!(field(&page)[2], 2);
    let says = "id=\"wrong\" role=\"alert\">Enter a number of minutes from 41 to 720.";
    assert_eq!(page.matches(says).count(), 1);
}

#[test]
fn a_time_by_hand_of_ones_own() {
    let world = world(sample());
    let choices = |page: &str| {
        let select = cut(page, "<select", "</select>");
        let options = select.split("<option value=\"").skip(1);
        let options = options.map(|option| {
            let (value, rest) = option.split_once('"').unwrap();
            let (chosen, words) = rest.split_once('>').unwrap();
            let words = words.split_once('<').unwrap().0;
            (value.to_owned(), !chosen.is_empty(), words.to_owned())
        });
        options.collect::<Vec<_>>()
    };
    let choice = |value: &str, is, words: &str| (value.to_owned(), is, words.to_owned());
    let mut usual = vec![
        choice("10", true, "For 10 minutes"),
        choice("30", false, "For 30 minutes"),
        choice("60", false, "For an hour"),
        choice("0", false, "Until you choose another"),
    ];
    change(&world, |settings| settings.by_hand_minutes = 10);
    assert_eq!(choices(&world.get("/schedule").text()), usual);
    change(&world, |settings| settings.by_hand_minutes = 25);
    usual[0].1 = false;
    usual.insert(1, choice("25", true, "For 25 minutes"));
    assert_eq!(choices(&world.get("/schedule").text()), usual);
}

#[test]
fn a_refused_schedule_comes_again() {
    let world = world(sample());
    let page = world.get("/schedule").text();
    let form = filled(&page, "&up=weather").replace("to.weather=09%3A00", "to.weather=25%3A70");
    // It never reaches the keeper.
    let answer = world.post("/change", &form);
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    let again = answer.text();
    assert_eq!(rows(&again)[0], ["weather", "calendar", "today"]);
    let weather = row(&again, "weather");
    assert!(weather.contains("<details name=\"hours\" open>"));
    assert!(weather.contains("name=\"to.weather\" value=\"25:70\" aria-invalid=\"true\""));
    assert!(weather.contains("id=\"wrong\""));
    assert_eq!(again.matches("<details name=\"hours\" open>").count(), 1);
    assert!(again.contains("href=\"#wrong\""));
    // The week does not stand between the reason and the entry.
    assert!(again.contains("<div hidden><header>") && !page.contains("<div hidden><header>"));
    // Whoever has changed it meanwhile is still found out.
    let seen = |page: &str| {
        let form = cut(page, "<form id=\"edit\"", "</form>");
        cut(form, "name=\"seen\" value=\"", "\"").to_owned()
    };
    change(&world, |settings| settings.by_hand_minutes = 45);
    assert_eq!(seen(&world.post("/change", &form).text()), seen(&page));
    change(&world, |settings| settings.by_hand_minutes = 10);

    let none: String = filled(&page, "")
        .split_inclusive('&')
        .filter(|field| !field.starts_with("day.weather="))
        .collect();
    let no_day = Refusal::Wrong {
        field: "days.weather".to_owned(),
        reason: "no_day",
    };
    let again = refused(&world, no_day, &none).text();
    let weather = row(&again, "weather");
    assert!(weather.contains("role=\"alert\" id=\"wrong\">Choose at least one day."));
    assert!(!cut(weather, "wdays", "</div>").contains(" checked"));

    // Someone else has other hours, has taken one away, brought one and taken one out.
    let mine = filled(&page, "").replace("from.weather=06%3A30", "from.weather=08%3A00");
    change(&world, |settings| {
        settings.screens = sample();
        settings.screens[3] = screen("photos", None);
        settings.screens[0].out = true;
        settings.screens[1].when = hours(&WORK, (7, 0), (9, 0));
    });
    let answer = refused(&world, Refusal::Changed, &mine);
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let again = answer.text();
    let versions = cut(&again, "<div class=\"versions\">", "<form id=\"edit\"");
    let (theirs, yours) = versions.split_once("<h2>Yours</h2>").unwrap();
    assert!(theirs.contains("<dd>07:00–09:00, on weekdays</dd>"));
    assert!(theirs.contains("On Tuesdays") && theirs.contains("paper a7 b9"));
    assert!(yours.contains("<dd>08:00–09:00, on weekdays</dd>"));
    assert!(yours.contains("On Tuesdays") && yours.contains("paper a8 b9"));
    assert_eq!(
        rows(&again),
        [vec!["weather", "today"], vec!["calendar", "photos"]]
    );
    let weather = row(&again, "weather");
    assert!(weather.contains("<details name=\"hours\" open>"));
    assert!(weather.contains("value=\"08:00\""));
    assert!(wall(&again, "tue").contains(&"paper a8 b9".to_owned()));
    // Saved again, it counts.
    save(&world, &filled(&again, "")).unwrap();
    let screens = world.state.lock().unwrap().setup.settings.screens.clone();
    assert_eq!(screens[1].when, hours(&WORK, (8, 0), (9, 0)));
    assert!(screens[0].out);
}

#[test]
fn a_link_opens_one_of_them() {
    let world = world(sample());
    let page = world.get("/schedule?id=calendar").text();
    let is_open = |id| row(&page, id).contains("<details name=\"hours\" open>");
    assert!(is_open("calendar") && !is_open("weather"));
    assert!(cut(&page, "class=\"picked slip\"", "</p>").contains("<b>Calendar</b>"));
    assert_eq!(world.get("/schedule?id=nobody").status, StatusCode::OK);
}

#[test]
fn one_that_waits_has_a_sample_and_no_time() {
    let mut screens = sample();
    screens[2].plugin = "weather".to_owned();
    let world = world(screens);
    let print = |page: &str| {
        let summary = cut(row(page, "today"), "<summary>", "</summary>");
        cut(summary, "src=\"", "\"").replace("&#x2f;", "/")
    };
    assert_eq!(print(&world.get("/schedule").text()), "/tiles/today");

    change(&world, |settings| settings.place = None);
    let page = world.get("/schedule?id=today").text();
    assert!(print(&page).starts_with("/preview?"));
    let today = row(&page, "today");
    assert!(today.contains("<small class=\"is\">No place chosen</small>"));
    assert!(today.contains("<small>The picture is a sample.</small>"));
    assert!(!row(&page, "tasks").contains("The picture is a sample."));
    assert!(cut(&page, "class=\"picked slip\"", "</p>").contains("No place chosen"));
    // It has no time that it could give, and leaves it to the one below.
    assert!(cut(today, "data-today", ">").contains("hidden"));
    assert_eq!(rows(&page)[0], ["calendar", "weather", "today", "tasks"]);
    let says = "On Tuesdays “Weather” from 06:30 to 09:00, “Calendar” from 18:00 to 22:00, \
                the rest of the time “Tasks”.";
    assert_eq!(sentence(&page, "tue"), says);

    // Without a sample there is only its name.
    let mut state = world.state.lock().unwrap();
    let weather = Arc::make_mut(&mut state.plugins).get_mut("weather");
    Arc::make_mut(weather.unwrap()).samples.clear();
    drop(state);
    let page = world.get("/schedule").text();
    let today = cut(row(&page, "today"), "<summary>", "</summary>");
    assert!(today.contains("class=\"print bare\"") && !today.contains("<img"));
    assert!(!today.contains("The picture is a sample."));
}

#[test]
fn an_empty_schedule_leads_to_plugins() {
    let page = world(Vec::new()).get("/schedule").text();
    assert!(page.contains("There are no plugins yet"));
    assert!(page.contains("href=\"/plugins\">Choose a plugin</a>"));
    assert!(!page.contains("id=\"edit\"") && !page.contains("/js/schedule.js"));
}
