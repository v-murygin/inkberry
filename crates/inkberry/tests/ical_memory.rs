//! Alone in its file, because the limit is shared by the whole process.

use std::fmt::Write;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use inkberry::fetch::calendars::{Around, load_all};
use inkberry::fetch::holidays::Known;
use inkberry::fetch::{Fetch, FetchError, FetchRequest, ical};
use inkberry::job::limit;
use inkberry_core::change::MOST_CALENDARS;
use inkberry_core::data::MOST_EVENTS;
use inkberry_core::i18n::zone;
use inkberry_core::settings::{Calendar, Link, Source};
use jiff::ToSpan;
use jiff::civil::{Date, date};

const EVENTS: i32 = 6000;
/// Each of these repeats every week.
const EVERY: i32 = 100;

/// Held by the test that sets the limit.
static ALONE: Mutex<()> = Mutex::new(());

/// One event every two hours.
fn first_day(number: i32) -> (Date, i32) {
    let first = date(2025, 10, 1).checked_add((number / 12).days());
    (first.unwrap(), number % 12 * 2)
}

/// About 5 MB.
fn feed() -> String {
    let mut feed = String::with_capacity(6 << 20);
    feed += "BEGIN:VCALENDAR\r\n";
    for number in 0..EVENTS {
        let (day, hour) = first_day(number);
        let rule = if number % EVERY == 0 {
            "RRULE:FREQ=WEEKLY\r\n"
        } else {
            ""
        };
        write!(
            feed,
            "BEGIN:VEVENT\r\nUID:{number}@example\r\n\
            DTSTART;TZID=Europe/Berlin:{}T{hour:02}0000\r\nDURATION:PT1H\r\n\
            {rule}SUMMARY:Event {number}\r\n",
            day.strftime("%Y%m%d")
        )
        .unwrap();
        for _ in 0..12 {
            feed += "X-NOTE:Something that somebody wrote and nobody reads on a wall.\r\n";
        }
        feed += "END:VEVENT\r\n";
    }
    feed + "END:VCALENDAR\r\n"
}

#[test]
fn a_large_feed_needs_little_memory() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let feed = feed();
    assert!((5_000_000..6 << 20).contains(&feed.len()), "{}", feed.len());
    let days = date(2026, 12, 1)..date(2027, 3, 11);
    let expected: i32 = (0..EVENTS)
        .map(|number| {
            let (first, _) = first_day(number);
            let weeks = if number % EVERY == 0 { 100 } else { 1 };
            let starts = (0..weeks).map(|week| first.checked_add((7 * week).days()).unwrap());
            starts.filter(|day| days.contains(day)).count() as i32
        })
        .sum();
    let place = zone("Europe/Berlin").unwrap();
    limit::set(12 << 20);
    let events = ical::read(feed.as_bytes(), "Work", &place, days);
    limit::set(usize::MAX);
    assert_eq!(events.unwrap().len(), expected as usize);
}

/// Every link leads to 15,000 events, about 2 MB.
struct Full;

impl Fetch for Full {
    fn fetch(&self, _: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        let mut feed = String::with_capacity(2 << 20);
        feed += "BEGIN:VCALENDAR\r\n";
        for number in 0..15_000 {
            write!(
                feed,
                "BEGIN:VEVENT\r\nDTSTART:20270101T090000Z\r\n\
                SUMMARY:Event {number}, whose title is not short\r\nEND:VEVENT\r\n"
            )
            .unwrap();
        }
        Ok((feed + "END:VCALENDAR\r\n").into_bytes())
    }
}

#[test]
fn full_calendars_do_not_add_up() {
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    let calendars = (0..MOST_CALENDARS).map(|number| Calendar {
        name: format!("Calendar {number}"),
        source: Source::Link(Link::new("https://a.example/").unwrap()),
    });
    let calendars: Vec<_> = calendars.collect();
    let place = zone("Europe/Berlin").unwrap();
    let now = "2026-12-29T12:00:00Z".parse().unwrap();
    limit::set(16 << 20);
    let around = Around {
        fetch: &Full,
        accounts: &[],
        data: Path::new(""),
        lang: "en",
        place: &place,
        now,
        kept: &Known::default(),
    };
    let (fetched, problems) = load_all(&around, &calendars);
    limit::set(usize::MAX);
    let events = fetched.unwrap().events;
    assert_eq!((events.len(), problems.len()), (MOST_EVENTS, 0));
}
