use inkberry_core::data::{CalendarEvent, Calendars, MOST_EVENTS};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::json;

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

fn day(date: &str) -> Date {
    date.parse().unwrap()
}

fn all_day(calendar: &str, title: &str, first: &str, last: &str) -> CalendarEvent {
    CalendarEvent {
        calendar: calendar.to_owned(),
        title: title.to_owned(),
        location: None,
        first: day(first),
        last: day(last),
        start: None,
        end: None,
    }
}

/// Lasts from one time in UTC to another on 29 December.
fn timed(calendar: &str, title: &str, start: &str, end: &str) -> CalendarEvent {
    let time = |time| Some(at(&format!("2026-12-29T{time}Z")));
    CalendarEvent {
        start: time(start),
        end: time(end),
        ..all_day(calendar, title, "2026-12-29", "2026-12-29")
    }
}

fn titles(calendars: &Calendars) -> Vec<&str> {
    let titles = calendars.events.iter().map(|event| event.title.as_str());
    titles.collect()
}

#[test]
fn calendars_are_merged() {
    let calendars = Calendars::new(vec![
        (
            "Home".to_owned(),
            Some(vec![
                timed("Home", "Dinner", "18:00:00", "20:00:00"),
                timed("Home", "Bread", "18:00:00", "18:10:00"),
                all_day("Home", "Anna", "2026-12-29", "2026-12-29"),
                all_day("Home", "Holidays", "2026-12-27", "2027-01-02"),
            ]),
        ),
        ("Work".to_owned(), None),
    ]);
    assert_eq!(calendars.names, ["Home", "Work"]);
    assert_eq!(calendars.missing, ["Work"]);
    assert_eq!(titles(&calendars), ["Holidays", "Anna", "Bread", "Dinner"]);
}

#[test]
fn the_order_of_a_feed_does_not_matter() {
    let mut events = vec![
        all_day("Home", "Anna", "2026-12-29", "2026-12-29"),
        all_day("Home", "Anna", "2026-12-29", "2026-12-30"),
        timed("Home", "Dinner", "18:00:00", "20:00:00"),
        timed("Home", "Dinner", "18:00:00", "21:00:00"),
        CalendarEvent {
            location: Some("Garden".to_owned()),
            ..timed("Home", "Dinner", "18:00:00", "21:00:00")
        },
    ];
    let calendars = Calendars::new(vec![("Home".to_owned(), Some(events.clone()))]);
    events.reverse();
    let reversed = Calendars::new(vec![("Home".to_owned(), Some(events))]);
    assert_eq!(calendars, reversed);
}

#[test]
fn only_the_first_events_are_kept() {
    let mut events = vec![all_day("Home", "Day", "2026-12-29", "2026-12-29"); MOST_EVENTS];
    events.insert(0, all_day("Home", "Last", "2026-12-30", "2026-12-30"));
    let calendars = Calendars::new(vec![("Home".to_owned(), Some(events))]);
    assert_eq!(calendars.events.len(), MOST_EVENTS);
    assert!(calendars.events.iter().all(|event| event.title == "Day"));
}

#[test]
fn a_missing_calendar_keeps_its_events() {
    let entry = |name: &str, title, start, end| {
        (name.to_owned(), Some(vec![timed(name, title, start, end)]))
    };
    let earlier = Calendars::new(vec![
        entry("Work", "Meeting", "09:00:00", "10:00:00"),
        entry("Home", "Old plan", "08:00:00", "09:00:00"),
        entry("Removed", "Forgotten", "08:00:00", "09:00:00"),
    ]);
    let calendars = Calendars::new(vec![
        entry("Home", "Dinner", "18:00:00", "20:00:00"),
        ("Work".to_owned(), None),
    ])
    .with_earlier(&earlier);
    assert_eq!(titles(&calendars), ["Meeting", "Dinner"]);
    assert_eq!(calendars.missing, ["Work"]);
}

#[test]
fn an_event_in_two_calendars_stands_once() {
    let day_off = |calendar: &str, last| all_day(calendar, "Day off", "2026-12-29", last);
    let calendars = Calendars::new(vec![
        (
            "Home".to_owned(),
            Some(vec![
                timed("Home", "Dinner", "18:00:00", "20:00:00"),
                timed("Home", "Choir", "18:00:00", "20:00:00"),
                day_off("Home", "2026-12-29"),
            ]),
        ),
        ("Club".to_owned(), None),
        (
            "Work".to_owned(),
            Some(vec![
                timed("Work", "Dinner", "18:00:00", "19:00:00"),
                CalendarEvent {
                    location: Some("Garden".to_owned()),
                    ..timed("Work", "Dinner", "18:00:00", "20:00:00")
                },
                day_off("Work", "2026-12-29"),
                day_off("Work", "2026-12-30"),
            ]),
        ),
    ]);
    let all = calendars.clone().only(&[]);
    assert_eq!(
        (&all.names, &all.missing),
        (&calendars.names, &calendars.missing)
    );
    let expected = ["Day off", "Day off", "Choir", "Dinner", "Dinner"];
    assert_eq!(titles(&all), expected);
    let long = |event: &&CalendarEvent| {
        event.title == "Dinner" && event.end == Some(at("2026-12-29T20:00:00Z"))
    };
    let dinner = all.events.iter().find(long).unwrap();
    assert_eq!(
        dinner.location.as_deref(),
        Some("Garden"),
        "one of them has it"
    );

    // It does not vanish with the calendar that is not chosen.
    let of = |names: &[&str]| {
        let names: Vec<_> = names.iter().map(|name| name.to_string()).collect();
        calendars.clone().only(&names)
    };
    assert_eq!(
        titles(&of(&["Work"])),
        ["Day off", "Day off", "Dinner", "Dinner"]
    );
    assert_eq!(
        titles(&of(&["Home", "Club"])),
        ["Day off", "Choir", "Dinner"]
    );
    assert_eq!(
        (of(&["Work"]).missing, of(&["Club", "Home"]).missing),
        (vec![], vec!["Club".to_owned()])
    );
    assert_eq!(
        of(&["Work", "Home"]),
        Calendars {
            names: vec!["Home".to_owned(), "Work".to_owned()],
            missing: vec![],
            ..all
        }
    );
    assert_eq!(of(&["Removed"]), Calendars::default());
}

#[test]
fn what_is_over_is_cut() {
    let berlin = TimeZone::get("Europe/Berlin").unwrap();
    let calendars = Calendars::new(vec![(
        "Home".to_owned(),
        Some(vec![
            timed("Home", "Over", "09:00:00", "11:59:00"),
            timed("Home", "Just over", "09:00:00", "12:00:00"),
            timed("Home", "Running", "11:00:00", "13:00:00"),
            timed("Home", "Past reminder", "11:00:00", "11:00:00"),
            timed("Home", "Reminder", "12:00:00", "12:00:00"),
            all_day("Home", "Yesterday", "2026-12-28", "2026-12-28"),
            all_day("Home", "Today", "2026-12-29", "2026-12-29"),
            all_day("Home", "Trip", "2026-12-27", "2026-12-29"),
        ]),
    )]);
    let noon = calendars.clone().cut(at("2026-12-29T12:00:00Z"), &berlin);
    assert_eq!(titles(&noon), ["Trip", "Today", "Running", "Reminder"]);
    assert_eq!(noon.names, ["Home"]);
    let midnight = calendars.cut(at("2026-12-29T23:00:00Z"), &berlin);
    assert!(midnight.events.is_empty());
}

/// The form that templates and samples rely on.
#[test]
fn calendars_are_written_as_plain_values() {
    let calendars = Calendars::new(vec![(
        "Home".to_owned(),
        Some(vec![
            timed("Home", "Dinner", "18:00:00", "20:00:00"),
            all_day("Home", "Holidays", "2026-12-27", "2027-01-02"),
        ]),
    )]);
    let value = json!({
        "names": ["Home"],
        "missing": [],
        "events": [
            {
                "calendar": "Home", "title": "Holidays", "location": null,
                "first": "2026-12-27", "last": "2027-01-02", "start": null, "end": null
            },
            {
                "calendar": "Home", "title": "Dinner", "location": null,
                "first": "2026-12-29", "last": "2026-12-29",
                "start": "2026-12-29T18:00:00Z", "end": "2026-12-29T20:00:00Z"
            }
        ]
    });
    assert_eq!(serde_json::to_value(&calendars).unwrap(), value);
    assert_eq!(
        serde_json::from_value::<Calendars>(value).unwrap(),
        calendars
    );
}
