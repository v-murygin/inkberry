//! When an event is, in words.

use jiff::SignedDuration;
use jiff::civil::Date;

use super::{Formats, NONE};
use crate::data::CalendarEvent;

impl Formats {
    /// The day under which an event stands in a list that begins today. One that has begun stands
    /// under today.
    pub fn event_day(&self, event: &CalendarEvent, today: Date) -> String {
        let date = event.first;
        if date <= today {
            return self.text("event.today", NONE);
        }
        if today.tomorrow().is_ok_and(|tomorrow| date == tomorrow) {
            return self.text("event.tomorrow", NONE);
        }
        // In a narrow column a line breaks after the day of the week.
        let unbroken = self.unbroken_date(date);
        self.weekday_day_month(date)
            .replace(&self.day_month(date), &unbroken)
    }

    /// When it is on that day: from one time to another, until a day, or all day.
    pub fn event_time(&self, event: &CalendarEvent, today: Date) -> String {
        let until = |key, to| self.text(key, [("to", to)]);
        let last_day = || self.unbroken_date(event.last);
        let Some(start) = event.start.filter(|_| event.first >= today) else {
            return match event.end {
                _ if event.last > event.first.max(today) => until("event.until_day", last_day()),
                Some(end) => until("event.until", self.time(end)),
                None => self.text("event.all_day", NONE),
            };
        };
        let from = self.time(start);
        match event.end {
            Some(end) if end.duration_since(start) >= SignedDuration::from_hours(24) => {
                format!("{from}–{}", last_day())
            }
            Some(end) if end > start => format!("{from}–{}", self.time(end)),
            _ => from,
        }
    }

    /// In a narrow column a line breaks before it and not within.
    fn unbroken_date(&self, date: Date) -> String {
        self.day_month(date).replace(' ', "\u{a0}")
    }
}
