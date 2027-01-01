//! Reading calendars. Every event here is invented.

#[path = "../examples/share_feed.rs"]
#[allow(dead_code)] // its `main`
mod share_feed;

use std::iter;
use std::ops::Range;
use std::path::Path;
use std::slice;
use std::time::{Duration, Instant};

use inkberry::fetch::calendars::{Around, load_all, try_one};
use inkberry::fetch::holidays;
use inkberry::fetch::ical::{self, Broken, DAYS, Fault, LARGEST, Trial};
use inkberry::fetch::{
    ErrorKind, Fetch, FetchError, FetchRequest, Reach, Site, may_connect, where_is,
};
use inkberry_core::data::{CalendarEvent, Calendars, MOST_EVENTS};
use inkberry_core::i18n::zone;
use inkberry_core::manifest::Format;
use inkberry_core::settings::{Calendar, Link, Source};
use jiff::civil::Date;

const BERLIN: &str = "Europe/Berlin";
/// 11 January is not included.
const NEW_YEAR: [&str; 2] = ["2026-12-29", "2027-01-11"];

const GOOGLE: &str = include_str!("data/feeds/google.ics");
const APPLE: &str = include_str!("data/feeds/apple.ics");
const OUTLOOK: &str = include_str!("data/feeds/outlook.ics");

fn days([from, to]: [&str; 2]) -> Range<Date> {
    from.parse().unwrap()..to.parse().unwrap()
}

/// Puts lines into a calendar and ends them as the format wants it.
fn calendar(body: &str) -> String {
    let lines = body.lines().map(str::trim).filter(|line| !line.is_empty());
    iter::once("BEGIN:VCALENDAR")
        .chain(lines)
        .chain(["END:VCALENDAR"])
        .flat_map(|line| [line, "\r\n"])
        .collect()
}

fn event(lines: &str) -> String {
    format!("BEGIN:VEVENT\n{lines}\nEND:VEVENT\n")
}

/// The events of a feed in order, with their local times.
fn read(feed: &[u8], place: &str, span: [&str; 2]) -> Vec<CalendarEvent> {
    let mut events = ical::read(feed, "Home", &zone(place).unwrap(), days(span)).unwrap();
    assert!(events.iter().all(|event| event.calendar == "Home"));
    events.sort_by_key(|event| (event.first, event.start, event.title.clone()));
    events
}

/// Like `2026-12-29 18:00-20:00 Dinner`; without times it lasts all day. The last day stands after
/// a slash if it is not the first.
fn written(event: &CalendarEvent, place: &str) -> String {
    let place = zone(place).unwrap();
    let time = |at| place.to_datetime(at).strftime("%H:%M").to_string();
    let mut line = event.first.to_string();
    if event.last != event.first {
        line += &format!("/{}", event.last);
    }
    if let (Some(start), Some(end)) = (event.start, event.end) {
        line += &format!(" {}-{}", time(start), time(end));
    }
    line + " " + &event.title
}

fn seen_from(place: &str, body: &str, span: [&str; 2]) -> Vec<String> {
    let events = read(calendar(body).as_bytes(), place, span);
    events.iter().map(|event| written(event, place)).collect()
}

fn seen(body: &str) -> Vec<String> {
    seen_from(BERLIN, body, NEW_YEAR)
}

/// The first days of one event.
fn dates(lines: &str, span: [&str; 2]) -> Vec<String> {
    let events = read(calendar(&event(lines)).as_bytes(), BERLIN, span);
    events.iter().map(|event| event.first.to_string()).collect()
}

/// When one event begins, in UTC.
fn starts(lines: &str, place: &str, span: [&str; 2]) -> Vec<String> {
    let events = read(calendar(&event(lines)).as_bytes(), place, span);
    let start = |event: &CalendarEvent| event.start.unwrap().to_string();
    events.iter().map(start).collect()
}

fn titles(feed: &[u8]) -> Vec<String> {
    let events = read(feed, BERLIN, NEW_YEAR);
    events.into_iter().map(|event| event.title).collect()
}

/// The one event with a line of its own.
fn with(line: &str) -> CalendarEvent {
    let feed = calendar(&event(&format!("{line}\nDTSTART;VALUE=DATE:20261230")));
    let mut events = read(feed.as_bytes(), BERLIN, NEW_YEAR);
    assert_eq!(events.len(), 1, "{line}");
    events.remove(0)
}

// Lines

#[test]
fn lines_are_unfolded() {
    let feed = |title: &[u8], end: &str| {
        let lines = [
            "BEGIN:VCALENDAR",
            "BEGIN:VEVENT",
            "DTSTART:20261230T090000Z",
        ];
        let mut feed: Vec<u8> = lines
            .iter()
            .flat_map(|line| [*line, end])
            .collect::<String>()
            .into();
        feed.extend(b"SUMMARY:");
        feed.extend(title);
        feed.extend(
            [end, "END:VEVENT", end, "END:VCALENDAR", end]
                .concat()
                .bytes(),
        );
        feed
    };
    for (title, expected) in [
        (&b"Lunch with\r\n  Anna"[..], "Lunch with Anna"),
        (b"Lunch with\r\n\t Anna", "Lunch with Anna"),
        (b"Lun\r\n ch\r\n  with Anna", "Lunch with Anna"),
        (b"Gr\xC3\r\n \xBCn", "Grün"),
    ] {
        assert_eq!(titles(&feed(title, "\r\n")), [expected]);
    }
    let plain = feed(b"Lun\n ch", "\n");
    assert_eq!(titles(&plain), ["Lunch"]);
    let marked = [&b"\xEF\xBB\xBF"[..], &plain].concat();
    assert_eq!(titles(&marked), ["Lunch"]);
}

#[test]
fn texts_are_unescaped() {
    for (line, expected) in [
        (r"SUMMARY:Lunch\, A\; B\\C", r"Lunch, A; B\C"),
        (r"SUMMARY:One\nTwo\N\n Three", "One Two Three"),
        (r"SUMMARY:At the end\", "At the end"),
        ("SUMMARY;LANGUAGE=de:Mittag: 12 Uhr", "Mittag: 12 Uhr"),
        ("summary:T", "T"),
    ] {
        assert_eq!(with(line).title, expected);
    }
    assert_eq!(
        with(r"LOCATION:Hall\, left").location.unwrap(),
        "Hall, left"
    );
    assert_eq!(with("LOCATION:").location, None);
}

#[test]
fn long_texts_are_cut() {
    let long = "ü".repeat(100_000);
    let event = with(&format!("SUMMARY:{long}\nLOCATION:{long}"));
    assert_eq!(event.title, "ü".repeat(200));
    assert_eq!(event.location.unwrap(), "ü".repeat(200));
}

#[test]
fn quotes_hide_colons() {
    let place = r#"X-PLACE;VALUE=URI;X-TITLE="A: b; c":geo:1,2"#;
    let title = r#"SUMMARY;ALTREP="http://a.example/x;y":Lunch"#;
    assert_eq!(with(&format!("{place}\n{title}")).title, "Lunch");
    let quoted = r#"DTSTART;X-A="b;TZID=c";TZID="Eastern Standard Time":20261230T090000"#;
    assert_eq!(starts(quoted, BERLIN, NEW_YEAR), ["2026-12-30T14:00:00Z"]);
}

#[test]
fn titles_that_cannot_be_read_are_empty() {
    for (line, expected) in [
        ("", ""),
        ("SUMMARY:🎂🎉", ""),
        ("SUMMARY:—", ""),
        ("SUMMARY:🎂 Anna", "🎂 Anna"),
        ("SUMMARY:誕生日", "誕生日"),
    ] {
        assert_eq!(with(line).title, expected);
    }
}

#[test]
fn a_location_has_no_links() {
    let link = "https://meet.example/abc?pwd=1";
    for (location, expected) in [
        (link.to_owned(), None),
        (format!("{link}\\n"), None),
        (format!("Room 4\\; {link}"), Some("Room 4")),
        (format!("{link}\\, Room 4 (left)"), Some("Room 4 (left)")),
        ("Hall 1/2: left".to_owned(), Some("Hall 1/2: left")),
    ] {
        let event = with(&format!("LOCATION:{location}"));
        assert_eq!(event.location.as_deref(), expected, "{location}");
    }
}

#[test]
fn other_parts_are_ignored() {
    let reminder =
        "BEGIN:VALARM\nDTSTART:20270101T090000Z\nDURATION:PT5H\nSUMMARY:Bell\nEND:VALARM";
    let lines = "DTSTART:20261230T090000Z\nSUMMARY:Lunch";
    for lines in [
        format!("{reminder}\n{lines}"),
        format!("{lines}\n{reminder}"),
    ] {
        assert_eq!(seen(&event(&lines)), ["2026-12-30 10:00-10:00 Lunch"]);
    }
    for part in ["VTODO", "VFREEBUSY", "VJOURNAL"] {
        assert!(seen(&format!("BEGIN:{part}\n{lines}\nEND:{part}")).is_empty());
    }
}

#[test]
fn several_calendars_in_one_feed() {
    let one = calendar(&event("DTSTART:20261230T090000Z\nSUMMARY:One"));
    let two = calendar(&event("DTSTART:20261231T090000Z\nSUMMARY:Two"));
    assert_eq!(titles((one + &two).as_bytes()), ["One", "Two"]);
}

#[test]
fn only_calendars_are_read() {
    let read = |feed: &str| {
        let events = ical::read(
            feed.as_bytes(),
            "Home",
            &zone(BERLIN).unwrap(),
            days(NEW_YEAR),
        );
        events.map(|events| events.len())
    };
    for feed in [
        "",
        "<!DOCTYPE html>\n<title>secret</title>\n",
        "\u{feff}",
        "BEGIN:VCARD\n",
    ] {
        assert_eq!(read(feed).unwrap_err(), "this is not a calendar");
    }
    assert_eq!(read(&calendar("")), Ok(0));
    let two = ["DTSTART:20261230T090000Z", "DTSTART:20261231T090000Z"].map(event);
    let feed = calendar(&two.concat());
    let cut_off = &feed[..feed.rfind("END:VEVENT").unwrap()];
    assert_eq!((read(&feed), read(cut_off)), (Ok(2), Ok(1)));
}

// Time

#[test]
fn kinds_of_time() {
    for (line, expected) in [
        ("DTSTART:20261230T090000Z", "10:00"),
        ("DTSTART:20261230T090000", "09:00"),
        ("DTSTART;TZID=America/New_York:20261230T090000", "15:00"),
    ] {
        assert_eq!(
            seen(&event(line)),
            [format!("2026-12-30 {expected}-{expected} ")]
        );
    }
}

#[test]
fn all_day_events_are_dates() {
    for (lines, expected) in [
        (
            "DTSTART;VALUE=DATE:20261231\nDTEND;VALUE=DATE:20270101",
            "2026-12-31 ",
        ),
        ("DTSTART;VALUE=DATE:20261231", "2026-12-31 "),
        (
            "DTSTART;VALUE=DATE:20261231\nDTEND;VALUE=DATE:20261231",
            "2026-12-31 ",
        ),
        (
            "DTSTART;VALUE=DATE:20261227\nDTEND;VALUE=DATE:20270103",
            "2026-12-27/2027-01-02 ",
        ),
        (
            "DTSTART;VALUE=DATE:20261231\nDURATION:P2D",
            "2026-12-31/2027-01-01 ",
        ),
    ] {
        for place in [BERLIN, "America/Los_Angeles", "Pacific/Auckland"] {
            assert_eq!(seen_from(place, &event(lines), NEW_YEAR), [expected]);
        }
    }
}

#[test]
fn only_the_days_asked_for_are_read() {
    let dates = |from, to| format!("DTSTART;VALUE=DATE:{from}\nDTEND;VALUE=DATE:{to}");
    let seen = |lines: &str| seen(&event(lines)).len();
    assert_eq!(seen(&dates("20261228", "20261229")), 0);
    assert_eq!(seen(&dates("20261228", "20261230")), 1);
    assert_eq!(seen(&dates("20270110", "20270111")), 1);
    assert_eq!(seen(&dates("20270111", "20270112")), 0);
    // Local midnight is 23:00 in UTC.
    assert_eq!(seen("DTSTART:20261228T220000Z\nDTEND:20261228T230000Z"), 0);
    assert_eq!(seen("DTSTART:20261228T220000Z\nDTEND:20261228T230001Z"), 1);
    assert_eq!(seen("DTSTART:20270110T225959Z"), 1);
    assert_eq!(seen("DTSTART:20270110T230000Z"), 0);
}

#[test]
fn outlook_days_have_times() {
    let lines = "DTSTART;TZID=W. Europe Standard Time:20261230T000000
        DTEND;TZID=W. Europe Standard Time:20261231T000000";
    let marked = format!("{lines}\nX-MICROSOFT-CDO-ALLDAYEVENT:TRUE");
    for place in [BERLIN, "America/Los_Angeles"] {
        assert_eq!(seen_from(place, &event(&marked), NEW_YEAR), ["2026-12-30 "]);
    }
    assert_eq!(seen(&event(lines)), ["2026-12-30 00:00-00:00 "]);
    let repeated = format!(
        "{marked}\nRRULE:FREQ=DAILY;COUNT=3
        EXDATE;TZID=W. Europe Standard Time:20261231T000000"
    );
    assert_eq!(seen(&event(&repeated)), ["2026-12-30 ", "2027-01-01 "]);
}

#[test]
fn ends() {
    let start = "DTSTART;TZID=Europe/Berlin:20261230T090000";
    for (line, expected) in [
        ("DURATION:PT1H30M", "2026-12-30 09:00-10:30 "),
        ("DTEND:20261230T100000Z", "2026-12-30 09:00-11:00 "),
        ("", "2026-12-30 09:00-09:00 "),
        ("DTEND:20261229T100000Z", "2026-12-30 09:00-09:00 "),
        ("DURATION:-PT1H", "2026-12-30 09:00-09:00 "),
        ("DTEND:soon", "2026-12-30 09:00-09:00 "),
    ] {
        assert_eq!(seen(&event(&format!("{start}\n{line}"))), [expected]);
    }
    let night = "DTSTART;TZID=Europe/Berlin:20261024T220000
        DTEND;TZID=Europe/Berlin:20261025T060000
        RRULE:FREQ=DAILY;COUNT=2";
    assert_eq!(
        seen_from(BERLIN, &event(night), ["2026-10-24", "2026-10-27"]),
        [
            "2026-10-24/2026-10-25 22:00-06:00 ",
            "2026-10-25/2026-10-26 22:00-06:00 "
        ]
    );
}

/// The largest dates of the format stand for "without end".
#[test]
fn an_event_without_end() {
    for (start, end) in [
        ("DTSTART:20261201T090000Z", "DTEND:99991231T235959Z"),
        (
            "DTSTART;TZID=America/New_York:20261201T090000",
            "DTEND;TZID=America/New_York:99991231T235959",
        ),
        ("DTSTART;VALUE=DATE:20261201", "DTEND;VALUE=DATE:99991231"),
    ] {
        let days = dates(&format!("{start}\n{end}"), NEW_YEAR);
        assert_eq!(days, ["2026-12-01"], "{end}");
    }
}

const CUSTOMIZED: &str = "BEGIN:VTIMEZONE
    TZID:Customized Time Zone
    BEGIN:STANDARD
    DTSTART:16010101T020000
    TZOFFSETFROM:-0400
    TZOFFSETTO:-0500
    RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=1SU;BYMONTH=11
    END:STANDARD
    BEGIN:DAYLIGHT
    DTSTART:16010101T020000
    TZOFFSETFROM:-0500
    TZOFFSETTO:-0400
    RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=2SU;BYMONTH=3
    END:DAYLIGHT
    END:VTIMEZONE
    ";
const OFFICE: &str = "BEGIN:VTIMEZONE
    TZID:Office
    BEGIN:STANDARD
    DTSTART:19700101T000000
    TZOFFSETFROM:+0530
    TZOFFSETTO:+0530
    END:STANDARD
    END:VTIMEZONE
    ";
/// Its last part ended long ago.
const BERLIN_BY_ITS_WINDOWS_LABEL: &str = "BEGIN:VTIMEZONE
    TZID:(UTC+01:00) Amsterdam\\, Berlin\\, Bern\\, Rome\\, Stockholm\\, Vienna
    BEGIN:STANDARD
    DTSTART:16010101T030000
    TZOFFSETFROM:+0200
    TZOFFSETTO:+0100
    RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10
    END:STANDARD
    BEGIN:DAYLIGHT
    DTSTART:19810329T020000
    TZOFFSETFROM:+0100
    TZOFFSETTO:+0200
    RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3
    END:DAYLIGHT
    BEGIN:DAYLIGHT
    DTSTART:19800406T020000
    TZOFFSETFROM:+0100
    TZOFFSETTO:+0300
    RRULE:FREQ=YEARLY;BYDAY=1SU;BYMONTH=4;UNTIL=19800406T010000Z
    END:DAYLIGHT
    END:VTIMEZONE
    ";
/// It had summer time once.
const ABOLISHED: &str = "BEGIN:VTIMEZONE
    TZID:Quiet Zone
    BEGIN:DAYLIGHT
    DTSTART:20050327T020000
    TZOFFSETFROM:+0300
    TZOFFSETTO:+0400
    RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3;UNTIL=20100327T230000Z
    END:DAYLIGHT
    BEGIN:STANDARD
    DTSTART:20051030T030000
    TZOFFSETFROM:+0400
    TZOFFSETTO:+0300
    RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10;UNTIL=20101030T230000Z
    END:STANDARD
    END:VTIMEZONE
    ";

#[test]
fn zones_by_every_name() {
    let label = "(UTC+01:00) Amsterdam, Berlin, Bern, Rome, Stockholm, Vienna";
    for (name, rules, day, expected) in [
        (
            "W. Europe Standard Time",
            "",
            "20261230",
            "2026-12-30T08:00:00Z",
        ),
        (
            "Eastern Standard Time",
            "",
            "20261230",
            "2026-12-30T14:00:00Z",
        ),
        (
            "/freeassociation.sourceforge.net/Europe/London",
            "",
            "20261230",
            "2026-12-30T09:00:00Z",
        ),
        (
            "/x.example/America/Argentina/Buenos_Aires",
            "",
            "20261230",
            "2026-12-30T12:00:00Z",
        ),
        ("US/Pacific", "", "20261230", "2026-12-30T17:00:00Z"),
        (
            "Customized Time Zone",
            CUSTOMIZED,
            "20261230",
            "2026-12-30T14:00:00Z",
        ),
        (
            "Customized Time Zone",
            CUSTOMIZED,
            "20260701",
            "2026-07-01T13:00:00Z",
        ),
        (
            "Customized Time Zone",
            CUSTOMIZED,
            "20260307",
            "2026-03-07T14:00:00Z",
        ),
        (
            "Customized Time Zone",
            CUSTOMIZED,
            "20260309",
            "2026-03-09T13:00:00Z",
        ),
        ("Office", OFFICE, "20261230", "2026-12-30T03:30:00Z"),
        (
            label,
            BERLIN_BY_ITS_WINDOWS_LABEL,
            "20261230",
            "2026-12-30T08:00:00Z",
        ),
        (
            label,
            BERLIN_BY_ITS_WINDOWS_LABEL,
            "20260327",
            "2026-03-27T08:00:00Z",
        ),
        (
            label,
            BERLIN_BY_ITS_WINDOWS_LABEL,
            "20260330",
            "2026-03-30T07:00:00Z",
        ),
        ("Quiet Zone", ABOLISHED, "20260701", "2026-07-01T06:00:00Z"),
        ("Nowhere", "", "20261230", "2026-12-30T00:00:00Z"),
    ] {
        let event = event(&format!("DTSTART;TZID=\"{name}\":{day}T090000"));
        for body in [format!("{rules}{event}"), format!("{event}{rules}")] {
            let events = read(
                calendar(&body).as_bytes(),
                "Asia/Tokyo",
                ["2026-01-01", "2027-02-01"],
            );
            assert_eq!(events[0].start.unwrap().to_string(), expected, "{name}");
        }
    }
}

/// The events of an account come as many files in one feed.
#[test]
fn every_file_has_its_own_zones() {
    let own = |offset: &str| {
        let part = format!("DTSTART:19700101T000000\nTZOFFSETFROM:{offset}\nTZOFFSETTO:{offset}");
        let zone = "BEGIN:VTIMEZONE\nTZID:Customized Time Zone\nBEGIN:STANDARD";
        let event = event("DTSTART;TZID=Customized Time Zone:20261230T090000");
        calendar(&format!(
            "{zone}\n{part}\nEND:STANDARD\nEND:VTIMEZONE\n{event}"
        ))
    };
    let feed = own("-0500") + &own("+0100");
    let events = read(feed.as_bytes(), BERLIN, NEW_YEAR);
    let starts = events.iter().map(|event| event.start.unwrap().to_string());
    assert_eq!(
        starts.collect::<Vec<_>>(),
        ["2026-12-30T08:00:00Z", "2026-12-30T14:00:00Z"]
    );
}

// Repeats

#[test]
fn simple_rules() {
    let every_other_week = "DTSTART;VALUE=DATE:20261213\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=SU,WE";
    for (lines, expected) in [
        (
            "DTSTART;VALUE=DATE:20261220\nRRULE:FREQ=DAILY;INTERVAL=5".to_owned(),
            &["2026-12-30", "2027-01-04", "2027-01-09"][..],
        ),
        (
            "DTSTART;VALUE=DATE:20261202\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR".to_owned(),
            &[
                "2026-12-30",
                "2027-01-01",
                "2027-01-04",
                "2027-01-06",
                "2027-01-08",
            ],
        ),
        (
            "DTSTART;VALUE=DATE:20261203\nRRULE:FREQ=WEEKLY".to_owned(),
            &["2026-12-31", "2027-01-07"],
        ),
        (
            format!("{every_other_week};WKST=SU"),
            &["2026-12-30", "2027-01-10"],
        ),
        (
            format!("{every_other_week};WKST=MO"),
            &["2027-01-06", "2027-01-10"],
        ),
        (every_other_week.to_owned(), &["2027-01-06", "2027-01-10"]),
        (
            "DTSTART;VALUE=DATE:16041231\nRRULE:FREQ=YEARLY".to_owned(),
            &["2026-12-31"],
        ),
    ] {
        assert_eq!(dates(&lines, NEW_YEAR), expected, "{lines}");
    }
}

/// Some are examples of RFC 5545.
#[test]
fn monthly_and_yearly_rules() {
    const MONTHS: [&str; 2] = ["2026-12-29", "2027-05-01"];
    for (start, rule, span, expected) in [
        (
            "20260105",
            "FREQ=MONTHLY;BYDAY=1MO",
            NEW_YEAR,
            &["2027-01-04"][..],
        ),
        (
            "20260130",
            "FREQ=MONTHLY;BYDAY=-1FR",
            MONTHS,
            &["2027-01-29", "2027-02-26", "2027-03-26", "2027-04-30"],
        ),
        (
            "20261031",
            "FREQ=MONTHLY;BYMONTHDAY=31",
            MONTHS,
            &["2026-12-31", "2027-01-31", "2027-03-31"],
        ),
        (
            "20261031",
            "FREQ=MONTHLY",
            MONTHS,
            &["2026-12-31", "2027-01-31", "2027-03-31"],
        ),
        (
            "20260131",
            "FREQ=MONTHLY;BYMONTHDAY=-1",
            MONTHS,
            &[
                "2026-12-31",
                "2027-01-31",
                "2027-02-28",
                "2027-03-31",
                "2027-04-30",
            ],
        ),
        (
            "20260130",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
            MONTHS,
            &[
                "2026-12-31",
                "2027-01-29",
                "2027-02-26",
                "2027-03-31",
                "2027-04-30",
            ],
        ),
        (
            "19980213",
            "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13",
            ["1998-01-01", "2001-01-01"],
            &[
                "1998-02-13",
                "1998-03-13",
                "1998-11-13",
                "1999-08-13",
                "2000-10-13",
            ],
        ),
        (
            "20260106",
            "FREQ=YEARLY;BYMONTH=1;BYDAY=1TU",
            ["2027-01-01", "2028-02-01"],
            &["2027-01-05", "2028-01-04"],
        ),
        (
            "19970610",
            "FREQ=YEARLY;COUNT=5;BYMONTH=6,7",
            ["1997-01-01", "2001-01-01"],
            &[
                "1997-06-10",
                "1997-07-10",
                "1998-06-10",
                "1998-07-10",
                "1999-06-10",
            ],
        ),
        (
            "19970519",
            "FREQ=YEARLY;BYDAY=20MO",
            ["1997-01-01", "2000-01-01"],
            &["1997-05-19", "1998-05-18", "1999-05-17"],
        ),
        (
            "19961105",
            "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8",
            ["1996-01-01", "2005-01-01"],
            &["1996-11-05", "2000-11-07", "2004-11-02"],
        ),
        (
            "20240229",
            "FREQ=YEARLY",
            ["2025-01-01", "2033-01-01"],
            &["2028-02-29", "2032-02-29"],
        ),
    ] {
        let lines = format!("DTSTART;VALUE=DATE:{start}\nRRULE:{rule}");
        assert_eq!(dates(&lines, span), expected, "{rule}");
    }
}

#[test]
fn rules_end() {
    let timed = "DTSTART;TZID=Europe/Berlin:20261229T180000\nRRULE:FREQ=DAILY";
    let all_day = "DTSTART;VALUE=DATE:20261229\nRRULE:FREQ=DAILY";
    let three = &["2026-12-29", "2026-12-30", "2026-12-31"][..];
    for (lines, expected) in [
        (
            "DTSTART;VALUE=DATE:20261228\nRRULE:FREQ=DAILY;COUNT=5\nEXDATE;VALUE=DATE:20261230"
                .to_owned(),
            &["2026-12-29", "2026-12-31", "2027-01-01"][..],
        ),
        (format!("{timed};COUNT=3"), three),
        (format!("{timed};UNTIL=20261231T170000Z"), three),
        (format!("{timed};UNTIL=20261231T165959Z"), &three[..2]),
        (format!("{timed};UNTIL=20261231T180000"), three),
        (format!("{timed};UNTIL=20261231"), three),
        (
            format!("{timed};INTERVAL=9;UNTIL=99991231T235959Z"),
            &["2026-12-29", "2027-01-07"],
        ),
        (format!("{all_day};UNTIL=20261231"), three),
        (format!("{all_day};UNTIL=20261231T000000Z"), three),
    ] {
        assert_eq!(dates(&lines, NEW_YEAR), expected, "{lines}");
    }
}

#[test]
fn repeats_keep_their_local_time() {
    let weekly = "DTSTART;TZID=Europe/Berlin:20261019T090000\nRRULE:FREQ=WEEKLY;COUNT=2";
    assert_eq!(
        starts(weekly, BERLIN, ["2026-10-01", "2026-11-01"]),
        ["2026-10-19T07:00:00Z", "2026-10-26T08:00:00Z"]
    );
    let daily = "DTSTART;TZID=Europe/Berlin:20260101T023000\nRRULE:FREQ=DAILY";
    assert_eq!(
        starts(daily, BERLIN, ["2026-03-28", "2026-03-31"]),
        [
            "2026-03-28T01:30:00Z",
            "2026-03-29T01:30:00Z",
            "2026-03-30T00:30:00Z"
        ]
    );
}

/// The local day of a repeat need not be that of the event's own zone.
#[test]
fn repeats_from_the_other_side_of_the_world() {
    let lines = "DTSTART;TZID=Pacific/Auckland:20260101T080000\nRRULE:FREQ=DAILY";
    assert_eq!(
        starts(lines, "America/Los_Angeles", ["2026-06-01", "2026-06-03"]),
        ["2026-06-01T20:00:00Z", "2026-06-02T20:00:00Z"]
    );
    let long = "DTSTART;VALUE=DATE:20250110\nDURATION:P30D\nRRULE:FREQ=YEARLY";
    assert_eq!(dates(long, ["2027-02-08", "2027-02-09"]), ["2027-01-10"]);
}

#[test]
fn days_are_removed_and_added() {
    let daily = "DTSTART;TZID=Europe/Berlin:20261229T090000\nRRULE:FREQ=DAILY;COUNT=5";
    for (lines, expected) in [
        (
            "EXDATE;TZID=Europe/Berlin:20261230T090000",
            &["29", "31", "01", "02"][..],
        ),
        ("EXDATE:20261230T080000Z", &["29", "31", "01", "02"]),
        (
            "EXDATE;TZID=America/New_York:20261230T030000",
            &["29", "31", "01", "02"],
        ),
        (
            "EXDATE:20261230T080000Z,20261231T080000Z",
            &["29", "01", "02"],
        ),
        (
            "EXDATE:20261230T080000Z\nEXDATE:20270102T080000Z",
            &["29", "31", "01"],
        ),
        (
            "RDATE;TZID=Europe/Berlin:20270105T100000",
            &["29", "30", "31", "01", "02", "05"],
        ),
        (
            "RDATE:20270102T080000Z,20270105T080000Z",
            &["29", "30", "31", "01", "02", "05"],
        ),
        (
            "RDATE;VALUE=PERIOD:20270105T080000Z/20270105T090000Z",
            &["29", "30", "31", "01", "02", "05"],
        ),
    ] {
        let days = dates(&format!("{daily}\n{lines}"), NEW_YEAR);
        let days: Vec<_> = days.iter().map(|day| &day[8..]).collect();
        assert_eq!(days, expected, "{lines}");
    }
    let by_dates = "DTSTART:20261229T090000Z\nRRULE:FREQ=DAILY;COUNT=2
        EXDATE;VALUE=DATE:20261230\nRDATE;VALUE=DATE:20270105";
    assert_eq!(
        seen(&event(by_dates)),
        ["2026-12-29 10:00-10:00 ", "2027-01-05 10:00-10:00 "]
    );
    let all_day = "DTSTART;VALUE=DATE:20261229\nRRULE:FREQ=DAILY;COUNT=4
        EXDATE;VALUE=DATE:20261230,20261231\nRDATE;VALUE=DATE:20270105";
    assert_eq!(
        dates(all_day, NEW_YEAR),
        ["2026-12-29", "2027-01-01", "2027-01-05"]
    );
}

/// Every Tuesday at 18:00.
const CHOIR: &str = "BEGIN:VEVENT
    UID:choir
    DTSTART;TZID=Europe/Berlin:20261201T180000
    DTEND;TZID=Europe/Berlin:20261201T190000
    RRULE:FREQ=WEEKLY
    SUMMARY:Choir
    END:VEVENT
    ";

/// `CHOIR` with a replacement before it, and then after it.
fn choir_with(lines: &str) -> [Vec<String>; 2] {
    let moved = event(&format!("UID:choir\n{lines}"));
    [
        seen(&format!("{moved}{CHOIR}")),
        seen(&format!("{CHOIR}{moved}")),
    ]
}

#[test]
fn a_moved_event_is_shown_once() {
    let changed = "DTSTART;TZID=Europe/Berlin:20261230T190000\nSUMMARY:Concert";
    for old in [
        "RECURRENCE-ID:20261229T170000Z",
        "RECURRENCE-ID;TZID=Europe/Berlin:20261229T180000",
        "RECURRENCE-ID;TZID=America/New_York:20261229T120000",
        "RECURRENCE-ID;VALUE=DATE:20261229",
    ] {
        for seen in choir_with(&format!("{old}\n{changed}")) {
            assert_eq!(
                seen,
                [
                    "2026-12-30 19:00-19:00 Concert",
                    "2027-01-05 18:00-19:00 Choir"
                ],
                "{old}"
            );
        }
    }
    let into = "RECURRENCE-ID:20261222T170000Z\nDTSTART:20261231T170000Z\nSUMMARY:Late";
    for seen in choir_with(into) {
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[1], "2026-12-31 18:00-18:00 Late");
    }
    let out_of = "RECURRENCE-ID:20261229T170000Z\nDTSTART:20270201T170000Z\nSUMMARY:Late";
    for seen in choir_with(out_of) {
        assert_eq!(seen, ["2027-01-05 18:00-19:00 Choir"]);
    }
    let alone = event(&format!(
        "UID:other\nRECURRENCE-ID:20261229T170000Z\n{changed}"
    ));
    assert_eq!(seen(&alone), ["2026-12-30 19:00-19:00 Concert"]);
}

#[test]
fn a_moved_day_is_shown_once() {
    let series =
        "BEGIN:VEVENT\nUID:a\nDTSTART;VALUE=DATE:20261229\nRRULE:FREQ=WEEKLY\nEND:VEVENT\n";
    let moved = event("UID:a\nRECURRENCE-ID;VALUE=DATE:20270105\nDTSTART;VALUE=DATE:20270106");
    assert_eq!(
        seen(&format!("{series}{moved}")),
        ["2026-12-29 ", "2027-01-06 "]
    );
}

#[test]
fn cancelled_events_are_left_out() {
    let one = "DTSTART:20261230T090000Z\nSTATUS:CANCELLED";
    assert!(seen(&event(one)).is_empty());
    assert!(seen(&event(&format!("{one}\nRRULE:FREQ=DAILY"))).is_empty());
    let day = "RECURRENCE-ID:20261229T170000Z\nDTSTART:20261229T170000Z\nSTATUS:CANCELLED";
    for seen in choir_with(day) {
        assert_eq!(seen, ["2027-01-05 18:00-19:00 Choir"]);
    }
    let kept = "DTSTART:20261230T090000Z\nSTATUS:TENTATIVE";
    assert_eq!(seen(&event(kept)).len(), 1);
}

/// A known limit: the big three begin a new series instead.
#[test]
fn this_and_future_changes_only_that_day() {
    let changed = "RECURRENCE-ID;RANGE=THISANDFUTURE:20261229T170000Z
        DTSTART:20261229T180000Z\nSUMMARY:Later";
    for seen in choir_with(changed) {
        assert_eq!(
            seen,
            [
                "2026-12-29 19:00-19:00 Later",
                "2027-01-05 18:00-19:00 Choir"
            ]
        );
    }
}

#[test]
fn a_rule_we_do_not_know_happens_once() {
    for rule in [
        "FREQ=HOURLY",
        "FREQ=YEARLY;BYWEEKNO=1",
        "FREQ=DAILY;BYHOUR=9,12",
        "FREQ=DAILY;BYHOUR=9",
        "FREQ=SOMETIMES",
        "BYDAY=MO",
        "",
    ] {
        let lines = format!("DTSTART;VALUE=DATE:20261230\nRRULE:{rule}");
        assert_eq!(dates(&lines, NEW_YEAR), ["2026-12-30"], "{rule}");
    }
}

#[test]
fn a_rule_may_repeat_the_time_of_the_start() {
    let rule = |time| {
        format!("DTSTART;TZID=Europe/Berlin:20261229T090500\nRRULE:FREQ=WEEKLY;BYDAY=TU,WE;{time}")
    };
    let both = ["2026-12-29", "2026-12-30", "2027-01-05", "2027-01-06"];
    let time = rule("BYHOUR=9;BYMINUTE=5;BYSECOND=0");
    assert_eq!(dates(&time, NEW_YEAR), both);
    for time in ["BYHOUR=10", "BYHOUR=9;BYMINUTE=0", "BYHOUR=9,10"] {
        assert_eq!(dates(&rule(time), NEW_YEAR), both[..1], "{time}");
    }
}

#[test]
fn the_same_entry_is_shown_once() {
    let choir =
        "DTSTART;TZID=Europe/Berlin:20261229T180000\nDTEND;TZID=Europe/Berlin:20261229T200000";
    let events = [
        &format!("UID:1\n{choir}\nSUMMARY:Choir"),
        &format!("UID:2\n{choir}\nSUMMARY:Choir\nLOCATION:Town hall"),
        "UID:3\nDTSTART:20261229T170000Z\nDURATION:PT2H\nSUMMARY:Choir\nRRULE:FREQ=WEEKLY",
        "UID:4\nDTSTART:20261229T170000Z\nDURATION:PT3H\nSUMMARY:Choir",
        &format!("UID:5\n{choir}\nSUMMARY:Dinner"),
        "UID:6\nDTSTART;VALUE=DATE:20261231\nSUMMARY:New Year's Eve",
        "UID:7\nDTSTART;VALUE=DATE:20261231\nSUMMARY:New Year's Eve",
    ];
    let body: String = events.map(event).concat();
    assert_eq!(
        seen(&body),
        [
            "2026-12-29 18:00-20:00 Choir",
            "2026-12-29 18:00-21:00 Choir",
            "2026-12-29 18:00-20:00 Dinner",
            "2026-12-31 New Year's Eve",
            "2027-01-05 18:00-20:00 Choir",
        ]
    );
    let events = read(calendar(&body).as_bytes(), BERLIN, NEW_YEAR);
    assert_eq!(events[0].location.as_deref(), Some("Town hall"));
}

// Limits

#[test]
fn nonsense_costs_one_event() {
    let good = event("DTSTART:20261230T090000Z\nSUMMARY:Good");
    let start = "DTSTART;VALUE=DATE:20261229";
    for lines in [
        "SUMMARY:No start",
        "DTSTART:yesterday",
        "DTSTART:",
        "DTSTART:20261330T090000Z",
        "DTSTART:99991231T235959Z\nDTEND:99991231T235959Z",
        "DTSTART;VALUE=DATE:99991231\nRRULE:FREQ=DAILY",
        &format!("{start}\nRRULE:FREQ=DAILY;INTERVAL=0"),
        &format!("{start}\nRRULE:FREQ=DAILY;INTERVAL=99999992"),
        &format!("{start}\nRRULE:FREQ=WEEKLY;INTERVAL=4294967295;COUNT=9"),
        &format!("{start}\nRRULE:FREQ=MONTHLY;INTERVAL=4294967295"),
        &format!("{start}\nRRULE:FREQ=YEARLY;INTERVAL=99999999999999999999"),
        &format!("{start}\nRRULE:FREQ=YEARLY;BYMONTH=77"),
        &format!("{start}\nRRULE:FREQ=WEEKLY;BYDAY=9"),
        &format!("{start}\nRRULE:FREQ=MONTHLY;BYDAY=ü"),
        &format!("{start}\nRRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30"),
        &format!("{start}\nRRULE:FREQ=MONTHLY;BYDAY=MO;BYSETPOS=300"),
        &format!("{start}\nDURATION:P99999999999W"),
        &format!("{start}\nDURATION:P9999999D\nRRULE:FREQ=YEARLY"),
    ] {
        let bad = event(lines);
        for body in [format!("{good}{bad}"), format!("{bad}{good}")] {
            let titles = titles(calendar(&body).as_bytes());
            assert!(titles.contains(&"Good".to_owned()), "{lines}");
        }
    }
    // Without its end, an event does not take the next one with it.
    let unfinished = "BEGIN:VEVENT\nSUMMARY:Bad\nBEGIN:VALARM\n";
    assert_eq!(
        titles(calendar(&format!("{unfinished}{good}")).as_bytes()),
        ["Good"]
    );
}

#[test]
fn a_damaged_feed_does_no_harm() {
    let place = zone(BERLIN).unwrap();
    let rules = "DTSTART;TZID=Office:20261229T090000\nDURATION:P1DT2H\nEXDATE:20270101T033000Z
        RRULE:FREQ=MONTHLY;INTERVAL=1;BYDAY=-1TU,MO;BYMONTHDAY=2,-3;BYMONTH=1,12;BYSETPOS=-1;COUNT=9";
    let own = calendar(&format!("{OFFICE}{CUSTOMIZED}{}", event(rules)));
    for feed in [GOOGLE, APPLE, OUTLOOK, &own] {
        for at in 0..feed.len() {
            let cut = &feed.as_bytes()[..at];
            let mut changed = feed.as_bytes().to_vec();
            changed[at] = b'9';
            for feed in [cut, &changed] {
                let _ = ical::read(feed, "Home", &place, days(NEW_YEAR));
            }
        }
    }
}

#[test]
fn a_feed_cannot_ask_for_endless_work() {
    let since_the_year_1 = event("DTSTART:00010101T090000Z\nRRULE:FREQ=DAILY;COUNT=9000000");
    let endless = event("DTSTART:20260101T090000Z\nRRULE:FREQ=DAILY");
    let long = event("DTSTART:00010101T090000Z\nDURATION:P3000000D\nRRULE:FREQ=DAILY");
    let single = event("DTSTART:20261230T090000Z");
    let many_days = format!("BYDAY=MO{}", ",MO".repeat(1_000_000));
    let many_rules = event(&format!(
        "DTSTART:00010101T090000Z\nRRULE:FREQ=DAILY;{many_days}"
    ));
    let changed = event("DTSTART:20260101T090000Z\nRECURRENCE-ID:20260101T090000Z");
    let ended = event("DTSTART:20260101T090000Z\nRRULE:FREQ=DAILY;COUNT=1");
    let zone_of = |n| event(&format!("DTSTART;TZID=Zone {n}:20260101T090000"));
    for body in [
        since_the_year_1.repeat(200),
        endless.repeat(30_000),
        long,
        single.repeat(100_000),
        many_rules,
        changed.repeat(20_000) + &ended.repeat(20_000),
        (0..100_000).map(zone_of).collect(),
    ] {
        let feed = calendar(&body);
        let place = zone(BERLIN).unwrap();
        let span = days(["2026-12-29", "2027-04-08"]);
        let error = ical::read(feed.as_bytes(), "Home", &place, span).unwrap_err();
        assert_eq!(error, "this calendar is too much work");
    }
}

/// Hours of work for a feed of 8 MB, if each end read the part before it again.
#[test]
fn a_zone_reads_its_parts_once() {
    let part = format!(
        "BEGIN:STANDARD\nDTSTART:20200101\nRRULE:FREQ=YEARLY;BYDAY=MO{}",
        ",MO".repeat(100_000)
    );
    let ends = "END:STANDARD\n".repeat(50_000);
    let feed = calendar(&format!("BEGIN:VTIMEZONE\n{part}\n{ends}END:VTIMEZONE"));
    let started = Instant::now();
    assert!(read(feed.as_bytes(), BERLIN, NEW_YEAR).is_empty());
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_feed_that_is_too_large_is_refused() {
    let feed = vec![b'\n'; LARGEST + 1];
    let error = ical::read(&feed, "Home", &zone(BERLIN).unwrap(), days(NEW_YEAR));
    assert_eq!(error.unwrap_err(), "this calendar is larger than 8 MB");
}

// Feeds in the style of the big three

#[test]
fn feeds_of_the_big_three() {
    let seen = |feed: &str| {
        let events = read(feed.replace('\n', "\r\n").as_bytes(), BERLIN, NEW_YEAR);
        let lines = events.iter().map(|event| written(event, BERLIN));
        lines.collect::<Vec<_>>()
    };
    assert_eq!(
        seen(GOOGLE),
        [
            "2026-12-29 18:30-20:00 Dinner, at home; bring bread",
            "2026-12-30 17:00-17:45 Call across the ocean",
            "2026-12-31 Spring cleaning",
            "2027-01-05 18:00-19:30 Choir",
            "2027-01-07 19:00-20:30 Choir on Thursday",
        ]
    );
    assert_eq!(
        seen(APPLE),
        [
            "2026-12-27/2027-01-02 Winter holidays",
            "2026-12-30 09:00-09:30 Swimming",
            "2027-01-02 Birthday of a friend",
            "2027-01-06 11:00-11:30 Swimming, later",
        ]
    );
    assert_eq!(
        seen(OUTLOOK),
        [
            "2026-12-29 14:00-15:00 Review",
            "2026-12-31 Office closed",
            "2027-01-04 09:30-10:00 Weekly meeting",
            "2027-01-06 13:00-13:30 Weekly meeting",
        ]
    );
}

// Links

const NOW: &str = "2026-12-29T12:00:00Z";

/// Answers by the last part of an address.
struct Known(Vec<(&'static str, Result<String, ErrorKind>)>);

impl Fetch for Known {
    fn fetch(&self, request: &FetchRequest) -> Result<Vec<u8>, FetchError> {
        let site = Site::of(&request.url).unwrap();
        assert_eq!(
            (&request.sites, &request.at_home),
            (&vec![site], &request.sites)
        );
        assert_eq!(
            (request.format, request.largest),
            (Format::Calendar, LARGEST)
        );
        let known = self.0.iter().find(|(end, _)| request.url.ends_with(end));
        let (_, answer) = known.unwrap();
        let answer = answer.clone().map(String::into_bytes);
        answer.map_err(|kind| FetchError::new(kind, "a.example: it failed"))
    }
}

fn link(name: &str) -> Link {
    Link::new(&format!("https://a.example/secret/{name}")).unwrap()
}

/// On a server of one's own, with a certificate.
#[test]
fn a_calendar_at_home_by_https_still_opens() {
    let link = Link::new("https://192.168.1.5/family.ics").unwrap();
    let request = ical::request(&link).unwrap();
    let site = Site::of(&request.url).unwrap();
    assert!(site.https && request.at_home.contains(&site));
    let place = where_is("192.168.1.5".parse().unwrap(), None);
    assert!(may_connect(site.https, true, place, Reach::Home));
}

fn fetch_all(
    answers: Vec<(&'static str, Result<String, ErrorKind>)>,
) -> (Option<Calendars>, Vec<(String, Broken)>) {
    let calendars: Vec<_> = answers
        .iter()
        .map(|(name, _)| Calendar {
            name: (*name).to_owned(),
            source: Source::Link(link(name)),
        })
        .collect();
    around(&Known(answers), |around| load_all(around, &calendars))
}

fn try_link(answer: Result<String, ErrorKind>) -> Result<Trial, Fault> {
    let source = Source::Link(link("x"));
    around(&Known(vec![("x", answer)]), |around| {
        try_one(around, &source)
    })
}

fn around<T>(fetch: &dyn Fetch, ask: impl FnOnce(&Around) -> T) -> T {
    ask(&Around {
        fetch,
        accounts: &[],
        data: Path::new(""),
        lang: "en",
        place: &zone(BERLIN).unwrap(),
        now: NOW.parse().unwrap(),
        kept: &holidays::Known::default(),
    })
}

const PAGE: &str = "\r\n<!DOCTYPE html><html><body>Sign in</body></html>";

#[test]
fn a_calendar_says_its_name() {
    let dentist = event("X-WR-CALNAME:Inside\nNAME:Inside\nDTSTART:20261230T090000Z");
    for (lines, name) in [
        ("X-WR-CALNAME:Family\\, home", Some("Family, home")),
        ("X-WR-CALNAME:Fam\r\n ily", Some("Family")),
        ("NAME:Work\nX-WR-CALNAME:Family", Some("Family")),
        ("X-WR-CALNAME:\nNAME;LANGUAGE=en:Work", Some("Work")),
        ("NAME:", None),
        ("X-WR-CALDESC:Family", None),
    ] {
        for body in [format!("{lines}\n{dentist}"), format!("{dentist}{lines}")] {
            let feed = calendar(&body.replace("\r\n ", "\u{1}")).replace('\u{1}', "\r\n ");
            for feed in [format!("\u{feff}{feed}"), feed] {
                assert_eq!(ical::name(feed.as_bytes()).as_deref(), name, "{body}");
            }
        }
    }
}

#[test]
fn a_link_is_tried() {
    let feed = calendar(&format!(
        "X-WR-CALNAME:Family\n{}{}{}{}",
        event("SUMMARY:Later\nDTSTART:20261230T090000Z"),
        event("SUMMARY:Over\nDTSTART:20261229T090000Z"),
        event("SUMMARY:Soon\nDTSTART:20261229T130000Z"),
        event("SUMMARY:Far\nDTSTART:20280101T130000Z"),
    ));
    let trial = try_link(Ok(feed)).unwrap();
    let titles = trial.events.iter().map(|event| &event.title);
    assert_eq!(titles.collect::<Vec<_>>(), ["Soon", "Later"]);
    assert_eq!((trial.name.as_deref(), trial.last), (Some("Family"), None));

    let failed = |kind| Err(kind);
    for (answer, fault) in [
        (failed(ErrorKind::OtherType), Fault::WebPage),
        (failed(ErrorKind::OtherSite), Fault::WebPage),
        (Ok(PAGE.to_owned()), Fault::WebPage),
        (Ok(format!("\u{feff}{PAGE}")), Fault::WebPage),
        (Ok("Hello".to_owned()), Fault::NotACalendar),
        (Ok(String::new()), Fault::NotACalendar),
        (failed(ErrorKind::Status(404)), Fault::NotFound),
        (failed(ErrorKind::Status(410)), Fault::NotFound),
        (failed(ErrorKind::Status(401)), Fault::Forbidden),
        (failed(ErrorKind::Status(403)), Fault::Forbidden),
        (failed(ErrorKind::Status(500)), Fault::Status(500)),
        (failed(ErrorKind::NoAnswer), Fault::NoAnswer),
        (failed(ErrorKind::TooLarge), Fault::TooLarge),
        (Ok(too_much_work()), Fault::TooLarge),
    ] {
        assert_eq!(try_link(answer), Err(fault));
    }
    let nobody = Source::Link(Link::new("https:///secret").unwrap());
    let nobody = around(&Known(Vec::new()), |around| try_one(around, &nobody));
    assert_eq!(nobody, Err(Fault::NoAnswer));
}

fn too_much_work() -> String {
    calendar(&event("DTSTART:20260101T090000Z\nRRULE:FREQ=DAILY").repeat(30_000))
}

#[test]
fn a_calendar_without_coming_events_is_no_fault() {
    for (events, last) in [
        (vec![], None),
        (vec!["DTSTART:20261229T110000Z"], Some("2026-12-29")),
        (
            vec![
                "DTSTART;VALUE=DATE:20250503\nDTEND;VALUE=DATE:20250505",
                "DTSTART:20250101T090000Z",
            ],
            Some("2025-05-04"),
        ),
        (
            vec!["DTSTART:20200101T090000Z\nRRULE:FREQ=WEEKLY;COUNT=3"],
            Some("2020-01-15"),
        ),
        (vec!["DTSTART;VALUE=DATE:19500101"], Some("1950-01-01")),
        (vec!["DTSTART:20280101T090000Z"], None),
    ] {
        let feed = calendar(&events.iter().map(|lines| event(lines)).collect::<String>());
        let trial = try_link(Ok(feed.clone())).unwrap();
        assert!(trial.events.is_empty(), "{events:?}");
        let last = last.map(|day| day.parse().unwrap());
        assert_eq!(trial.last, last, "{events:?}");

        let (calendars, problems) = fetch_all(vec![("Home", Ok(feed))]);
        let calendars = calendars.unwrap();
        assert_eq!(calendars.names, ["Home"]);
        assert!(calendars.missing.is_empty() && problems.is_empty());
    }
}

#[test]
fn one_broken_calendar_does_not_hide_the_others() {
    let choir = calendar(&event("SUMMARY:Choir\nDTSTART:20261229T170000Z").repeat(2));
    let over = calendar(
        &[
            "SUMMARY:Over\nDTSTART:20261229T090000Z",
            "SUMMARY:Standup\nDTSTART:20261230T080000Z",
        ]
        .map(event)
        .concat(),
    );
    let (calendars, problems) = fetch_all(vec![
        ("Home", Ok(choir.clone())),
        ("Club", Err(ErrorKind::Status(404))),
        ("Work", Ok(over + &choir)),
    ]);
    let calendars = calendars.unwrap();
    assert_eq!(calendars.names, ["Home", "Club", "Work"]);
    assert_eq!(calendars.missing, ["Club"]);
    let events = calendars.events.iter();
    let events = events.map(|event| (event.calendar.as_str(), event.title.as_str()));
    assert_eq!(
        events.collect::<Vec<_>>(),
        [("Home", "Choir"), ("Work", "Choir"), ("Work", "Standup")]
    );
    let broken = |name: &str, fault, text: &str| (name.to_owned(), (fault, text.to_owned()));
    let gone = "a.example: it failed, check that the calendar is still published";
    let gone = broken("Club", Fault::NotFound, gone);
    assert_eq!(problems, slice::from_ref(&gone));

    let (calendars, problems) = fetch_all(vec![
        ("Club", Err(ErrorKind::Status(404))),
        ("Work", Err(ErrorKind::NoAnswer)),
    ]);
    let silent = broken("Work", Fault::NoAnswer, "a.example: it failed");
    assert_eq!((calendars, problems), (None, vec![gone, silent]));
}

#[test]
fn a_broken_calendar_says_what_to_do() {
    let published = ", check that the calendar is still published";
    let failed = "it failed";
    let large = "\n".repeat(LARGEST + 1);
    for (answer, detail, advice) in [
        (Err(ErrorKind::Status(500)), failed, published),
        (Err(ErrorKind::OtherType), failed, published),
        (Err(ErrorKind::OtherSite), failed, published),
        (Err(ErrorKind::NoAnswer), failed, ""),
        (Err(ErrorKind::TooLarge), failed, ""),
        (Ok(PAGE.to_owned()), "this is a web page", published),
        (Ok("Hello".to_owned()), "this is not a calendar", published),
        (Ok(too_much_work()), "this calendar is too much work", ""),
        (Ok(large), "this calendar is larger than 8 MB", ""),
    ] {
        let (_, problems) = fetch_all(vec![("Work", answer)]);
        let [(_, (_, text))] = &problems[..] else {
            panic!("{problems:?}")
        };
        assert_eq!(*text, format!("a.example: {detail}{advice}"));
    }
}

#[test]
fn a_calendar_is_read_for_its_days() {
    let daily = calendar(&event("DTSTART:20260101T090000Z\nRRULE:FREQ=DAILY"));
    let (calendars, _) = fetch_all(vec![("Home", Ok(daily))]);
    let events = calendars.unwrap().events;
    assert_eq!(events.len() as i64, DAYS - 1); // today's is over
    assert_eq!(events[0].first.to_string(), "2026-12-30");
    let many = |n| event(&format!("DTSTART:20261230T090000Z\nSUMMARY:Event {n}"));
    let many = calendar(&(0..=MOST_EVENTS).map(many).collect::<String>());
    let trial = try_link(Ok(many)).unwrap();
    assert_eq!(trial.events.len(), MOST_EVENTS);
}

#[test]
fn a_shared_feed_tells_nothing_personal() {
    let feed = "
        PRODID:secret
        X-WR-CALNAME:secret
        BEGIN:VTIMEZONE
        TZID:Zone of secret\\, home
        X-LIC-LOCATION:secret
        BEGIN:STANDARD
        TZNAME:secret
        DTSTART;X-SECRET=secret:19701025T030000
        TZOFFSETTO:-0500
        END:STANDARD
        END:VTIMEZONE
        BEGIN:VTIMEZONE
        TZID:Europe/London
        END:VTIMEZONE
        BEGIN:SECRET
        DTSTART:20261230
        END:SECRET
        BEGIN:VEVENT
        UID:secret@secret.example
        SUMMARY:secret
        LOCATION:secret
        DESCRIPTION:secret
        ORGANIZER;CN=secret:mailto:secret@secret.example
        STATUS:SECRET
        DTSTART;TZID=\"Zone of secret, home\";X-SECRET=secret:20261229T090000
        DTEND;TZID=secret:SECRET
        DURATION:PT1H
        RRULE:FREQ=DAILY;COUNT=3
        EXDATE:secret
        EXDATE;TZID=\"Zone of secret, home\":20261230T090000
        BEGIN:VALARM
        DESCRIPTION:secret
        DURATION:PT5H
        END:VALARM
        END:VEVENT
        BEGIN:VEVENT
        UID:other-secret
        SUMMARY:secret
        DTSTART:20261229T100000Z
        END:VEVENT
        BEGIN:VEVENT
        UID:third-secret
        DTSTART;VALUE=DATE:20261231
        RRULE:FREQ=SECRET;secret=SECRET
        END:VEVENT";
    let shared = share_feed::share(calendar(feed).as_bytes());
    assert!(!shared.to_lowercase().contains("secret"), "{shared}");
    let events = read(shared.as_bytes(), BERLIN, NEW_YEAR);
    let events: Vec<_> = events.iter().map(|event| written(event, BERLIN)).collect();
    // At nine in a zone five hours behind UTC. The ordinary event is not needed.
    let expected = [
        "2026-12-29 15:00-16:00 Event 1",
        "2026-12-31 Event 2",
        "2026-12-31 15:00-16:00 Event 1",
    ];
    assert_eq!(events, expected);
}

#[test]
fn a_shared_feed_has_the_same_days() {
    for feed in [GOOGLE, APPLE, OUTLOOK] {
        let times = |feed: &str| {
            let events = read(feed.as_bytes(), BERLIN, NEW_YEAR).into_iter();
            let times = events.map(|event| (event.first, event.last, event.start, event.end));
            times.collect::<Vec<_>>()
        };
        let (all, shared) = (times(feed), times(&share_feed::share(feed.as_bytes())));
        assert!(shared.len() > 3, "{shared:?}");
        assert!(shared.iter().all(|event| all.contains(event)), "{shared:?}");
    }
    let daily = event("DTSTART:20261229T090000Z\nRRULE:FREQ=DAILY").repeat(30);
    let shared = share_feed::share(calendar(&daily).as_bytes());
    assert_eq!(shared.matches("BEGIN:VEVENT").count(), 5);
}
