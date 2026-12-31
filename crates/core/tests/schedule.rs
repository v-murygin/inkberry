use std::sync::Arc;
use std::time::Duration;

use inkberry_core::app::Setup;
use inkberry_core::data::Place;
use inkberry_core::image::{Edge, Palette};
use inkberry_core::manifest::Manifest;
use inkberry_core::panel::Panel;
use inkberry_core::schedule::{hidden_by, stretches, until};
use inkberry_core::settings::{Hours, Settings, Weekday};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, date, time};
use jiff::tz::TimeZone;

fn hours(days: &[Weekday], from: (i8, i8), to: (i8, i8)) -> Hours {
    Hours {
        days: days.to_vec(),
        from: time(from.0, from.1, 0, 0),
        to: time(to.0, to.1, 0, 0),
    }
}

/// A time in the last days of 2026: the 28th is a Monday.
fn at(day: i8, hour: i8, minute: i8) -> DateTime {
    date(2026, 12, day).at(hour, minute, 0, 0)
}

#[test]
fn hours_begin_and_end() {
    let morning = hours(&[], (6, 0), (9, 0));
    for (local, expected) in [
        (at(29, 5, 59), false),
        (at(29, 6, 0), true),
        (at(29, 8, 59), true),
        (at(29, 9, 0), false),
    ] {
        assert_eq!(morning.contains(local), expected, "{local}");
    }
    for same in [(0, 0), (6, 0)] {
        for hour in 0..24 {
            assert!(hours(&[], same, same).contains(at(29, hour, 0)));
        }
    }
}

#[test]
fn hours_may_pass_midnight() {
    let night = hours(&[Weekday::Fri], (22, 0), (6, 0));
    for (local, expected) in [
        (at(25, 23, 0), true),
        (at(26, 5, 59), true),
        (at(26, 6, 0), false),
        (at(25, 5, 0), false),
        (at(26, 22, 0), false),
    ] {
        assert_eq!(night.contains(local), expected, "{local}");
    }
}

#[test]
fn the_repeated_hour_counts_twice() {
    let berlin = TimeZone::get("Europe/Berlin").unwrap();
    let hours = hours(&[], (2, 0), (2, 45));
    for text in ["2026-10-25T00:30:00Z", "2026-10-25T01:30:00Z"] {
        let at: Timestamp = text.parse().unwrap();
        assert!(hours.contains(berlin.to_datetime(at)), "{text}");
    }
}

/// Screens with the TOML of their hours; their names are also those of their plugins. After a `;`
/// there may be more keys of the screen.
fn list(change_every: u32, screens: &[(&str, &str)]) -> Setup {
    let entries = screens.iter().map(|(id, when)| {
        let (when, more) = when.split_once(';').unwrap_or((when, ""));
        let when = match when {
            "" => String::new(),
            when => format!("when = {{ {when} }}\n"),
        };
        format!("[[screens]]\nid = \"{id}\"\nplugin = \"{id}\"\n{when}{more}\n")
    });
    let settings = format!("change_every_minutes = {change_every}\n");
    let settings = entries.fold(settings, |settings, entry| settings + &entry);
    let plugins = screens.iter().map(|(id, _)| {
        let manifest = format!("id = \"{id}\"\napi = 0\nname = \"{id}\"\nupdate = \"1h\"\n");
        (
            id.to_string(),
            Arc::new(Manifest::parse(&manifest).unwrap()),
        )
    });
    Setup {
        settings: Settings::parse(&settings, &[]).unwrap(),
        plugins: plugins.collect(),
        panel: Panel {
            width: 800,
            height: 480,
            edge: Edge::default(),
            dot_um: 199,
            most_margin: 15,
            palette: Palette::Mono,
            buttons: Vec::new(),
            normal: Duration::from_secs(19),
            fast: None,
            min_interval: Duration::from_secs(180),
            light: false,
        },
    }
}

const EVENING: (&str, &str) = ("calendar", r#"from = "18:00", to = "22:00""#);
const WORKDAYS: (&str, &str) = (
    "weather",
    r#"days = ["mon", "tue", "wed", "thu", "fri"], from = "06:30", to = "09:00""#,
);
const NIGHT: (&str, &str) = ("night", r#"from = "23:00", to = "02:00""#);
const TODAY: (&str, &str) = ("today", "");

/// Those of a day in the last days of 2026, like "06:30 weather". One that is called `resting` has
/// nothing to show.
fn parts(setup: &Setup, day: i8, resting: &str) -> Vec<String> {
    let parts = stretches(setup, date(2026, 12, day), |id| id != resting);
    let mut last = 0;
    let texts = parts.iter().map(|part| {
        assert_eq!(part.from, last);
        assert!(part.from < part.to);
        last = part.to;
        let (hour, minute) = (part.from / 60, part.from % 60);
        format!("{hour:02}:{minute:02} {}", part.screens.join("+"))
    });
    let texts = texts.collect();
    assert_eq!(last, 1440);
    texts
}

#[test]
fn a_day_in_stretches() {
    let day = list(0, &[EVENING, WORKDAYS, TODAY]);
    let tuesday = [
        "00:00 today",
        "06:30 weather",
        "09:00 today",
        "18:00 calendar",
        "22:00 today",
    ];
    assert_eq!(parts(&day, 29, ""), tuesday);
    let saturday = ["00:00 today", "18:00 calendar", "22:00 today"];
    assert_eq!(parts(&day, 26, ""), saturday);
    assert_eq!(parts(&day, 29, "weather"), saturday);

    let night = |days: &str| format!("{days}{}", NIGHT.1);
    let all = list(0, &[NIGHT, TODAY]);
    let nightly = ["00:00 night", "02:00 today", "23:00 night"];
    assert_eq!(parts(&all, 29, ""), nightly);
    let monday = list(0, &[("night", &night("days = [\"mon\"], ")), TODAY]);
    assert_eq!(parts(&monday, 28, ""), ["00:00 today", "23:00 night"]);
    assert_eq!(parts(&monday, 29, ""), ["00:00 night", "02:00 today"]);

    let late = ("late", r#"from = "20:00", to = "23:00""#);
    let both = ["00:00 ", "18:00 calendar", "22:00 late", "23:00 "];
    assert_eq!(parts(&list(0, &[EVENING, late]), 29, ""), both);
    let other_way = ["00:00 ", "18:00 calendar", "20:00 late", "23:00 "];
    assert_eq!(parts(&list(0, &[late, EVENING]), 29, ""), other_way);

    let all_day = ("all-day", r#"days = ["tue"], from = "06:00", to = "06:00""#);
    let from_six = list(0, &[all_day, TODAY]);
    assert_eq!(parts(&from_six, 29, ""), ["00:00 today", "06:00 all-day"]);
    assert_eq!(parts(&from_six, 30, ""), ["00:00 all-day", "06:00 today"]);
    assert_eq!(parts(&list(0, &[]), 29, ""), ["00:00 "]);

    // A page has no seconds: a part begins with the first full minute.
    let seconds = ("s", r#"from = "06:30:30", to = "23:59:30""#);
    let rounded = ["00:00 ", "06:31 s"];
    assert_eq!(parts(&list(0, &[seconds]), 29, ""), rounded);

    let rests = format!("{};rests_on = \"2026-12-29\"", WORKDAYS.1);
    let rests = list(0, &[EVENING, ("weather", &rests), TODAY]);
    assert_eq!(parts(&rests, 29, ""), saturday);
    for other in [28, 30] {
        assert_eq!(parts(&rests, other, ""), tuesday);
    }
    let is_out = format!("{};out = true", WORKDAYS.1);
    let is_out = list(0, &[EVENING, ("weather", &is_out), TODAY]);
    for day in 28..=30 {
        assert_eq!(parts(&is_out, day, ""), saturday);
    }

    let turns = list(5, &[EVENING, WORKDAYS, TODAY]);
    let expected = [
        "00:00 today",
        "06:30 weather+today",
        "09:00 today",
        "18:00 calendar+today",
        "22:00 today",
    ];
    assert_eq!(parts(&turns, 29, ""), expected);

    // Nobody can draw a screen without its plugin.
    let mut without = list(0, &[EVENING, TODAY]);
    without.plugins.remove("calendar");
    assert_eq!(parts(&without, 29, ""), ["00:00 today"]);
}

#[test]
fn stretches_say_what_is_due() {
    // A small generator, so that a failure can be repeated.
    let mut state = 1u64;
    let mut below = |limit: u64| {
        state = state.wrapping_mul(6_364_136_223_846_793_005) + 1;
        (state >> 33) % limit
    };
    const NAMES: [&str; 5] = ["a", "b", "c", "d", "e"];
    for _ in 0..300 {
        let mut screens = Vec::new();
        for name in &NAMES[..below(6) as usize] {
            let mut time = || format!("\"{:02}:{:02}\"", below(24), below(60));
            let hours = format!("from = {}, to = {}", time(), time());
            let day = ["mon", "tue", "wed"][below(3) as usize];
            let when = match below(4) {
                0 => String::new(),
                1 => hours,
                _ => format!("days = [\"{day}\"], {hours}"),
            };
            let more = match below(6) {
                0 => "out = true",
                1 => "rests_on = \"2026-12-29\"",
                _ => "",
            };
            screens.push((*name, format!("{when};{more}")));
        }
        let screens: Vec<_> = screens.iter().map(|(id, when)| (*id, &**when)).collect();
        let turns = 5 * below(2) as u32;
        let setup = list(turns, &screens);
        let day = 28 + below(3) as i8;
        let gone = NAMES[below(5) as usize];
        let parts = stretches(&setup, date(2026, 12, day), |id| id != gone);
        assert_eq!((parts[0].from, parts.last().unwrap().to), (0, 1440));
        for two in parts.windows(2) {
            assert!(two[0].from < two[0].to && two[0].to == two[1].from);
            assert_ne!(two[0].screens, two[1].screens);
        }
        for quarter in 0..96 {
            let local = at(day, quarter / 4, quarter % 4 * 15);
            let minute = quarter as u32 * 15;
            let mut here = parts.iter();
            let here = here.find(|part| (part.from..part.to).contains(&minute));
            let list = setup.settings.screens.iter();
            let due = list.filter(|screen| screen.id != gone && screen.is_due(local));
            let most = if turns > 0 { 5 } else { 1 };
            let due: Vec<_> = due.map(|screen| screen.id.clone()).take(most).collect();
            assert_eq!(here.unwrap().screens, due, "{local} {:?}", setup.settings);
        }
    }
}

/// When another picture comes, like "29 18:00 calendar".
fn next(setup: &Setup, now: DateTime, resting: &str) -> String {
    let next = until(setup, now, |id| id != resting);
    next.map_or(String::new(), |(at, screens)| {
        format!("{} {}", at.strftime("%d %H:%M"), screens.join("+"))
    })
}

#[test]
fn until_when() {
    let day = list(0, &[EVENING, WORKDAYS, TODAY]);
    for (now, expected) in [
        (at(29, 8, 10), "29 09:00 today"),
        (at(29, 9, 0), "29 18:00 calendar"),
        (at(29, 18, 0), "29 22:00 today"),
        (at(29, 23, 0), "30 06:30 weather"),
        // The 25th is a Friday.
        (at(25, 23, 0), "26 18:00 calendar"),
        (at(25, 9, 0), "25 18:00 calendar"),
    ] {
        assert_eq!(next(&day, now, ""), expected, "{now}");
    }
    assert_eq!(next(&day, at(29, 9, 0), "calendar"), "30 06:30 weather");
    // The same time tomorrow is not now.
    let friday = ("weather", r#"days = ["sat"], from = "18:00", to = "20:00""#);
    let friday = list(0, &[friday, TODAY]);
    assert_eq!(next(&friday, at(25, 8, 0), ""), "26 18:00 weather");

    let night = list(0, &[NIGHT, TODAY]);
    assert_eq!(next(&night, at(29, 1, 0), ""), "29 02:00 today");
    assert_eq!(next(&night, at(29, 22, 0), ""), "29 23:00 night");
    assert_eq!(next(&night, at(29, 23, 30), ""), "30 02:00 today");

    // Between its hours a picture stays, so that nothing changes when they begin again.
    let gap = list(0, &[EVENING]);
    assert_eq!(next(&gap, at(29, 8, 10), ""), "29 18:00 calendar");
    assert_eq!(next(&gap, at(29, 19, 0), ""), "");
    assert_eq!(next(&list(0, &[NIGHT]), at(29, 1, 0), ""), "");
    let then_weather = list(0, &[EVENING, WORKDAYS]);
    let morning = "30 06:30 weather";
    assert_eq!(next(&then_weather, at(29, 19, 0), ""), morning);

    let alone = list(0, &[TODAY]);
    assert_eq!(next(&alone, at(29, 8, 0), ""), "");
    assert_eq!(next(&list(0, &[]), at(29, 8, 0), ""), "");
    let friday = ("weather", r#"days = ["fri"], from = "06:00", to = "09:00""#);
    let in_three_days = list(0, &[friday, TODAY]);
    assert_eq!(next(&in_three_days, at(29, 8, 0), ""), "");

    let rests = list(0, &[("weather", ";rests_on = \"2026-12-29\""), TODAY]);
    assert_eq!(next(&rests, at(29, 8, 0), ""), "30 00:00 weather");

    let turns = list(5, &[EVENING, WORKDAYS, TODAY]);
    let joined = "29 18:00 calendar+today";
    assert_eq!(next(&turns, at(29, 10, 0), ""), joined);
    assert_eq!(next(&turns, at(29, 19, 0), ""), "29 22:00 today");

    let last = Date::MAX.at(8, 0, 0, 0);
    assert_eq!(next(&alone, last, ""), "");
}

#[test]
fn what_hides_a_screen() {
    let hiding =
        |setup: &Setup, id: &str| hidden_by(setup, id, |_| true).map(|screen| screen.id.clone());
    let b = || Some("b".to_owned());
    let evening = EVENING.1;
    for (when_c, change_every, expected) in [("", 0, b()), (evening, 0, b()), ("", 5, None)] {
        let setup = list(change_every, &[("a", evening), ("b", ""), ("c", when_c)]);
        assert_eq!(hiding(&setup, "a"), None);
        assert_eq!(hiding(&setup, "b"), None);
        assert_eq!(hiding(&setup, "c"), expected);
        assert_eq!(hiding(&setup, "x"), None);
    }

    let all_day = r#"from = "06:00", to = "06:00""#;
    let mondays = r#"days = ["mon"], from = "06:00", to = "06:00""#;
    for (when_b, expected) in [(all_day, b()), (mondays, None)] {
        let setup = list(0, &[("b", when_b), ("c", "")]);
        assert_eq!(hiding(&setup, "c"), expected);
    }

    // One that is out hides nobody; one that rests is back tomorrow.
    for (when_b, expected) in [(";out = true", None), (";rests_on = \"2026-12-29\"", b())] {
        let setup = list(0, &[("b", when_b), ("c", "")]);
        assert_eq!(hiding(&setup, "c"), expected);
    }

    let mut without_b = list(0, &[("b", ""), ("c", "")]);
    without_b.plugins.remove("b");
    assert_eq!(hiding(&without_b, "c"), None);
}

#[test]
fn one_that_waits_never_comes() {
    let mut setup = list(0, &[EVENING, WORKDAYS, ("b", ""), TODAY]);
    for (id, uses) in [
        ("calendar", "calendars"),
        ("weather", "weather"),
        ("b", "weather"),
    ] {
        let uses = format!(
            "id = \"{id}\"\napi = 0\nname = \"{id}\"\nupdate = \"1h\"\nuses = [\"{uses}\"]\n"
        );
        let manifest = Arc::new(Manifest::parse(&uses).unwrap());
        setup.plugins.insert(id.to_owned(), manifest);
    }
    assert_eq!(parts(&setup, 29, ""), ["00:00 today"]);
    assert_eq!(hidden_by(&setup, "today", |_| true), None);
    assert_eq!(until(&setup, at(29, 8, 0), |_| true), None);
    // It keeps its own place below another one.
    setup.settings.screens.swap(2, 3);
    assert_eq!(hidden_by(&setup, "b", |_| true).unwrap().id, "today");

    setup.settings.place = Some(Place {
        name: "Berlin".to_owned(),
        latitude: 52.52,
        longitude: 13.41,
        time_zone: "Europe/Berlin".to_owned(),
    });
    let day = ["00:00 today", "06:30 weather", "09:00 today"];
    assert_eq!(parts(&setup, 29, ""), day);
}
