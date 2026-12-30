//! Invented events, and what a page says.

use inkberry_core::data::{CalendarEvent, Calendars};
use jiff::Span;
use jiff::civil::Date;

pub fn day(text: &str) -> Date {
    text.parse().unwrap()
}

/// Days counted from 29 December 2026.
pub fn later(days: i64) -> Date {
    day("2026-12-29") + Span::new().days(days)
}

/// An event of the calendar `Home` that lasts all day.
pub fn days(title: &str, first: Date, last: Date) -> CalendarEvent {
    CalendarEvent {
        calendar: "Home".to_owned(),
        title: title.to_owned(),
        location: None,
        first,
        last,
        start: None,
        end: None,
    }
}

/// One with its times in Berlin.
pub fn times(title: &str, first: Date, start: &str, last: Date, end: &str) -> CalendarEvent {
    let at = |day: Date, time: &str| Some(format!("{day}T{time}:00+01:00").parse().unwrap());
    CalendarEvent {
        start: at(first, start),
        end: at(last, end),
        ..days(title, first, last)
    }
}

/// An hour from ten o'clock on.
pub fn hour(title: &str, date: Date) -> CalendarEvent {
    times(title, date, "10:00", date, "11:00")
}

pub fn calendars(events: Vec<CalendarEvent>) -> Calendars {
    Calendars::new(vec![("Home".to_owned(), Some(events))])
}

/// What stands on the page, with ` | ` between its parts. Tags within a text leave no trace.
pub fn words(html: &str) -> String {
    let (_, body) = html.split_once("<body").unwrap();
    let mut text = String::new();
    for tag in body.split('<').skip(1) {
        let (tag, after) = tag.split_once('>').unwrap();
        let name = tag.trim_start_matches('/').split(' ').next().unwrap();
        if ["div", "section", "header"].contains(&name) {
            text.push('|');
        }
        text.push_str(after);
    }
    for (from, to) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&#x2f;", "/"),
        ("&amp;", "&"),
    ] {
        text = text.replace(from, to);
    }
    let parts = text
        .split('|')
        .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "));
    let parts: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
    format!("| {} |", parts.join(" | "))
}
